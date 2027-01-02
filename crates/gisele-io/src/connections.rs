//! Connexions que QGIS enregistre dans un fichier : clic droit sur « XYZ Tiles » ou « WMS/WMTS »,
//! puis « Enregistrer les connexions ».

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::{ReadError, address};

/// Nom que QGIS donne à l'ensemble de ce fichier, puis à chaque connexion.
const KINDS: [(&str, &str); 3] = [
    ("qgsXYZTilesConnections", "xyztiles"),
    ("qgsWMSConnections", "wms"),
    ("qgsWFSConnections", "wfs"),
];

/// Connexion, telle que le fichier la décrit. Son adresse peut contenir une clé.
#[derive(Clone, Default, PartialEq)]
pub struct Connection {
    pub name: String,
    pub url: String,
    /// Plus petit et plus grand zoom. `None` : le fichier ne le dit pas.
    pub zooms: [Option<u8>; 2],
    pub referer: Option<String>,
    pub login: Option<(String, String)>,
    /// Images faites pour les écrans à forte densité.
    pub dense: bool,
    /// Service entier, WMS ou WMTS, et non des images.
    pub whole: bool,
}

/// Connexions d'un fichier, dans son ordre.
pub fn read_connections(text: &str) -> Result<Vec<Connection>, ReadError> {
    let mut reader = Reader::from_str(text);
    let mut known = None;
    let mut found = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(element) | Event::Empty(element)) => {
                let name = element.name();
                if let Some((_, own)) = KINDS.iter().find(|(root, _)| *root == name.as_ref()) {
                    known = Some(*own);
                } else if known == Some(name.as_ref()) {
                    found.extend(read(&element));
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => return Err(ReadError::Content),
        }
    }
    if known.is_some() {
        Ok(found)
    } else {
        Err(ReadError::Content)
    }
}

/// `None` : elle n'a pas d'adresse.
fn read(element: &BytesStart) -> Option<Connection> {
    let get = |name: &str| {
        let own = element.try_get_attribute(name).ok()??;
        let text = own.normalized_value(XmlVersion::Implicit1_0).ok()?;
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    };
    let zoom = |name| {
        // QGIS écrit -1 quand il n'y a pas de limite.
        let zoom: i32 = get(name)?.parse().ok()?;
        u8::try_from(zoom).ok()
    };
    let url = get("url")?;
    // L'adresse d'un service ne dit pas toujours de quel type il est, mais le fichier si.
    let data = element.name().as_ref() == "wfs";
    Some(Connection {
        name: get("name").unwrap_or_default(),
        url: if data {
            address::of_service(&url, Some("WFS"))
        } else {
            url
        },
        zooms: [zoom("zmin"), zoom("zmax")],
        referer: get("referer").or_else(|| get("http-header:referer")),
        login: get("username").map(|name| (name, get("password").unwrap_or_default())),
        dense: get("tilePixelRatio").is_some_and(|ratio| ratio == "2"),
        whole: element.name().as_ref() != "xyztiles",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_from_qgis_is_read() {
        let text = r#"<!DOCTYPE connections>
<qgsXYZTilesConnections version="1.0">
  <xyztiles name="Rues &amp; places" authcfg="" password="" referer="" tilePixelRatio="0"
    url="https://a.org/{z}/{x}/{y}.png?v=1&amp;key=un" username="" zmax="18" zmin="0"/>
  <xyztiles url="https://b.org/{z}/{x}/{y}@2x.png" name="Dense" zmin="-1" zmax="-1"
    tilePixelRatio="2" username="moi" password="a&lt;b" referer="https://c.org"/>
  <xyztiles name="Sans adresse"/>
</qgsXYZTilesConnections>"#;
        let found = read_connections(text).unwrap_or_default();
        let names: Vec<&str> = found.iter().map(|own| &*own.name).collect();
        assert_eq!(names, ["Rues & places", "Dense"]);
        let [streets, dense] = &found[..] else {
            unreachable!()
        };
        assert_eq!(streets.url, "https://a.org/{z}/{x}/{y}.png?v=1&key=un");
        assert_eq!(streets.zooms, [Some(0), Some(18)]);
        assert!(streets.login.is_none() && streets.referer.is_none() && !streets.dense);
        assert_eq!(dense.zooms, [None, None]);
        assert_eq!(dense.login, Some(("moi".into(), "a<b".into())));
        assert_eq!(dense.referer.as_deref(), Some("https://c.org"));
        assert!(dense.dense);
    }

    #[test]
    fn data_services_from_qgis_say_what_they_are() {
        let text = r#"<qgsWFSConnections version="1.1">
            <wfs name="Nu" url="https://a.org/geoserver/ows" version="auto" username="moi" password="b"/>
            <wfs name="Dit" url="https://b.org/wfs?map=c&amp;SERVICE=WFS&amp;VERSION=2.0.0"/>
            </qgsWFSConnections>"#;
        let found = read_connections(text).unwrap_or_default();
        let services = found.iter().map(|own| (&*own.url, own.whole));
        let expected = [
            ("https://a.org/geoserver/ows?SERVICE=WFS", true),
            ("https://b.org/wfs?map=c&SERVICE=WFS", true),
        ];
        assert_eq!(services.collect::<Vec<_>>(), expected);
        assert!(found[0].login.is_some());
    }

    #[test]
    fn another_file_is_refused() {
        for text in ["", "<html><body/></html>", "{}", "<qgsPgConnections/>"] {
            assert!(read_connections(text).is_err(), "{text}");
        }
        assert!(read_connections("<qgsXYZTilesConnections/>").is_ok());
    }
}
