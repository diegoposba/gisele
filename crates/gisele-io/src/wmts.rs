//! Services WMTS : des images déjà découpées en carrés, et la liste de leurs couches.
//! Norme : <https://www.ogc.org/standard/wmts/>.

use std::collections::HashMap;

use gisele_core::crs::Crs;
use gisele_core::grid::{Grid, METERS_PER_DEGREE};
use gisele_core::projection::EARTH_CIRCUMFERENCE;

use crate::ReadError;
use crate::address::{encode, endpoint, reachable, with_parameters};
use crate::catalog::{Catalog, MATRIX, Offer, Pyramid, SET, STYLE, Style, Unfit, info_rank, rank};
use crate::xml::Node;

/// Taille d'un pixel, en mètres, d'où la norme tire ses échelles.
const PIXEL: f64 = 0.000_28;
/// Des niveaux plus fins ne servent à rien, et leurs coins sont écrits avec trop peu de décimales.
const FINEST: f64 = 0.02;
/// Découpages gardés par couche : un pour chaque projection de la carte, et un autre au besoin.
const MAX_PYRAMIDS: usize = 4;

/// Lit la liste des couches. `asked` : l'adresse où elle a été demandée.
pub(crate) fn read(root: &Node, asked: &str) -> Result<Catalog, ReadError> {
    let contents = root.get("Contents").ok_or(ReadError::Content)?;
    let layers: Vec<&Node> = contents.all("Layer").collect();
    // Un même découpage sert à des centaines de couches.
    let sets: HashMap<&str, Option<Set>> = (contents.all("TileMatrixSet"))
        .filter_map(|set| {
            let name = set.text("Identifier")?;
            let users = layers.iter().filter(|layer| {
                let mut links = layer.all("TileMatrixSetLink");
                links.any(|link| link.text("TileMatrixSet") == Some(name))
            });
            Some((
                name,
                Set::read(set, users.filter_map(|layer| region(layer))),
            ))
        })
        .collect();
    let operation = |name: &str| {
        let mut all = root.get("OperationsMetadata")?.all("Operation");
        let own = all.find(|own| own.attribute("name") == Some(name))?;
        own.get("DCP/HTTP").and_then(by_parameters)
    };
    let tiles = endpoint(operation("GetTile").unwrap_or(asked), asked);
    let infos = operation("GetFeatureInfo").map(|told| endpoint(told, asked));
    let addresses = [Some(&*tiles), infos.as_deref()];
    let offers = (layers.iter()).filter_map(|layer| offer(layer, &sets, addresses, asked));
    Ok(Catalog {
        title: root.text("ServiceIdentification/Title").map(str::to_owned),
        provider: (root.text("ServiceProvider/ProviderName")).map(str::to_owned),
        layers: offers.collect(),
    })
}

/// Adresse qui attend ses réglages après un « ? », et non dans son chemin.
fn by_parameters(http: &Node) -> Option<&str> {
    let found = http.all("Get").find(|get| {
        let mut values = get.all("Constraint");
        values.all(|constraint| {
            let Some(allowed) = constraint.get("AllowedValues") else {
                return true;
            };
            allowed.all("Value").any(|value| value.content() == "KVP")
        })
    });
    found?.attribute("href").filter(|href| !href.is_empty())
}

/// Ce que couvre une couche : ouest, sud, est, nord, en degrés.
fn region(layer: &Node) -> Option<[f64; 4]> {
    let corner = |name: &str| pair(layer.text(&format!("WGS84BoundingBox/{name}"))?);
    let ([west, south], [east, north]) = (corner("LowerCorner")?, corner("UpperCorner")?);
    (west < east && south < north).then_some([west, south, east, north])
}

fn pair(text: &str) -> Option<[f64; 2]> {
    let mut numbers = text.split_whitespace().map(str::parse);
    match (numbers.next()?, numbers.next()?) {
        (Ok(a), Ok(b)) => Some([a, b]),
        _ => None,
    }
}

/// `addresses` : où demander ses images, et ce qu'il y a à un endroit.
fn offer(
    layer: &Node,
    sets: &HashMap<&str, Option<Set>>,
    [tiles, infos]: [Option<&str>; 2],
    asked: &str,
) -> Option<Offer> {
    let id = layer.text("Identifier")?;
    let format = (layer.all("Format").map(Node::content))
        .filter_map(|format| Some((rank(format)?, format)))
        .min();
    let region = region(layer);
    let links = layer.all("TileMatrixSetLink").filter_map(|link| {
        let name = link.text("TileMatrixSet")?;
        let set = sets.get(name)?.as_ref()?;
        set.pyramid(name, link.get("TileMatrixSetLimits"), region)
    });
    let mut pyramids: Vec<Pyramid> = links.collect();
    // Celui du web d'abord, puis ceux des autres projections de la carte.
    pyramids.sort_by_key(|own| match own.crs {
        _ if own.is_web() => 0,
        3857 => 1,
        2154 => 2,
        4326 => 3,
        _ => 4,
    });
    pyramids.dedup_by_key(|own| own.crs);
    pyramids.truncate(MAX_PYRAMIDS);

    let mut styles: Vec<&Node> = layer.all("Style").collect();
    styles.sort_by_key(|style| style.attribute("isDefault") != Some("true"));
    let styles = styles.into_iter().filter_map(|style| {
        Some(Style {
            id: style.text("Identifier")?.to_owned(),
            title: style.text("Title").map(str::to_owned),
            legend: (style.get("LegendURL").and_then(|own| own.attribute("href")))
                .map(|told| reachable(told, asked)),
        })
    });
    let extra = layer.all("Dimension").filter_map(|dimension| {
        let name = dimension.text("Identifier")?;
        let first = || dimension.text("Value");
        Some((name, dimension.text("Default").or_else(first)?))
    });
    let extra: Vec<(&str, &str)> = extra.collect();
    let keywords = layer.get("Keywords").into_iter();
    let keywords = keywords.flat_map(|all| all.all("Keyword"));
    let trouble = match format {
        None => Some(Unfit::Format),
        Some(_) if pyramids.is_empty() => Some(Unfit::Grid),
        Some(_) => None,
    };
    let format = format.map_or("", |(_, format)| format);
    let asked = |address: &str, request: &str, more: &[(&str, String)]| {
        let own = [
            ("SERVICE", "WMTS".to_owned()),
            ("REQUEST", request.to_owned()),
            ("VERSION", "1.0.0".to_owned()),
            ("LAYER", encode(id)),
            ("STYLE", STYLE.to_owned()),
            ("FORMAT", encode(format)),
            ("TILEMATRIXSET", SET.to_owned()),
            ("TILEMATRIX", MATRIX.to_owned()),
            ("TILECOL", "{x}".to_owned()),
            ("TILEROW", "{y}".to_owned()),
        ];
        let extra = extra.iter().map(|(name, value)| (*name, encode(value)));
        with_parameters(
            address,
            own.into_iter().chain(extra).chain(more.iter().cloned()),
        )
    };
    let formats = layer.all("InfoFormat").map(Node::content);
    let wanted = formats.filter_map(|format| Some((info_rank(format)?, format)));
    let info = wanted.min().and_then(|(_, wanted)| {
        let place = [("I", "{i}".to_owned()), ("J", "{j}".to_owned())];
        let more = [&[("INFOFORMAT", encode(wanted))][..], &place].concat();
        let ready = template(layer, "FeatureInfo", wanted, &extra);
        ready.or_else(|| Some(asked(infos?, "GetFeatureInfo", &more)))
    });
    Some(Offer {
        id: id.to_owned(),
        title: layer.text("Title").unwrap_or(id).to_owned(),
        about: layer.text("Abstract").map(str::to_owned),
        group: None,
        keywords: keywords.map(|own| own.content().to_owned()).collect(),
        styles: styles.collect(),
        address: template(layer, "tile", format, &extra)
            .unwrap_or_else(|| asked(tiles.unwrap_or_default(), "GetTile", &[])),
        info,
        systems: Vec::new(),
        credit: None,
        pyramids,
        region,
        parts: None,
        trouble,
    })
}

/// Adresse toute faite d'un service qui met les réglages dans le chemin.
/// `kind` : « tile » pour ses images.
fn template(layer: &Node, kind: &str, format: &str, extra: &[(&str, &str)]) -> Option<String> {
    let mut all = layer.all("ResourceURL");
    let own = all.find(|own| {
        own.attribute("resourceType") == Some(kind) && own.attribute("format") == Some(format)
    })?;
    let mut address = own.attribute("template")?.to_owned();
    let places = [
        ("style", STYLE.to_owned()),
        ("tilematrixset", SET.to_owned()),
        ("tilematrix", MATRIX.to_owned()),
        ("tilecol", "{x}".to_owned()),
        ("tilerow", "{y}".to_owned()),
        ("i", "{i}".to_owned()),
        ("j", "{j}".to_owned()),
    ];
    let extra = extra
        .iter()
        .map(|(name, value)| (name.to_lowercase(), encode(value)));
    for (name, value) in places
        .map(|(name, value)| (name.to_owned(), value))
        .into_iter()
        .chain(extra)
    {
        address = replace_place(&address, &name, &value);
    }
    crate::address::is_web(&address).then_some(address)
}

/// Remplit une place, « {Style} » ou « {style} ».
fn replace_place(address: &str, name: &str, value: &str) -> String {
    let wanted = format!("{{{name}}}");
    let mut rest = address;
    let mut whole = String::with_capacity(address.len());
    while let Some(start) = rest.find('{') {
        let end = rest[start..]
            .find('}')
            .map_or(rest.len(), |end| start + end + 1);
        let place = &rest[start..end];
        whole.push_str(&rest[..start]);
        whole.push_str(if place.to_lowercase() == wanted {
            value
        } else {
            place
        });
        rest = &rest[end..];
    }
    whole + rest
}

/// Découpage tel que le service le décrit.
struct Set {
    grid: Grid,
    first: u8,
    levels: Vec<String>,
    shifts: Vec<[u32; 2]>,
    /// Nombre de colonnes et de rangées du premier niveau.
    count: [u32; 2],
    side: u32,
}

struct Matrix<'a> {
    name: &'a str,
    /// Taille d'un carré, dans l'unité du système.
    span: [f64; 2],
    corner: [f64; 2],
    count: [u32; 2],
    side: u32,
}

/// Système nommé par un service.
fn crs(name: &str) -> Option<Crs> {
    let code = name.trim().rsplit(':').next()?;
    match code.to_ascii_uppercase().as_str() {
        "900913" | "102100" | "102113" | "WM" => Crs::from_code(3857),
        "WGS84G" | "RGF93G" => Crs::from_code(4326),
        "LAMB93" | "RGF93LAMB93" => Crs::from_code(2154),
        _ => Crs::from_name(name),
    }
}

impl Set {
    /// `regions` : ce que couvrent les couches qui s'en servent. `None` : découpage inconnu.
    fn read(set: &Node, regions: impl Iterator<Item = [f64; 4]>) -> Option<Self> {
        let crs = crs(set.text("SupportedCRS")?)?;
        let unit = if crs.is_geographic() {
            METERS_PER_DEGREE
        } else {
            1.0
        };
        let matrices = set.all("TileMatrix").filter_map(|own| {
            let pixel = own.number::<f64>("ScaleDenominator")? * PIXEL / unit;
            let side = own.number("TileWidth")?;
            let height: u32 = own.number("TileHeight")?;
            (pixel * unit >= FINEST).then_some(())?;
            Some(Matrix {
                name: own.text("Identifier")?,
                span: [pixel * f64::from(side), pixel * f64::from(height)],
                corner: pair(own.text("TopLeftCorner")?)?,
                count: [own.number("MatrixWidth")?, own.number("MatrixHeight")?],
                side,
            })
        });
        let mut matrices: Vec<Matrix> = matrices.collect();
        matrices.sort_by(|a, b| b.span[0].total_cmp(&a.span[0]));
        let doubled = |pair: &[Matrix]| {
            let same = pair[0].side == pair[1].side;
            same && [0, 1]
                .iter()
                .all(|k| (pair[0].span[*k] / pair[1].span[*k] - 2.0).abs() < 1e-3)
        };
        if matrices.is_empty() || !matrices.windows(2).all(doubled) {
            return None;
        }
        if is_swapped(crs, &matrices[0], regions) {
            for matrix in &mut matrices {
                matrix.corner.reverse();
            }
        }
        // Un seul carré au niveau 0 : le premier niveau servi prend le numéro qui en découle.
        let first = &matrices[0];
        let level = |count: u32| count.max(1).next_power_of_two().trailing_zeros();
        let level = level(first.count[0]).max(level(first.count[1]));
        let first_level = u8::try_from(level).ok()?;
        let span = first.span.map(|span| span * f64::from(level).exp2());
        // La plupart comptent depuis le nord, d'autres depuis le sud : leur bord nord change alors
        // d'un niveau à l'autre, et c'est le bord sud qui reste.
        let bottom = first.corner[1] - first.span[1] * f64::from(first.count[1]);
        let tops = [first.corner[1], bottom + span[1]];
        let found = tops.into_iter().find_map(|top| {
            let corner = [first.corner[0], top];
            let shifts = matrices.iter().map(|matrix| shift(corner, matrix));
            Some((corner, shifts.collect::<Option<Vec<_>>>()?))
        });
        let (corner, mut shifts) = found?;
        if shifts.iter().all(|shift| *shift == [0, 0]) {
            shifts.clear();
        }
        let mut grid = Grid { crs, corner, span };
        // Le découpage du web s'écrit de bien des façons, à quelques millimètres près.
        let first_level = match web_level(&grid, first_level) {
            Some(level) => {
                grid = Grid::web()?;
                level
            }
            None => first_level,
        };
        Some(Self {
            grid,
            first: first_level,
            levels: matrices
                .iter()
                .map(|matrix| matrix.name.to_owned())
                .collect(),
            shifts,
            count: first.count,
            side: first.side,
        })
    }

    /// Ce découpage pour une couche. `limits` : les carrés qu'elle a à chaque niveau.
    fn pyramid(
        &self,
        name: &str,
        limits: Option<&Node>,
        region: Option<[f64; 4]>,
    ) -> Option<Pyramid> {
        let shift = |rank: usize| self.shifts.get(rank).copied().unwrap_or_default();
        let part = |rank: usize, [x0, y0, x1, y1]: [f64; 4]| {
            let n = (f64::from(self.first) + rank as f64).exp2();
            let [dx, dy] = shift(rank).map(f64::from);
            [(x0 + dx) / n, (y0 + dy) / n, (x1 + dx) / n, (y1 + dy) / n]
        };
        let whole = part(
            0,
            [0.0, 0.0, f64::from(self.count[0]), f64::from(self.count[1])],
        );
        let limits = limits
            .into_iter()
            .flat_map(|all| all.all("TileMatrixLimits"));
        let mut served = Vec::new();
        for limit in limits {
            let named = |own: &String| Some(own.as_str()) == limit.text("TileMatrix");
            let Some(rank) = self.levels.iter().position(named) else {
                continue;
            };
            let number = |name: &str| limit.number::<u32>(name).map(f64::from);
            if let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
                number("MinTileCol"),
                number("MinTileRow"),
                number("MaxTileCol"),
                number("MaxTileRow"),
            ) {
                served.push((rank, part(rank, [x0, y0, x1 + 1.0, y1 + 1.0])));
            }
        }
        // Les niveaux où elle a des images, et tout ce qu'elles couvrent.
        let ranks = served.iter().map(|(rank, _)| *rank);
        let (from, to) = match (ranks.clone().min(), ranks.max()) {
            (Some(from), Some(to)) => (from, to),
            _ => (0, self.levels.len() - 1),
        };
        let union = |a: [f64; 4], b: [f64; 4]| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        };
        let served = served.into_iter().map(|(_, part)| part).reduce(union);
        let covered = || self.grid.cover(region?);
        let [x0, y0, x1, y1] = served.or_else(covered).unwrap_or(whole);
        let within = [
            x0.max(whole[0]),
            y0.max(whole[1]),
            x1.min(whole[2]),
            y1.min(whole[3]),
        ];
        let shifts = self.shifts.get(from..=to).unwrap_or_default();
        (within[0] < within[2] && within[1] < within[3]).then(|| {
            Pyramid {
                set: name.to_owned(),
                crs: self.grid.crs.code(),
                corner: self.grid.corner,
                span: self.grid.span,
                first: self.first + from as u8,
                levels: self.levels[from..=to].to_vec(),
                depth: 0,
                shifts: shifts.to_vec(),
                north_first: false,
                side: self.side,
                within,
            }
            .tidy()
        })
    }
}

/// Colonnes et rangées entre le coin du découpage et celui d'un niveau. `None` : ce n'en est pas un
/// nombre entier.
fn shift(corner: [f64; 2], matrix: &Matrix) -> Option<[u32; 2]> {
    let gaps = [
        (matrix.corner[0] - corner[0], matrix.span[0]),
        (corner[1] - matrix.corner[1], matrix.span[1]),
    ];
    let count = |(gap, span): (f64, f64)| {
        let count = (gap / span).round();
        // GeoServer arrondit ses coins à l'unité.
        let close = (gap - count * span).abs() < (span * 0.01).max(1.0);
        (close && (0.0..=f64::from(u32::MAX)).contains(&count)).then_some(count as u32)
    };
    Some([count(gaps[0])?, count(gaps[1])?])
}

/// Numéro, dans le découpage du web, du premier niveau d'un découpage qui le suit.
fn web_level(grid: &Grid, first: u8) -> Option<u8> {
    let half = EARTH_CIRCUMFERENCE / 2.0;
    let [x, y] = grid.corner;
    let same = grid.crs.code() == 3857 && (x + half).abs() < 1.0 && (y - half).abs() < 1.0;
    let above = (EARTH_CIRCUMFERENCE / grid.span[0]).log2();
    let whole = above.round();
    let level = f64::from(first) + whole;
    (same && grid.span[0] == grid.span[1] && (above - whole).abs() < 1e-6)
        .then_some(level)
        .filter(|level| (0.0..=30.0).contains(level))
        .map(|level| level as u8)
}

/// Vrai si le coin est écrit nord puis est, comme le veulent certains systèmes et certains
/// serveurs. Ce que couvrent les couches départage les deux écritures.
fn is_swapped(crs: Crs, first: &Matrix, regions: impl Iterator<Item = [f64; 4]>) -> bool {
    let middle =
        |[west, south, east, north]: [f64; 4]| [(west + east) / 2.0, (south + north) / 2.0];
    let middles: Vec<[f64; 2]> = regions.map(middle).collect();
    let [width, height] = [0, 1].map(|k| first.span[k] * f64::from(first.count[k]));
    let holds = |[x, y]: [f64; 2]| {
        let grid = Grid {
            crs,
            corner: [x, y],
            span: [width, height],
        };
        let inside = |[lon, lat]: &&[f64; 2]| {
            let place = grid.find(*lon, *lat);
            place.is_some_and(|place| place.iter().all(|v| (0.0..=1.0).contains(v)))
        };
        middles.iter().filter(inside).count()
    };
    let [a, b] = first.corner;
    // Le nord d'abord, c'est l'usage pour des degrés.
    let usual = crs.is_geographic() && a.abs() <= 90.0;
    match holds([a, b]).cmp(&holds([b, a])) {
        std::cmp::Ordering::Less => true,
        std::cmp::Ordering::Equal => usual,
        std::cmp::Ordering::Greater => false,
    }
}

#[cfg(test)]
mod tests {
    use gisele_core::tile::TileId;

    use super::*;
    use crate::{TileSource, read_catalog};

    /// Service réduit à l'essentiel, dans la forme des vrais : la Géoplateforme, puis GeoServer.
    fn capabilities(layers: &str, sets: &str) -> String {
        format!(
            r#"<Capabilities xmlns="http://www.opengis.net/wmts/1.0" xmlns:ows="x" xmlns:xlink="y">
            <ows:ServiceIdentification><ows:Title>Essai</ows:Title></ows:ServiceIdentification>
            <ows:ServiceProvider><ows:ProviderName>IGN</ows:ProviderName></ows:ServiceProvider>
            <ows:OperationsMetadata><ows:Operation name="GetTile"><ows:DCP><ows:HTTP>
              <ows:Get xlink:href="http://cartes.fr/wmts?SERVICE=WMTS&amp;"/>
            </ows:HTTP></ows:DCP></ows:Operation></ows:OperationsMetadata>
            <Contents>{layers}{sets}</Contents></Capabilities>"#
        )
    }

    fn set(name: &str, crs: &str, levels: &[(&str, f64, &str, [u32; 2])]) -> String {
        let levels = levels.iter().map(|(name, scale, corner, [width, height])| {
            format!(
                "<TileMatrix><ows:Identifier>{name}</ows:Identifier>
                <ScaleDenominator>{scale}</ScaleDenominator><TopLeftCorner>{corner}</TopLeftCorner>
                <TileWidth>256</TileWidth><TileHeight>256</TileHeight>
                <MatrixWidth>{width}</MatrixWidth><MatrixHeight>{height}</MatrixHeight></TileMatrix>"
            )
        });
        format!(
            "<TileMatrixSet><ows:Identifier>{name}</ows:Identifier>
            <ows:SupportedCRS>{crs}</ows:SupportedCRS>{}</TileMatrixSet>",
            levels.collect::<String>()
        )
    }

    fn layer(id: &str, more: &str) -> String {
        format!(
            r#"<Layer><ows:Title>Les bois</ows:Title><ows:Abstract>Une carte</ows:Abstract>
            <ows:WGS84BoundingBox><ows:LowerCorner>-5 41</ows:LowerCorner>
            <ows:UpperCorner>10 51</ows:UpperCorner></ows:WGS84BoundingBox>
            <ows:Identifier>{id}</ows:Identifier>
            <Style><ows:Identifier>autre</ows:Identifier></Style>
            <Style isDefault="true"><ows:Identifier>de base</ows:Identifier></Style>{more}</Layer>"#
        )
    }

    const WEB: f64 = 559_082_264.028_717_8;

    fn web_set(first: i32, last: i32) -> String {
        let corner = "-20037508.3428 20037508.3428";
        let levels: Vec<(String, f64, u32)> = (first..=last)
            .map(|z| (z.to_string(), WEB / f64::from(z).exp2(), 1 << z))
            .collect();
        let levels: Vec<_> = (levels.iter())
            .map(|(name, scale, count)| (&**name, *scale, corner, [*count; 2]))
            .collect();
        set("PM", "urn:ogc:def:crs:EPSG:6.18.3:3857", &levels)
    }

    fn read(text: &str) -> Catalog {
        read_catalog(
            text.as_bytes(),
            "https://cartes.fr/wmts?apikey=SECRET&request=x",
        )
        .unwrap()
    }

    /// Adresse d'un carré, comme le chargement la demande.
    fn url(offer: &Offer, rank: usize, id: TileId) -> String {
        let pyramid = offer.pyramids[rank].clone();
        let address = offer
            .address
            .replace(STYLE, &encode(&offer.styles[0].id))
            .replace(SET, &pyramid.set);
        let source = TileSource {
            pyramid: Some(pyramid.into()),
            ..TileSource::new(address)
        };
        source.tile_url(id)
    }

    #[test]
    fn layers_give_the_address_of_their_images() {
        let limits = |z: u32, [x0, x1, y0, y1]: [u32; 4]| {
            format!(
                "<TileMatrixLimits><TileMatrix>{z}</TileMatrix><MinTileRow>{y0}</MinTileRow>
                <MaxTileRow>{y1}</MaxTileRow><MinTileCol>{x0}</MinTileCol>
                <MaxTileCol>{x1}</MaxTileCol></TileMatrixLimits>"
            )
        };
        let limits = limits(6, [31, 33, 21, 23]) + &limits(7, [62, 67, 43, 47]);
        let more = format!(
            "<Format>image/jpeg</Format><Format>image/png</Format><TileMatrixSetLink>
            <TileMatrixSet>PM</TileMatrixSet><TileMatrixSetLimits>{limits}</TileMatrixSetLimits>
            </TileMatrixSetLink>"
        );
        let catalog = read(&capabilities(&layer("FORÊTS.V2", &more), &web_set(0, 9)));
        assert_eq!(catalog.provider.as_deref(), Some("IGN"));
        let offer = &catalog.layers[0];
        assert_eq!((&*offer.title, offer.trouble), ("Les bois", None));
        // Le style du service d'abord, et l'adresse sûre, avec la clé de l'utilisateur.
        assert_eq!(
            url(offer, 0, TileId::new(6, 32, 22)),
            "https://cartes.fr/wmts?apikey=SECRET&SERVICE=WMTS&REQUEST=GetTile&VERSION=1.0.0\
             &LAYER=FOR%C3%8ATS.V2&STYLE=de%20base&FORMAT=image%2Fpng&TILEMATRIXSET=PM\
             &TILEMATRIX=6&TILECOL=32&TILEROW=22"
        );
        // Ses niveaux et ce qu'elle couvre viennent de ses limites.
        let pyramid = &offer.pyramids[0];
        let tiling = pyramid.tiling().unwrap();
        assert!(pyramid.is_web() && tiling.grid.is_none());
        assert_eq!(tiling.zooms, [6, 7]);
        let n = 64.0;
        assert_eq!(pyramid.within, [31.0 / n, 21.0 / n, 34.0 / n, 24.0 / n]);
    }

    #[test]
    fn levels_can_start_anywhere_and_rows_be_counted_from_the_south() {
        // Relevé sur un GeoServer : le bord nord change à chaque niveau, et le sud reste.
        let lambert = [
            ("L:0", 23_701_944.492, "-378305.81 7707107.0", [1, 1]),
            ("L:1", 11_850_972.246, "-378305.81 7707107.0", [2, 2]),
            ("L:2", 5_925_486.123, "-378305.81 7282368.0", [4, 3]),
            ("L:3", 2_962_743.061_5, "-378305.81 7282368.0", [8, 6]),
        ];
        let degrees = [
            ("D:0", WEB / 2.0, "90.0 -180.0", [2, 1]),
            ("D:1", WEB / 4.0, "90.0 -180.0", [4, 2]),
        ];
        let sets = set("L93", "urn:ogc:def:crs:EPSG::2154", &lambert)
            + &set("WGS", "urn:ogc:def:crs:EPSG::4326", &degrees)
            + &web_set(10, 15);
        let links = ["WGS", "L93", "PM"].map(|set| {
            format!("<TileMatrixSetLink><TileMatrixSet>{set}</TileMatrixSet></TileMatrixSetLink>")
        });
        let more = format!("<Format>image/png</Format>{}", links.concat());
        let catalog = read(&capabilities(&layer("bois", &more), &sets));
        let pyramids = &catalog.layers[0].pyramids;
        let found: Vec<_> = pyramids.iter().map(|own| (own.crs, own.first)).collect();
        // Une seule tuile au niveau 0 : les degrés en ont deux, il faut remonter d'un niveau.
        assert_eq!(found, [(3857, 10), (2154, 0), (4326, 1)]);

        // Le lieu d'un carré, et le nom que lui donne le service.
        let place = |rank: usize, z: u8, [lon, lat]: [f64; 2]| {
            let pyramid = &pyramids[rank];
            let grid = pyramid.tiling().unwrap().grid.unwrap();
            let [x, y] = grid.find(lon, lat).unwrap();
            let n = f64::from(z).exp2();
            let whole = url(
                &catalog.layers[0],
                rank,
                TileId::new(z, (x * n) as u32, (y * n) as u32),
            );
            whole.split_once("&TILEMATRIX=").unwrap().1.to_owned()
        };
        // Avignon : 847 500 m et 6 317 000 m en Lambert 93.
        assert_eq!(place(1, 1, [4.8, 43.95]), "L:1&TILECOL=1&TILEROW=1");
        assert_eq!(place(1, 2, [4.8, 43.95]), "L:2&TILECOL=2&TILEROW=2");
        assert_eq!(place(1, 3, [4.8, 43.95]), "L:3&TILECOL=5&TILEROW=4");
        assert_eq!(place(2, 1, [4.8, 43.95]), "D:0&TILECOL=1&TILEROW=0");
        assert_eq!(place(2, 2, [4.8, 43.95]), "D:1&TILECOL=2&TILEROW=0");
    }

    #[test]
    fn addresses_can_be_ready_made() {
        let more = r#"<Format>image/png</Format>
            <TileMatrixSetLink><TileMatrixSet>PM</TileMatrixSet></TileMatrixSetLink>
            <Dimension><ows:Identifier>Time</ows:Identifier><Default>2025</Default></Dimension>
            <ResourceURL format="image/png" resourceType="FeatureInfo" template="https://a.fr/i"/>
            <ResourceURL format="image/png" resourceType="tile"
              template="https://t.fr/{Style}/{Time}/{TileMatrixSet}/{TileMatrix}/{TileRow}/{TileCol}.png"/>"#;
        let catalog = read(&capabilities(&layer("bois", more), &web_set(0, 9)));
        assert_eq!(
            url(&catalog.layers[0], 0, TileId::new(6, 32, 22)),
            "https://t.fr/de%20base/2025/PM/6/22/32.png"
        );
    }

    #[test]
    fn what_cannot_be_shown_says_why() {
        let link = "<TileMatrixSetLink><TileMatrixSet>PM</TileMatrixSet></TileMatrixSetLink>";
        let raw = layer(
            "relief",
            &format!("<Format>image/x-bil;bits=32</Format>{link}"),
        );
        let uneven = layer(
            "suisse",
            "<Format>image/png</Format><TileMatrixSetLink><TileMatrixSet>CH</TileMatrixSet>
            </TileMatrixSetLink>",
        );
        let corner = "2420000.0 1350000.0";
        let levels = [
            ("0", 14_285_714.0, corner, [1, 1]),
            ("1", 13_392_857.0, corner, [1, 1]),
        ];
        let sets = web_set(0, 9) + &set("CH", "urn:ogc:def:crs:EPSG:2056", &levels);
        let catalog = read(&capabilities(&(raw + &uneven), &sets));
        let troubles: Vec<_> = catalog.layers.iter().map(|own| own.trouble).collect();
        assert_eq!(troubles, [Some(Unfit::Format), Some(Unfit::Grid)]);
        // Une page d'erreur, ou un autre service.
        for other in ["<html><body/></html>", "<ExceptionReport/>", "rien"] {
            assert!(read_catalog(other.as_bytes(), "https://a.fr").is_err());
        }
    }
}
