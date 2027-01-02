//! Réponse d'un service à un clic : ce qu'il y a à cet endroit. Chaque serveur a sa façon de
//! l'écrire.

use serde::Deserialize;
use serde_json::{Map, Value as Json};

use crate::xml::Node;
use crate::{Field, Value};

/// Côté de la petite image, en pixels, au milieu de laquelle se trouve le clic.
pub(crate) const SIDE: u32 = 101;
/// Nombre d'entités demandées, au plus.
pub(crate) const MOST: usize = 10;

/// Entités trouvées, chacune avec ses attributs. Vide : rien à cet endroit, ou une réponse que l'on
/// ne sait pas lire.
pub fn read_info(bytes: &[u8]) -> Vec<Vec<Field>> {
    let text = String::from_utf8_lossy(bytes);
    let start = text.trim_start();
    let head: String = start
        .chars()
        .take(300)
        .collect::<String>()
        .to_ascii_lowercase();
    let mut found = if start.starts_with('{') {
        from_json(bytes)
    } else if head.contains("<html") || head.starts_with("<table") || head.starts_with("<!doctype")
    {
        from_text(&without_tags(start))
    } else if start.starts_with('<') {
        Node::read(bytes)
            .map(|root| from_xml(&root))
            .unwrap_or_default()
    } else {
        from_text(start)
    };
    found.retain(|fields| !fields.is_empty());
    found.truncate(MOST);
    found
}

/// Sans les géométries, qui peuvent peser des mégaoctets.
fn from_json(bytes: &[u8]) -> Vec<Vec<Field>> {
    #[derive(Deserialize)]
    struct Feature {
        properties: Option<Map<String, Json>>,
    }
    #[derive(Deserialize)]
    struct Features {
        #[serde(default)]
        features: Vec<Feature>,
    }
    let all: Features = serde_json::from_slice(bytes).unwrap_or(Features {
        features: Vec::new(),
    });
    let fields = all.features.into_iter().filter_map(|own| own.properties);
    let field = |(name, value)| Field {
        name,
        value: match value {
            Json::Null => Value::Empty,
            Json::Bool(own) => Value::Boolean(own),
            Json::Number(own) => own.as_f64().map_or(Value::Empty, Value::Number),
            Json::String(own) => Value::Text(own),
            other => Value::Text(other.to_string()),
        },
    };
    fields
        .map(|own| own.into_iter().map(field).collect())
        .collect()
}

fn written(name: &str, text: &str) -> Field {
    let text = text.trim();
    Field {
        name: name.to_owned(),
        value: if text.is_empty() {
            Value::Empty
        } else {
            Value::Text(text.to_owned())
        },
    }
}

/// Une entité est un élément dont les enfants sont des valeurs. QGIS et ArcGIS les écrivent dans des
/// attributs.
fn from_xml(root: &Node) -> Vec<Vec<Field>> {
    /// Ce qui entoure les géométries du GML.
    const SHAPES: [&str; 8] = [
        "boundedBy",
        "Box",
        "Envelope",
        "coordinates",
        "coord",
        "pos",
        "posList",
        "ServiceException",
    ];
    let mut found = Vec::new();
    let mut left = vec![root];
    while let Some(node) = left.pop() {
        let mut fields = Vec::new();
        if node.name == "FIELDS" {
            fields.extend(node.attributes().map(|(name, value)| written(name, value)));
        }
        for child in node.children() {
            let pair = (child.attribute("name"), child.attribute("value"));
            if let ("Attribute", (Some(name), Some(value))) = (&*child.name, pair) {
                fields.push(written(name, value));
            } else if child.children().next().is_none()
                && child.attributes().next().is_none()
                && !SHAPES.contains(&&*child.name)
            {
                fields.push(written(&child.name, child.content()));
            }
        }
        found.push(fields);
        let inner = node
            .children()
            .filter(|child| !SHAPES.contains(&&*child.name));
        // Dans l'ordre du fichier.
        let inner: Vec<&Node> = inner.collect();
        left.extend(inner.into_iter().rev());
    }
    found
}

/// Des lignes « nom = valeur », ou un texte libre.
fn from_text(text: &str) -> Vec<Vec<Field>> {
    let mut found = vec![Vec::new()];
    for line in text.lines() {
        match line.split_once(" = ") {
            Some((name, value)) => {
                let value = value.trim().trim_matches('\'');
                let value = if value == "null" { "" } else { value };
                let last = found.last_mut().expect("toujours une entité");
                last.push(written(name.trim(), value));
            }
            None if found.last().is_some_and(|own: &Vec<Field>| !own.is_empty()) => {
                found.push(Vec::new());
            }
            None => {}
        }
    }
    let empty = found.iter().all(Vec::is_empty);
    let folded = text.to_lowercase();
    let nothing = ["no features", "no results", "aucun"];
    if empty && !text.trim().is_empty() && !nothing.iter().any(|own| folded.contains(own)) {
        return vec![vec![written("", text)]];
    }
    found
}

/// Texte d'une page, une ligne par paragraphe ou par rangée.
fn without_tags(page: &str) -> String {
    let body = page.find("<body").map_or(page, |start| &page[start..]);
    let mut text = String::new();
    let mut rest = body;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        let tag = &rest[start + 1..];
        let end = tag.find('>').unwrap_or(tag.len());
        let name = tag[..end].to_ascii_lowercase();
        let name = name
            .trim_start_matches('/')
            .split([' ', '/'])
            .next()
            .unwrap_or_default()
            .to_owned();
        rest = tag.get(end + 1..).unwrap_or_default();
        if ["style", "script"].contains(&&*name) && !tag.starts_with('/') {
            let close = rest.find("</").unwrap_or(rest.len());
            rest = &rest[close..];
        }
        text.push(
            if ["p", "tr", "br", "div", "li", "h1", "h2", "h3", "table"].contains(&&*name) {
                '\n'
            } else {
                ' '
            },
        );
    }
    text.push_str(rest);
    let text = [
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(text, |text, (code, sign)| text.replace(code, sign));
    let lines = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "));
    lines
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<Vec<(String, String)>> {
        let show = |field: Field| {
            let value = match field.value {
                Value::Empty => "-".to_owned(),
                Value::Text(text) => text,
                Value::Number(number) => number.to_string(),
                other => format!("{other:?}"),
            };
            (field.name, value)
        };
        let found = read_info(text.as_bytes()).into_iter();
        found
            .map(|own| own.into_iter().map(show).collect())
            .collect()
    }

    fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
        all.iter()
            .map(|(a, b)| ((*a).into(), (*b).into()))
            .collect()
    }

    #[test]
    fn every_server_is_understood() {
        // GeoServer et la Géoplateforme.
        let json = r#"{"type":"FeatureCollection","features":[{"id":"a.1","geometry":{"type":"Point",
            "coordinates":[1,2]},"properties":{"nom":"Avignon","pop":91000,"vide":null}},
            {"properties":{"nom":"Le Pontet"}}]}"#;
        let first = pairs(&[("nom", "Avignon"), ("pop", "91000"), ("vide", "-")]);
        assert_eq!(read(json), [first, pairs(&[("nom", "Le Pontet")])]);
        assert!(read(r#"{"type":"FeatureCollection","features":[]}"#).is_empty());
        // MapServer.
        let gml = r#"<?xml version="1.0"?><msGMLOutput xmlns:gml="x"><SOLS_layer>
            <gml:name>Sols</gml:name><SOLS_feature><gml:boundedBy><gml:Box srsName="EPSG:2154">
            <gml:coordinates>1,2 3,4</gml:coordinates></gml:Box></gml:boundedBy>
            <CODE>Cb</CODE><AGE></AGE></SOLS_feature></SOLS_layer></msGMLOutput>"#;
        let found = read(gml);
        assert_eq!(found.last(), Some(&pairs(&[("CODE", "Cb"), ("AGE", "-")])));
        // QGIS, puis ArcGIS.
        let qgis = r#"<GetFeatureInfoResponse><Layer name="a"><Feature id="1">
            <Attribute name="nom" value="Avignon"/><Attribute name="code" value="84007"/>
            </Feature></Layer></GetFeatureInfoResponse>"#;
        assert_eq!(
            read(qgis),
            [pairs(&[("nom", "Avignon"), ("code", "84007")])]
        );
        let arcgis =
            r#"<FeatureInfoResponse><FIELDS NOM="Avignon" CODE="84007"/></FeatureInfoResponse>"#;
        assert_eq!(
            read(arcgis),
            [pairs(&[("NOM", "Avignon"), ("CODE", "84007")])]
        );
        // Du texte, en lignes ou libre, et une page.
        let text = "GetFeatureInfo results:\n\nLayer 'x'\n  Feature 1:\n    nom = 'Avignon'\n    \
            code = '84'\n  Feature 2:\n    nom = 'Nîmes'\n";
        let expected = [
            pairs(&[("nom", "Avignon"), ("code", "84")]),
            pairs(&[("nom", "Nîmes")]),
        ];
        assert_eq!(read(text), expected);
        assert_eq!(read("Altitude 12 m"), [pairs(&[("", "Altitude 12 m")])]);
        let page = "<html><head><style>a{b:c}</style></head><body><table><tr><th>nom</th>\
            <td>Avignon &amp; co</td></tr><tr><td>84</td></tr></table></body></html>";
        assert_eq!(read(page), [pairs(&[("", "nom Avignon & co\n84")])]);
    }

    #[test]
    fn nothing_is_nothing() {
        for empty in [
            "",
            "no features were found",
            "Search returned no results.",
            "<msGMLOutput></msGMLOutput>",
            "<html><body></body></html>",
            "<ServiceExceptionReport><ServiceException code=\"x\">Non</ServiceException>\
             </ServiceExceptionReport>",
            "{cassé",
        ] {
            assert!(read_info(empty.as_bytes()).is_empty(), "{empty}");
        }
    }
}
