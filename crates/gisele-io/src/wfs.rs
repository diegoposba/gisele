//! Services WFS : des entités, et non des images. Gisèle les demande en GeoJSON, par parties quand le
//! service le permet, et les range au fur et à mesure dans une copie locale.
//! Norme : <https://www.ogc.org/standard/wfs/>.

use std::fmt;
use std::io::{BufReader, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use gisele_core::crs::Crs;
use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::address::{encode, endpoint, with_parameters};
use crate::catalog::{Catalog, Offer, Unfit};
use crate::copy::Copy;
use crate::fetch::{FetchError, HttpFetcher};
use crate::wkb::Shape;
use crate::xml::Node;
use crate::{Field, ReadError, Value};

/// Nombre d'entités demandées à la fois, au plus. Certains services en limitent bien plus le nombre.
const MAX_PAGE: usize = 20_000;
/// Parties demandées en même temps.
const WORKERS: usize = 4;
/// Temps laissé à un service pour compter ses entités. Une grosse couche peut lui en demander
/// beaucoup, et l'on s'en passe très bien.
const COUNTING: Duration = Duration::from_secs(30);
/// Entités reçues qui attendent d'être écrites.
const WAITING: usize = 2000;

/// Comment demander les entités d'une couche.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parts {
    /// Nombre d'entités à demander à la fois. `None` : tout d'un coup, le service ne sait pas faire
    /// autrement.
    pub page: Option<usize>,
    /// La version 2 a changé le nom de quelques réglages.
    pub recent: bool,
}

/// Lit la liste des couches. `asked` : l'adresse où elle a été demandée.
pub(crate) fn read(root: &Node, asked: &str) -> Result<Catalog, ReadError> {
    let list = root.get("FeatureTypeList").ok_or(ReadError::Content)?;
    let version = root.attribute("version").unwrap_or("2.0.0");
    let recent = version.starts_with('2');
    let metadata = root.get("OperationsMetadata");
    let operation = metadata.and_then(|own| {
        let mut all = own.all("Operation");
        all.find(|own| own.attribute("name") == Some("GetFeature"))
    });
    // La version 1.0 écrit tout autrement.
    let old = root.get("Capability/Request/GetFeature");
    let told = operation
        .and_then(|own| own.get("DCP/HTTP/Get")?.attribute("href"))
        .or_else(|| old?.get("DCPType/HTTP/Get")?.attribute("onlineResource"));
    let address = endpoint(told.unwrap_or(asked), asked);
    let parameters = operation.into_iter().flat_map(|own| own.all("Parameter"));
    let formats = parameters
        .filter(|own| own.attribute("name") == Some("outputFormat"))
        .flat_map(|own| own.get("AllowedValues").unwrap_or(own).all("Value"))
        .map(Node::content);
    let common = formats
        .filter_map(|format| Some((rank(format)?, format)))
        .min();
    let constraints = [metadata, operation].into_iter().flatten();
    let constraints: Vec<&Node> = constraints.flat_map(|own| own.all("Constraint")).collect();
    let constraint = |name: &str| {
        let own = constraints
            .iter()
            .find(|own| own.attribute("name") == Some(name))?;
        own.text("DefaultValue")
            .or_else(|| own.text("AllowedValues/Value"))
    };
    let by_parts = constraint("ImplementsResultPaging").is_some_and(|own| own == "TRUE");
    let most = constraint("CountDefault").and_then(|own| own.parse().ok());
    let parts = Parts {
        page: (recent && by_parts).then(|| most.unwrap_or(MAX_PAGE).clamp(1, MAX_PAGE)),
        recent,
    };
    let offers = list.all("FeatureType").filter_map(|own| {
        let id = own.text("Name")?;
        let formats = own.all("OutputFormats").flat_map(|own| own.all("Format"));
        let own_format = formats.filter_map(|own| Some((rank(own.content())?, own.content())));
        let format = own_format.min().or(common);
        let keywords = own
            .get("Keywords")
            .into_iter()
            .flat_map(|all| all.all("Keyword"));
        let asked = [
            ("SERVICE", "WFS".to_owned()),
            ("REQUEST", "GetFeature".to_owned()),
            ("VERSION", version.to_owned()),
            (if recent { "TYPENAMES" } else { "TYPENAME" }, encode(id)),
            (
                "OUTPUTFORMAT",
                encode(format.map_or("application/json", |(_, format)| format)),
            ),
        ];
        // GeoServer invente un titre à celles qui n'en ont pas.
        let title = own
            .text("Title")
            .filter(|title| *title != format!("{id}.title"));
        // Une vieille version ne dit pas toujours quels formats elle connaît.
        let known = format.is_some() || old.is_some();
        Some(Offer {
            id: id.to_owned(),
            title: title.unwrap_or(id).to_owned(),
            about: own.text("Abstract").map(str::to_owned),
            keywords: keywords.map(|own| own.content().to_owned()).collect(),
            address: with_parameters(&address, asked),
            region: region(own),
            parts: Some(parts),
            trouble: (!known).then_some(Unfit::Data),
            ..Offer::default()
        })
    });
    let title = root
        .text("ServiceIdentification/Title")
        .or(root.text("Service/Title"));
    Ok(Catalog {
        title: title.map(str::to_owned),
        provider: root.text("ServiceProvider/ProviderName").map(str::to_owned),
        layers: offers.collect(),
    })
}

/// Préférence pour un format. `None` : ce n'est pas du GeoJSON.
fn rank(format: &str) -> Option<u8> {
    match format.to_ascii_lowercase().as_str() {
        "application/json" => Some(0),
        "application/geo+json" | "application/geojson" | "geojson" => Some(1),
        "json" => Some(2),
        other if other.contains("geojson") => Some(3),
        _ => None,
    }
}

fn region(layer: &Node) -> Option<[f64; 4]> {
    let pair = |name: &str| {
        let text = layer.text(&format!("WGS84BoundingBox/{name}"))?;
        let mut numbers = text.split_whitespace().map(str::parse::<f64>);
        Some([numbers.next()?.ok()?, numbers.next()?.ok()?])
    };
    let [[west, south], [east, north]] = match layer.get("LatLongBoundingBox") {
        Some(own) => {
            let side = |name: &str| own.attribute(name)?.parse::<f64>().ok();
            [
                [side("minx")?, side("miny")?],
                [side("maxx")?, side("maxy")?],
            ]
        }
        None => [pair("LowerCorner")?, pair("UpperCorner")?],
    };
    (west <= east && south <= north).then_some([west, south, east, north])
}

/// Entités à demander. `address` : voir [`Offer::address`], avec ses clés.
#[derive(Clone, PartialEq)]
pub struct Wanted {
    pub address: String,
    pub parts: Parts,
    /// Ouest, sud, est, nord, en degrés. `None` : toutes.
    pub zone: Option<[f64; 4]>,
}

impl Wanted {
    fn url(&self, more: &[(&str, String)]) -> String {
        let zone = self.zone.map(|[west, south, east, north]| {
            // Ce nom-là veut toujours la longitude d'abord.
            let system = if self.parts.recent {
                "urn:ogc:def:crs:OGC:1.3:CRS84"
            } else {
                "EPSG:4326"
            };
            ("BBOX", format!("{west},{south},{east},{north},{system}"))
        });
        with_parameters(&self.address, zone.into_iter().chain(more.iter().cloned()))
    }

    /// Une partie, d'après son rang et sa taille.
    fn part(&self, start: usize, count: usize) -> String {
        if self.parts.page.is_none() {
            return self.url(&[]);
        }
        let mut asked = vec![("COUNT", count.to_string())];
        // GeoServer refuse ce réglage, même à zéro, pour une table sans numéro de ligne.
        if start > 0 {
            asked.push(("STARTINDEX", start.to_string()));
        }
        self.url(&asked)
    }

    /// Nombre d'entités. `None` : le service répond, mais ne sait pas les compter.
    pub fn count(&self, fetcher: &HttpFetcher) -> Result<Option<usize>, FetchError> {
        // La réponse à cette question est en XML, que certains services refusent si l'on demande du
        // JSON, et d'autres si l'on ne demande rien.
        let asked = self.url(&[("RESULTTYPE", "hits".into())]);
        let (path, query) = asked.split_once('?').unwrap_or((&asked, ""));
        let kept = query
            .split('&')
            .filter(|pair| !pair.starts_with("OUTPUTFORMAT="));
        let asked = format!("{path}?{}", kept.collect::<Vec<_>>().join("&"));
        let clock = Instant::now();
        let text = match fetcher.stream(&asked, Some(COUNTING)) {
            Ok(mut answer) => {
                let mut start = Vec::new();
                let _ = answer.by_ref().take(20_000).read_to_end(&mut start);
                String::from_utf8_lossy(&start).into_owned()
            }
            Err(FetchError::Status(401 | 403)) => return Err(FetchError::Status(403)),
            // Il a répondu trop tard, et non pas du tout.
            Err(FetchError::Network) if clock.elapsed() >= COUNTING => return Ok(None),
            Err(FetchError::Network) => return Err(FetchError::Network),
            Err(FetchError::Status(_)) => String::new(),
        };
        let number = |name: &str| {
            let (_, rest) = text.split_once(&format!("{name}=\""))?;
            rest.split('"').next()?.parse().ok()
        };
        if let Some(count) = number("numberMatched").or_else(|| number("numberOfFeatures")) {
            return Ok(Some(count));
        }
        // Sinon, une seule entité : GeoServer dit alors combien il y en a en tout.
        let limit = if self.parts.recent {
            "COUNT"
        } else {
            "MAXFEATURES"
        };
        let answer = fetcher.stream(&self.url(&[(limit, "1".into())]), Some(COUNTING))?;
        let part = read_part(answer, &mut |_| true);
        Ok(part.ok().and_then(|part| part.matched))
    }
}

/// Pourquoi un téléchargement n'a pas abouti.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lost {
    /// L'utilisateur l'a arrêté.
    Stopped,
    Network,
    Refused,
    /// La réponse n'est pas du GeoJSON.
    Content,
    /// Le service n'en donne qu'une partie, et ne sait pas donner la suite.
    Partial,
    /// Aucune entité.
    Empty,
    /// La copie ne peut pas être écrite : disque plein, par exemple.
    Disk,
}

impl Lost {
    pub fn code(self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Network => "service_network",
            Self::Refused => "service_refused",
            Self::Content => "service_data",
            Self::Partial => "service_partial",
            Self::Empty => "service_empty",
            Self::Disk => "copy_disk",
        }
    }
}

impl From<FetchError> for Lost {
    fn from(error: FetchError) -> Self {
        match error {
            FetchError::Status(401 | 403) => Self::Refused,
            FetchError::Status(_) => Self::Content,
            FetchError::Network => Self::Network,
        }
    }
}

impl From<ReadError> for Lost {
    fn from(_: ReadError) -> Self {
        Self::Disk
    }
}

/// Télécharge des entités dans un fichier GeoPackage. `total` : leur nombre, s'il est connu.
/// `progress` reçoit le nombre de celles qui sont arrivées, et dit s'il faut continuer.
pub fn download(
    wanted: &Wanted,
    fetcher: &HttpFetcher,
    path: &Path,
    total: Option<usize>,
    progress: impl Fn(usize) -> bool + Sync,
) -> Result<usize, Lost> {
    match attempt(wanted, fetcher, path, total, &progress) {
        // Il annonce savoir les donner par parties, mais pas pour cette couche : tout d'un coup.
        Err(Lost::Content) if wanted.parts.page.is_some() => {
            let parts = Parts {
                page: None,
                ..wanted.parts
            };
            let whole = Wanted {
                parts,
                ..wanted.clone()
            };
            attempt(&whole, fetcher, path, total, &progress)
        }
        other => other,
    }
}

fn attempt(
    wanted: &Wanted,
    fetcher: &HttpFetcher,
    path: &Path,
    total: Option<usize>,
    progress: &(impl Fn(usize) -> bool + Sync),
) -> Result<usize, Lost> {
    let mut copy = Copy::create(path)?;
    let (sender, receiver) = sync_channel::<Entity>(WAITING);
    let got = AtomicUsize::new(0);
    // Dès qu'une partie échoue, les autres ne servent plus à rien.
    let over = AtomicBool::new(false);
    let crs = std::sync::OnceLock::new();
    let take = |start: usize, count: usize, sender: &SyncSender<Entity>| -> Result<usize, Lost> {
        let url = wanted.part(start, count);
        // Un service chargé oublie parfois une demande : une seconde fois suffit.
        let answer = fetcher.stream(&url, None).or_else(|error| match error {
            FetchError::Network => fetcher.stream(&url, None),
            other => Err(other),
        })?;
        let part = read_part(answer, &mut |entity| {
            let sent = sender.send(entity).is_ok();
            let now = got.fetch_add(1, Ordering::Relaxed) + 1;
            sent && !over.load(Ordering::Relaxed) && progress(now)
        })?;
        crs.get_or_init(|| part.crs);
        Ok(part.count)
    };
    let all = |sender: SyncSender<Entity>| -> Result<(), Lost> {
        let Some(page) = wanted.parts.page else {
            let count = take(0, 0, &sender)?;
            let whole = total.is_none_or(|total| count >= total);
            return if whole { Ok(()) } else { Err(Lost::Partial) };
        };
        // La première dit combien le service en donne vraiment à la fois.
        let page = match take(0, page, &sender)? {
            0 => return Ok(()),
            count => count.min(page),
        };
        let parts = total.map_or(1, |total| total.div_ceil(page));
        let next = AtomicUsize::new(1);
        let work = |sender: SyncSender<Entity>| -> Result<(), Lost> {
            loop {
                let rank = next.fetch_add(1, Ordering::Relaxed);
                if rank >= parts || over.load(Ordering::Relaxed) {
                    return Ok(());
                }
                // Seule la dernière peut être plus courte : ailleurs, il en manquerait.
                let found = take(rank * page, page, &sender).and_then(|count| {
                    let short = count < page && rank + 1 < parts;
                    if short { Err(Lost::Partial) } else { Ok(()) }
                });
                if let Err(error) = found {
                    over.store(true, Ordering::Relaxed);
                    return Err(error);
                }
            }
        };
        thread::scope(|scope| {
            let count = WORKERS.min(parts.saturating_sub(1));
            let workers: Vec<_> = (0..count)
                .map(|_| {
                    let sender = sender.clone();
                    scope.spawn(|| work(sender))
                })
                .collect();
            let results = workers
                .into_iter()
                .map(|own| own.join().unwrap_or(Err(Lost::Content)));
            // La vraie cause, et non l'arrêt des autres.
            let errors = results.filter_map(Result::err);
            errors
                .min_by_key(|error| *error == Lost::Stopped)
                .map_or(Ok(()), Err)
        })?;
        // Un total manquant, ou limité par le service, qui est alors un nombre rond : on continue tant
        // qu'il en vient.
        let mut start = parts * page;
        let limited = total.is_none_or(|total| total % 100 == 0);
        while limited && start == got.load(Ordering::Relaxed) {
            match take(start, page, &sender)? {
                0 => break,
                count => start += count,
            }
        }
        Ok(())
    };
    let received = thread::scope(|scope| {
        let reader = scope.spawn(|| all(sender));
        let mut written = Ok(());
        for entity in receiver {
            if written.is_ok() {
                written = copy.add(entity);
                if written.is_err() {
                    over.store(true, Ordering::Relaxed);
                }
            }
        }
        let received = reader.join().unwrap_or(Err(Lost::Content));
        written.map_err(Lost::from).and(received)
    });
    let crs = crs.into_inner().unwrap_or(Some(Crs::WGS_84));
    if let Err(error) = received {
        drop(copy);
        Copy::discard(path);
        return Err(error);
    }
    match copy.finish(crs)? {
        0 => {
            let _ = std::fs::remove_file(path);
            Err(Lost::Empty)
        }
        count => Ok(count),
    }
}

/// Entité reçue, prête à être écrite.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Entity {
    pub shape: Option<Shape>,
    pub fields: Vec<Field>,
}

/// Ce que dit une partie, en plus de ses entités.
struct Part {
    count: usize,
    matched: Option<usize>,
    /// Système des coordonnées. `None` : Gisèle ne le connaît pas.
    crs: Option<Crs>,
}

/// Lit une réponse au fil de son arrivée. `each` reçoit chaque entité, et dit s'il faut continuer.
fn read_part(answer: impl Read, each: &mut dyn FnMut(Entity) -> bool) -> Result<Part, Lost> {
    let mut stopped = false;
    let mut part = Part {
        count: 0,
        matched: None,
        crs: Some(Crs::WGS_84),
    };
    let mut found = false;
    let collection = Collection {
        each: &mut |entity| {
            let go_on = each(entity);
            stopped |= !go_on;
            go_on
        },
        part: &mut part,
        found: &mut found,
    };
    let mut reader =
        serde_json::Deserializer::from_reader(BufReader::with_capacity(1 << 16, answer));
    match collection.deserialize(&mut reader) {
        Ok(()) if found => Ok(part),
        _ if stopped => Err(Lost::Stopped),
        Err(error) if error.is_io() => Err(Lost::Network),
        // Coupée en route, la réponse s'arrête au milieu d'une phrase.
        Err(error) if error.is_eof() && part.count > 0 => Err(Lost::Network),
        _ => Err(Lost::Content),
    }
}

struct Collection<'a> {
    each: &'a mut dyn FnMut(Entity) -> bool,
    part: &'a mut Part,
    found: &'a mut bool,
}

impl<'de> DeserializeSeed<'de> for Collection<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, reader: D) -> Result<(), D::Error> {
        reader.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for Collection<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("une collection GeoJSON")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "features" => {
                    *self.found = true;
                    map.next_value_seed(Features {
                        each: self.each,
                        count: &mut self.part.count,
                    })?;
                }
                "numberMatched" | "totalFeatures" => {
                    let count = map.next_value::<Json>()?.as_u64();
                    self.part.matched = self.part.matched.or(count.map(|count| count as usize));
                }
                "crs" => {
                    let own = map.next_value::<Json>()?;
                    if !own.is_null() {
                        let name = own.pointer("/properties/name").and_then(Json::as_str);
                        self.part.crs = name.and_then(Crs::from_name);
                    }
                }
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(())
    }
}

struct Features<'a> {
    each: &'a mut dyn FnMut(Entity) -> bool,
    count: &'a mut usize,
}

impl<'de> DeserializeSeed<'de> for Features<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, reader: D) -> Result<(), D::Error> {
        reader.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Features<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("une liste d'entités")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<(), A::Error> {
        #[derive(Deserialize)]
        struct Feature {
            geometry: Option<Shape>,
            properties: Option<serde_json::Map<String, Json>>,
        }
        while let Some(Feature {
            geometry,
            properties,
        }) = list.next_element()?
        {
            *self.count += 1;
            let fields = properties.unwrap_or_default().into_iter();
            let entity = Entity {
                shape: geometry,
                fields: fields
                    .map(|(name, value)| Field {
                        name,
                        value: Value::json(value),
                    })
                    .collect(),
            };
            if !(self.each)(entity) {
                return Err(serde::de::Error::custom("arrêté"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use flate2::Compression;
    use flate2::write::GzEncoder;
    use gisele_core::layer::GeometryKind;

    use super::*;
    use crate::{Contents, read_catalog, read_file};

    /// Petit serveur, sur cet ordinateur. Il garde ce qu'on lui demande, et compresse ses réponses.
    fn server(answer: impl Fn(&str) -> (u16, String) + Send + Sync + 'static) -> (String, Asked) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = format!("http://{}/ows", listener.local_addr().unwrap());
        let asked = Asked::default();
        let kept = asked.clone();
        let answer = Arc::new(answer);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (mut stream, kept, answer) = (stream.unwrap(), kept.clone(), answer.clone());
                thread::spawn(move || {
                    let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
                    let first = lines.next().unwrap_or_default();
                    let _ = lines.find(|line| line.is_empty());
                    let (status, text) = answer(&first);
                    kept.lock().unwrap().push(first);
                    let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
                    packed.write_all(text.as_bytes()).unwrap();
                    let body = packed.finish().unwrap();
                    let head = format!(
                        "HTTP/1.1 {status} X\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\
                         Connection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&body);
                });
            }
        });
        (host, asked)
    }

    type Asked = Arc<Mutex<Vec<String>>>;

    fn setting(line: &str, name: &str) -> Option<usize> {
        let (_, rest) = line.split_once(&format!("{name}="))?;
        rest.split(['&', ' ']).next()?.parse().ok()
    }

    /// Communes numérotées, comme les donne GeoServer : le système vient après les entités.
    fn communes(line: &str, total: usize, most: usize) -> (u16, String) {
        if line.contains("hits") {
            let text =
                format!(r#"<wfs:FeatureCollection numberMatched="{total}" numberReturned="0"/>"#);
            return (200, text);
        }
        let start = setting(line, "STARTINDEX").unwrap_or(0);
        let count = setting(line, "COUNT").unwrap_or(total).min(most);
        let all = (start..total.min(start + count)).map(|k| {
            let x = 700_000 + k;
            format!(
                r#"{{"type":"Feature","id":"c.{k}","geometry":{{"type":"MultiPolygon","coordinates":
                [[[[{x},6600000,12.5],[{x}.5,6600000,12.5],[{x}.5,6600001,1e1],[{x},6600000,0]]]]}},
                "properties":{{"fid":"n° {k}","pop":{k},"part":{},"vide":null,"chef":{}}}}}"#,
                k as f64 / 4.0,
                k % 2 == 0
            )
        });
        let text = format!(
            r#"{{"type":"FeatureCollection","features":[{}],"totalFeatures":{total},
            "crs":{{"type":"name","properties":{{"name":"urn:ogc:def:crs:EPSG::2154"}}}}}}"#,
            all.collect::<Vec<_>>().join(",")
        );
        (200, text)
    }

    fn wanted(host: &str, page: Option<usize>) -> Wanted {
        Wanted {
            address: format!("{host}?key=CLE&REQUEST=GetFeature&OUTPUTFORMAT=application%2Fjson"),
            parts: Parts { page, recent: true },
            zone: Some([4.5, 43.5, 5.5, 44.5]),
        }
    }

    fn fetcher() -> HttpFetcher {
        HttpFetcher::new("Gisele/essai").unwrap()
    }

    #[test]
    fn a_layer_arrives_in_parts_and_reads_back_as_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("copies").join("communes.gpkg");
        // Le service en donne moins à la fois qu'on ne lui en demande.
        let (host, asked) = server(|line| communes(line, 1234, 100));
        let wanted = wanted(&host, Some(500));
        assert_eq!(wanted.count(&fetcher()), Ok(Some(1234)));
        let most = AtomicUsize::new(0);
        let got = download(&wanted, &fetcher(), &path, Some(1234), |count| {
            most.fetch_max(count, Ordering::Relaxed);
            true
        });
        assert_eq!((got, most.into_inner()), (Ok(1234), 1234));
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 1 + 13, "compter, puis treize parties");
        let zone = "BBOX=4.5,43.5,5.5,44.5,urn:ogc:def:crs:OGC:1.3:CRS84";
        assert!(
            asked
                .iter()
                .all(|line| line.contains(zone) && line.contains("key=CLE"))
        );

        let Ok(Contents::Layer(layer)) = read_file(&path) else {
            panic!("illisible")
        };
        assert_eq!(layer.crs, Some(Crs::LAMBERT_93));
        assert_eq!(layer.data.kind(), Some(GeometryKind::Polygons));
        assert_eq!(
            (layer.data.features, layer.data.polygons.len()),
            (1234, 1234)
        );
        let all: Vec<usize> = (0..1234).collect();
        let page = layer.attributes.page(&all).unwrap();
        // Le champ « fid » du service reste à lui, et notre numéro ne se voit pas.
        let names: Vec<(&str, bool)> = (page.columns.iter())
            .map(|own| (own.name.as_str(), own.numeric))
            .collect();
        let expected = [
            ("fid", false),
            ("pop", true),
            ("part", true),
            ("vide", false),
            ("chef", false),
        ];
        assert_eq!(names, expected);
        // Arrivées dans le désordre, elles y sont toutes, et chacune avec ses valeurs.
        let mut met: Vec<usize> = Vec::new();
        for (row, polygon) in page.rows.iter().zip(&layer.data.polygons) {
            let Value::Number(pop) = row[1] else {
                panic!("{:?}", row[1])
            };
            assert_eq!(polygon[0][0], [700_000.0 + pop, 6_600_000.0]);
            assert_eq!(row[0], Value::Text(format!("n° {pop}")));
            assert_eq!(row[2], Value::Number(pop / 4.0));
            assert_eq!(row[3..], [Value::Empty, Value::Boolean(pop % 2.0 == 0.0)]);
            met.push(pop as usize);
        }
        met.sort_unstable();
        assert_eq!(met, all);
    }

    #[test]
    fn a_service_may_not_count_or_not_cut() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.gpkg");
        // MapServer s'arrête de compter à sa limite, et continue pourtant de donner.
        let (host, _) = server(|line| communes(line, 250, 100));
        let own = wanted(&host, Some(100));
        assert_eq!(
            download(&own, &fetcher(), &path, Some(100), |_| true),
            Ok(250)
        );
        assert_eq!(download(&own, &fetcher(), &path, None, |_| true), Ok(250));
        // Un service qui ne sait rien découper donne tout, ou s'arrête sans le dire.
        let whole = wanted(&host, None);
        let ask = |total| download(&whole, &fetcher(), &path, total, |_| true);
        assert_eq!(ask(Some(100)), Ok(100));
        assert_eq!(ask(Some(250)), Err(Lost::Partial));
        // Comme au Shom : par parties, sauf si la table n'a pas de numéro de ligne.
        let (host, asked) = server(|line| match line.contains("STARTINDEX") {
            true => (200, "<ows:ExceptionReport/>".into()),
            false => communes(line, 250, 1000),
        });
        let own = wanted(&host, Some(100));
        assert_eq!(
            download(&own, &fetcher(), &path, Some(250), |_| true),
            Ok(250)
        );
        assert_eq!(
            asked.lock().unwrap().len(),
            1 + 2 + 1,
            "deux refus, puis tout"
        );
        // Une seule partie suffit : rien à lui demander de plus.
        let small = wanted(&host, Some(500));
        asked.lock().unwrap().clear();
        assert_eq!(
            download(&small, &fetcher(), &path, Some(250), |_| true),
            Ok(250)
        );
        assert_eq!(asked.lock().unwrap().len(), 1);
        // Refuser de compter n'empêche pas de donner une entité, qui dit le total.
        let (host, asked) = server(|line| match line.contains("hits") {
            true => (400, "<ExceptionReport/>".into()),
            false => communes(line, 42, 100),
        });
        assert_eq!(wanted(&host, Some(100)).count(&fetcher()), Ok(Some(42)));
        assert!(
            asked.lock().unwrap()[1].contains("COUNT=1&")
                || asked.lock().unwrap()[1].contains("COUNT=1 ")
        );
    }

    #[test]
    fn a_table_has_no_shapes() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.gpkg");
        let (host, _) = server(|_| {
            let one =
                |k| format!(r#"{{"geometry":null,"properties":{{"code":"0{k}","Code":{k}}}}}"#);
            let all: Vec<String> = (0..3).map(one).collect();
            (200, format!(r#"{{"features":[{}]}}"#, all.join(",")))
        });
        let own = wanted(&host, None);
        assert_eq!(download(&own, &fetcher(), &path, None, |_| true), Ok(3));
        let Ok(Contents::Layer(layer)) = read_file(&path) else {
            panic!("{:?}", read_file(&path).map(|_| ()))
        };
        assert_eq!((layer.data.kind(), layer.data.features), (None, 3));
        // Deux champs qui ne diffèrent que par leurs majuscules, et un code gardé tel quel.
        let page = layer.attributes.page(&[1]).unwrap();
        let names: Vec<&str> = page.columns.iter().map(|own| own.name.as_str()).collect();
        assert_eq!(names, ["code", "Code_2"]);
        assert_eq!(page.rows[0], [Value::Text("01".into()), Value::Number(1.0)]);
    }

    #[test]
    fn nothing_is_left_when_it_fails() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.gpkg");
        let run = |answer: fn(&str) -> (u16, String), go_on: fn(usize) -> bool| {
            let (host, _) = server(answer);
            let found = download(
                &wanted(&host, Some(100)),
                &fetcher(),
                &path,
                Some(1000),
                go_on,
            );
            assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
            found
        };
        let all = |line: &str| communes(line, 1000, 100);
        assert_eq!(run(all, |count| count < 300), Err(Lost::Stopped));
        // Une partie manque : mieux vaut rien qu'une couche trouée.
        let broken = |line: &str| match setting(line, "STARTINDEX") {
            Some(300) => (500, String::new()),
            _ => communes(line, 1000, 100),
        };
        assert_eq!(run(broken, |_| true), Err(Lost::Partial));
        assert_eq!(run(|_| (401, String::new()), |_| true), Err(Lost::Refused));
        let page = |_: &str| (200, "<ExceptionReport/>".to_owned());
        assert_eq!(run(page, |_| true), Err(Lost::Content));
        let other = |_: &str| (200, r#"{"exceptions":[]}"#.to_owned());
        assert_eq!(run(other, |_| true), Err(Lost::Content));
        let none = |line: &str| communes(line, 0, 100);
        assert_eq!(run(none, |_| true), Err(Lost::Empty));
        let away = Wanted {
            address: "http://127.0.0.1:9/ows?a=1".into(),
            ..wanted("", Some(10))
        };
        assert_eq!(
            download(&away, &fetcher(), &path, None, |_| true),
            Err(Lost::Network)
        );
    }

    #[test]
    fn layers_say_how_to_be_asked() {
        // Comme GeoServer et la Géoplateforme.
        let text = r#"<wfs:WFS_Capabilities version="2.0.0" xmlns:wfs="w" xmlns:ows="o" xmlns:xlink="x">
            <ows:ServiceIdentification><ows:Title>Données</ows:Title></ows:ServiceIdentification>
            <ows:ServiceProvider><ows:ProviderName>IGN</ows:ProviderName></ows:ServiceProvider>
            <ows:OperationsMetadata><ows:Operation name="GetFeature"><ows:DCP><ows:HTTP>
              <ows:Get xlink:href="http://localhost:8080/wfs/ows"/></ows:HTTP></ows:DCP>
              <ows:Parameter name="outputFormat"><ows:AllowedValues><ows:Value>GML2</ows:Value>
              <ows:Value>application/vnd.ogc.fg+json</ows:Value><ows:Value>json</ows:Value>
              <ows:Value>application/json</ows:Value></ows:AllowedValues></ows:Parameter>
              <ows:Constraint name="CountDefault"><ows:NoValues/><ows:DefaultValue>5000
              </ows:DefaultValue></ows:Constraint></ows:Operation>
              <ows:Constraint name="ImplementsResultPaging"><ows:DefaultValue>TRUE</ows:DefaultValue>
              </ows:Constraint></ows:OperationsMetadata>
            <FeatureTypeList><FeatureType><Name>bd:bâti</Name><Title>Bâtiments</Title>
              <ows:Keywords><ows:Keyword>ville</ows:Keyword></ows:Keywords>
              <ows:WGS84BoundingBox><ows:LowerCorner>-5 41</ows:LowerCorner>
              <ows:UpperCorner>10 51</ows:UpperCorner></ows:WGS84BoundingBox></FeatureType>
              <FeatureType><Name>bd:eau</Name><Title>bd:eau.title</Title></FeatureType>
            </FeatureTypeList></wfs:WFS_Capabilities>"#;
        let asked = "https://cartes.fr/ows?key=CLE&SERVICE=WFS&REQUEST=GetCapabilities";
        let catalog = read_catalog(text.as_bytes(), asked).unwrap();
        assert_eq!(catalog.provider.as_deref(), Some("IGN"));
        let [built, water] = &catalog.layers[..] else {
            panic!("deux couches")
        };
        assert_eq!(
            built.address,
            "https://cartes.fr/wfs/ows?key=CLE&SERVICE=WFS&REQUEST=GetFeature&VERSION=2.0.0\
             &TYPENAMES=bd:b%C3%A2ti&OUTPUTFORMAT=application%2Fjson"
        );
        let parts = Parts {
            page: Some(5000),
            recent: true,
        };
        assert_eq!((built.parts, built.trouble), (Some(parts), None));
        assert_eq!(built.region, Some([-5.0, 41.0, 10.0, 51.0]));
        // Un titre que GeoServer a inventé ne vaut pas mieux que le nom.
        assert_eq!(water.title, "bd:eau");

        // Sans GeoJSON, il n'y a rien à en faire.
        let gml = text.replace("json", "xml");
        let catalog = read_catalog(gml.as_bytes(), asked).unwrap();
        assert_eq!(catalog.layers[0].trouble, Some(Unfit::Data));
    }
}
