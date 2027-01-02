//! Services WMS : ils dessinent à la demande la région qu'on leur donne. Gisèle la découpe elle-même
//! en carrés, dans la projection de la carte. Norme : <https://www.ogc.org/standard/wms/>.

use gisele_core::crs::Crs;
use gisele_core::projection::Projection;

use crate::ReadError;
use crate::address::{encode, endpoint, reachable, with_parameters};
use crate::catalog::{BOX, Catalog, Offer, SET, STYLE, Style, System, Unfit, info_rank, rank};
use crate::xml::Node;

/// Côté des images demandées, en pixels. Plus grandes, elles couperaient moins de noms, mais se
/// feraient attendre.
pub(crate) const SIDE: u32 = 512;
/// Systèmes qui donnent le nord avant l'est, parmi ceux qui pourraient servir à défaut des nôtres.
const NORTH_FIRST: [u16; 9] = [2180, 2393, 3034, 3035, 3844, 31466, 31467, 31468, 31469];

/// Ce qui vaut pour toutes les couches d'un service.
struct Server {
    /// La version 1.3 a changé le nom du système, et l'ordre des coordonnées.
    recent: bool,
    images: String,
    format: Option<String>,
    opaque: Option<String>,
    infos: Option<(String, String)>,
    /// Adresse où il a répondu.
    asked: String,
}

/// Ce qu'une couche tient de ses groupes.
#[derive(Clone, Default)]
struct Heritage<'a> {
    path: Vec<&'a str>,
    systems: Vec<&'a str>,
    styles: Vec<Style>,
    region: Option<[f64; 4]>,
    credit: Option<&'a str>,
}

/// Lit la liste des couches. `asked` : l'adresse où elle a été demandée.
pub fn read_wms(bytes: &[u8], asked: &str) -> Result<Catalog, ReadError> {
    let root = Node::read(bytes)?;
    if !["WMS_Capabilities", "WMT_MS_Capabilities"].contains(&&*root.name) {
        return Err(ReadError::Content);
    }
    let request = root.get("Capability/Request").ok_or(ReadError::Content)?;
    let images = request.get("GetMap").ok_or(ReadError::Content)?;
    let address = |operation: &Node| {
        let told = operation.get("DCPType/HTTP/Get/OnlineResource");
        let told = told.and_then(|own| own.attribute("href"));
        endpoint(told.unwrap_or(asked), asked)
    };
    let formats = || images.all("Format").map(Node::content);
    let best = formats().filter_map(|format| Some((rank(format)?, format)));
    let jpeg = formats().find(|format| *format == "image/jpeg");
    let infos = request.get("GetFeatureInfo").and_then(|operation| {
        let formats = operation.all("Format").map(Node::content);
        let best = formats.filter_map(|format| Some((info_rank(format)?, format)));
        Some((address(operation), best.min()?.1.to_owned()))
    });
    let server = Server {
        recent: root
            .attribute("version")
            .is_some_and(|v| v.starts_with("1.3")),
        images: address(images),
        format: best.min().map(|(_, format)| format.to_owned()),
        opaque: jpeg.map(str::to_owned),
        infos,
        asked: asked.to_owned(),
    };
    let mut layers = Vec::new();
    for layer in root
        .get("Capability")
        .into_iter()
        .flat_map(|own| own.all("Layer"))
    {
        server.walk(layer, &Heritage::default(), true, &mut layers);
    }
    let contact = "Service/ContactInformation/ContactPersonPrimary/ContactOrganization";
    Ok(Catalog {
        title: root.text("Service/Title").map(str::to_owned),
        provider: root.text(contact).map(str::to_owned),
        layers,
    })
}

/// Ce que couvre une couche : ouest, sud, est, nord, en degrés.
fn region(layer: &Node) -> Option<[f64; 4]> {
    let sides = match layer.get("EX_GeographicBoundingBox") {
        Some(own) => [
            "westBoundLongitude",
            "southBoundLatitude",
            "eastBoundLongitude",
            "northBoundLatitude",
        ]
        .map(|side| own.number(side)),
        None => {
            let own = layer.get("LatLonBoundingBox")?;
            ["minx", "miny", "maxx", "maxy"].map(|side| own.attribute(side)?.parse().ok())
        }
    };
    let [Some(west), Some(south), Some(east), Some(north)] = sides else {
        return None;
    };
    (west < east && south < north).then_some([west, south, east, north])
}

impl Server {
    /// Prend une couche, puis celles qu'elle contient.
    fn walk<'a>(&self, layer: &'a Node, above: &Heritage<'a>, top: bool, found: &mut Vec<Offer>) {
        let mut own = above.clone();
        let children = layer.all("Layer").count() > 0;
        let title = layer.text("Title").or(layer.text("Name"));
        // Le premier groupe est le service lui-même.
        own.path.extend(title.filter(|_| children && !top));
        let systems = layer.all("CRS").chain(layer.all("SRS"));
        own.systems
            .extend(systems.flat_map(|own| own.content().split_whitespace()));
        own.region = region(layer).or(above.region);
        own.credit = layer.text("Attribution/Title").or(above.credit);
        // Les siens d'abord.
        let mut styles: Vec<Style> = layer
            .all("Style")
            .filter_map(|own| self.style(own))
            .collect();
        styles.append(&mut own.styles);
        own.styles = styles;
        if let Some(id) = layer.text("Name") {
            found.push(self.offer(layer, id, &own));
        }
        for child in layer.all("Layer") {
            self.walk(child, &own, false, found);
        }
    }

    fn style(&self, style: &Node) -> Option<Style> {
        let legend = style.get("LegendURL/OnlineResource");
        let legend = legend.and_then(|own| own.attribute("href"));
        Some(Style {
            id: style.text("Name")?.to_owned(),
            title: style.text("Title").map(str::to_owned),
            legend: legend.map(|told| reachable(told, &self.asked)),
        })
    }

    fn offer(&self, layer: &Node, id: &str, own: &Heritage) -> Offer {
        let systems = self.systems(&own.systems);
        // Une couche qui couvre tout n'a pas besoin de transparence : le JPEG est bien plus léger.
        let opaque = layer.attribute("opaque") == Some("1");
        let format = (self.opaque.as_ref().filter(|_| opaque)).or(self.format.as_ref());
        let trouble = match format {
            None => Some(Unfit::Format),
            Some(_) if systems.is_empty() => Some(Unfit::Grid),
            Some(_) => None,
        };
        let asked = |address: &str, request: &str, side: u32| {
            let format = format.map_or("", |format| format);
            let (version, system) = if self.recent {
                ("1.3.0", "CRS")
            } else {
                ("1.1.1", "SRS")
            };
            let asked = [
                ("SERVICE", "WMS".to_owned()),
                ("REQUEST", request.to_owned()),
                ("VERSION", version.to_owned()),
                ("LAYERS", encode(id)),
                ("STYLES", STYLE.to_owned()),
                (system, SET.to_owned()),
                ("BBOX", BOX.to_owned()),
                ("WIDTH", side.to_string()),
                ("HEIGHT", side.to_string()),
                ("FORMAT", encode(format)),
                (
                    "TRANSPARENT",
                    if opaque { "FALSE" } else { "TRUE" }.to_owned(),
                ),
            ];
            with_parameters(address, asked)
        };
        let infos = self
            .infos
            .as_ref()
            .filter(|_| layer.attribute("queryable") == Some("1"));
        let info = infos.map(|(address, format)| {
            // Le lieu du clic est au milieu d'une petite image.
            let side = crate::info::SIDE;
            let middle = (side / 2).to_string();
            let [i, j] = if self.recent { ["I", "J"] } else { ["X", "Y"] };
            let more = [
                ("QUERY_LAYERS", encode(id)),
                ("INFO_FORMAT", encode(format)),
                ("FEATURE_COUNT", crate::info::MOST.to_string()),
                (i, middle.clone()),
                (j, middle),
            ];
            with_parameters(&asked(address, "GetFeatureInfo", side), more)
        });
        let keywords = layer.get("KeywordList").into_iter();
        let keywords = keywords.flat_map(|all| all.all("Keyword"));
        let mut styles = own.styles.clone();
        let mut met = std::collections::HashSet::new();
        styles.retain(|style| met.insert(style.id.clone()));
        Offer {
            id: id.to_owned(),
            title: layer.text("Title").unwrap_or(id).to_owned(),
            about: layer.text("Abstract").map(str::to_owned),
            group: (!own.path.is_empty()).then(|| own.path.join(" › ")),
            keywords: keywords.map(|own| own.content().to_owned()).collect(),
            styles,
            address: asked(&self.images, "GetMap", SIDE),
            info,
            pyramids: Vec::new(),
            systems,
            region: own.region,
            credit: own.credit.map(str::to_owned),
            trouble,
        }
    }

    /// Systèmes où demander une couche : ceux des projections de la carte, ou un autre à défaut.
    fn systems(&self, names: &[&str]) -> Vec<System> {
        let known = [
            (
                Projection::WebMercator,
                &["EPSG:3857", "EPSG:900913", "EPSG:102100"][..],
            ),
            (
                Projection::Lambert93,
                &["EPSG:2154", "IGNF:LAMB93", "IGNF:RGF93LAMB93"],
            ),
            // Le premier donne toujours la longitude avant la latitude.
            (Projection::Wgs84, &["CRS:84", "EPSG:4326", "IGNF:WGS84G"]),
        ];
        let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
        let found = known.into_iter().filter_map(|(projection, wanted)| {
            let name = wanted
                .iter()
                .find(|name| names.iter().any(|own| same(own, name)))?;
            Some(System {
                name: (*name).to_owned(),
                crs: projection.code(),
                north_first: self.recent && *name == "EPSG:4326",
            })
        });
        let found: Vec<System> = found.collect();
        if !found.is_empty() {
            return found;
        }
        let other = names.iter().find_map(|name| {
            let crs = Crs::from_name(name)?;
            let code = crs.code();
            Some(System {
                name: (*name).to_owned(),
                crs: code,
                north_first: self.recent && (crs.is_geographic() || NORTH_FIRST.contains(&code)),
            })
        });
        other.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use gisele_core::tile::TileId;

    use super::*;
    use crate::TileSource;

    /// Dans la forme des vrais : un groupe à la façon de MapServer, et des couches qui héritent.
    const RECENT: &str = r#"<WMS_Capabilities version="1.3.0" xmlns="x" xmlns:xlink="y">
        <Service><Title>Géologie</Title><ContactInformation><ContactPersonPrimary>
        <ContactOrganization>BRGM</ContactOrganization></ContactPersonPrimary></ContactInformation>
        </Service><Capability><Request>
        <GetMap><Format>image/jpeg</Format><Format>image/png</Format><Format>image/svg+xml</Format>
        <DCPType><HTTP><Get><OnlineResource xlink:href="http://cartes.fr/geo?langue=fre&amp;"/>
        </Get></HTTP></DCPType></GetMap>
        <GetFeatureInfo><Format>text/plain</Format><Format>application/vnd.ogc.gml</Format>
        <DCPType><HTTP><Get><OnlineResource xlink:href="http://cartes.fr/geo?langue=fre&amp;"/>
        </Get></HTTP></DCPType></GetFeatureInfo></Request>
        <Layer><Title>Tout</Title><CRS>EPSG:4326</CRS><CRS>EPSG:2154</CRS><CRS>EPSG:3857</CRS>
        <EX_GeographicBoundingBox><westBoundLongitude>-5</westBoundLongitude>
        <eastBoundLongitude>10</eastBoundLongitude><southBoundLatitude>41</southBoundLatitude>
        <northBoundLatitude>51</northBoundLatitude></EX_GeographicBoundingBox>
          <Layer><Name>SOLS</Name><Title>Les sols</Title>
            <Layer queryable="1"><Name>sols:né</Name><Title>Carte des sols</Title>
              <Attribution><Title>INRAE</Title></Attribution>
              <Style><Name>clair</Name><Title>Clair</Title><LegendURL width="20" height="20">
              <Format>image/png</Format><OnlineResource
                xlink:href="http://localhost/geo?request=GetLegendGraphic&amp;layer=sols"/></LegendURL>
              </Style></Layer>
            <Layer opaque="1"><Name>photo</Name></Layer>
          </Layer>
        </Layer></Capability></WMS_Capabilities>"#;

    /// Avignon, dans un carré du zoom donné.
    fn url(offer: &Offer, crs: u16, z: u8) -> String {
        let pyramids = offer.pyramids();
        let pyramid = pyramids.into_iter().find(|own| own.crs == crs).unwrap();
        let id = pyramid.tiling().unwrap().sample((4.8, 43.95), 0.0);
        assert_eq!(id, TileId::new(0, 0, 0));
        let address = offer
            .address
            .replace(SET, &pyramid.set)
            .replace(STYLE, "clair");
        let source = TileSource {
            pyramid: Some(pyramid.clone().into()),
            ..TileSource::new(address)
        };
        let n = f64::from(z).exp2();
        let grid = pyramid.tiling().unwrap().grid;
        let place = match grid {
            Some(grid) => grid.find(4.8, 43.95).unwrap(),
            None => gisele_core::projection::lon_lat_to_mercator(4.8, 43.95),
        };
        let [x, y] = place.map(|v| (v * n) as u32);
        source.tile_url(TileId::new(z, x, y))
    }

    fn numbers(url: &str) -> [f64; 4] {
        let (_, rest) = url.split_once("BBOX=").unwrap();
        let text = rest.split('&').next().unwrap();
        let all: Vec<f64> = text.split(',').map(|v| v.parse().unwrap()).collect();
        all.try_into().unwrap()
    }

    #[test]
    fn layers_take_what_their_groups_say() {
        let asked = "https://cartes.fr/geo?key=CLE&SERVICE=WMS&REQUEST=GetCapabilities";
        let catalog = read_wms(RECENT.as_bytes(), asked).unwrap();
        assert_eq!(catalog.provider.as_deref(), Some("BRGM"));
        let found: Vec<_> = (catalog.layers.iter())
            .map(|own| (&*own.id, &*own.title, own.group.as_deref()))
            .collect();
        let group = Some("Les sols");
        // Un groupe qui a un nom se montre aussi en entier.
        assert_eq!(
            found,
            [
                ("SOLS", "Les sols", group),
                ("sols:né", "Carte des sols", group),
                ("photo", "photo", group)
            ]
        );
        let [whole, soils, photo] = &catalog.layers[..] else {
            panic!("trois couches")
        };
        assert_eq!(soils.region, Some([-5.0, 41.0, 10.0, 51.0]));
        assert_eq!(soils.credit.as_deref(), Some("INRAE"));
        assert_eq!((&whole.info, &photo.info), (&None, &None));
        // Sa légende vient de là où le service a répondu, avec la clé.
        let legend = soils.styles[0].legend.as_deref();
        let expected = "https://cartes.fr/geo?request=GetLegendGraphic&layer=sols&key=CLE";
        assert_eq!(legend, Some(expected));
        // Une image opaque est plus légère en JPEG.
        assert!(
            photo
                .address
                .contains("FORMAT=image%2Fjpeg&TRANSPARENT=FALSE")
        );
        assert!(
            soils
                .address
                .contains("FORMAT=image%2Fpng&TRANSPARENT=TRUE")
        );
    }

    #[test]
    fn images_are_asked_in_the_projection_of_the_map() {
        let catalog = read_wms(RECENT.as_bytes(), "https://cartes.fr/geo").unwrap();
        let soils = &catalog.layers[1];
        let web = url(soils, 3857, 10);
        assert!(web.starts_with(
            "https://cartes.fr/geo?langue=fre&SERVICE=WMS&REQUEST=GetMap&VERSION=1.3.0\
             &LAYERS=sols:n%C3%A9&STYLES=clair&CRS=EPSG:3857&BBOX="
        ));
        // Chaque image contient Avignon, et a la bonne taille au sol.
        let holds = |[x0, y0, x1, y1]: [f64; 4], [x, y]: [f64; 2], side: f64| {
            assert!(
                (x0..x1).contains(&x) && (y0..y1).contains(&y),
                "{x0} {y0} {x1} {y1}"
            );
            assert!((x1 - x0 - side).abs() < 1e-6 * side && (y1 - y0 - side).abs() < 1e-6 * side);
        };
        holds(
            numbers(&web),
            [534_333.0, 5_459_280.0],
            40_075_016.685_578_5 / 1024.0,
        );
        let lambert = numbers(&url(soils, 2154, 10));
        let side = lambert[2] - lambert[0];
        assert!(
            (26_000.0..28_000.0).contains(&side),
            "l'échelle de la carte"
        );
        holds(lambert, [844_450.0, 6_319_200.0], side);
        // La latitude d'abord, depuis la version 1.3.
        holds(numbers(&url(soils, 4326, 10)), [43.95, 4.8], 360.0 / 1024.0);
        let old = RECENT
            .replace("WMS_Capabilities", "WMT_MS_Capabilities")
            .replace("1.3.0", "1.1.1")
            .replace("CRS>", "SRS>");
        let catalog = read_wms(old.as_bytes(), "https://cartes.fr/geo").unwrap();
        let degrees = url(&catalog.layers[1], 4326, 10);
        assert!(degrees.contains("VERSION=1.1.1") && degrees.contains("&SRS=EPSG:4326&"));
        holds(numbers(&degrees), [4.8, 43.95], 360.0 / 1024.0);
    }

    #[test]
    fn a_click_asks_about_its_place() {
        let catalog = read_wms(RECENT.as_bytes(), "https://cartes.fr/geo").unwrap();
        let soils = &catalog.layers[1];
        let pyramid = soils.pyramids().into_iter().find(|own| own.crs == 2154);
        let pyramid = pyramid.unwrap();
        let grid = pyramid.tiling().unwrap().grid.unwrap();
        let info = soils.info.clone().unwrap().replace(SET, &pyramid.set);
        let source = TileSource {
            info: Some(info),
            pyramid: Some(pyramid.into()),
            ..TileSource::default()
        };
        // Un pixel de 10 m.
        let pixel = 10.0 / grid.span[0];
        let place = grid.find(4.8, 43.95).unwrap();
        let asked = source.info_url(place, pixel).unwrap();
        assert!(asked.contains("REQUEST=GetFeatureInfo") && asked.contains("&I=50&J=50"));
        assert!(asked.contains("INFO_FORMAT=application%2Fvnd.ogc.gml"));
        let [x0, y0, x1, y1] = numbers(&asked);
        assert!((x1 - x0 - 1010.0).abs() < 1e-3 && (y1 - y0 - 1010.0).abs() < 1e-3);
        let middle = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
        let [x, y] = [0, 1].map(|k| grid.corner[k] + [1.0, -1.0][k] * place[k] * grid.span[k]);
        assert!((middle[0] - x).abs() < 1e-3 && (middle[1] - y).abs() < 1e-3);
    }
}
