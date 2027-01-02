//! Petit arbre d'un fichier XML, pour les listes que publient les services en ligne.

use std::borrow::Cow;

use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::ReadError;

/// Un fichier n'a aucune raison d'aller si profond : il chercherait à épuiser la mémoire.
const MAX_DEPTH: usize = 100;

/// Élément, avec ce qu'il contient. Les préfixes des noms (« ows: ») n'y sont plus.
#[derive(Debug, Default)]
pub struct Node {
    pub name: String,
    attributes: Vec<(String, String)>,
    text: String,
    children: Vec<Node>,
}

impl Node {
    /// Lit un fichier, et rend son premier élément.
    pub fn read(bytes: &[u8]) -> Result<Self, ReadError> {
        let text = decode(bytes);
        let mut reader = Reader::from_str(&text);
        // Le premier est le fichier lui-même.
        let mut open = vec![Self::default()];
        loop {
            match reader.read_event().map_err(|_| ReadError::Content)? {
                Event::Start(element) => {
                    if open.len() > MAX_DEPTH {
                        return Err(ReadError::Content);
                    }
                    open.push(Self::new(&element));
                }
                Event::Empty(element) => close(&mut open, Self::new(&element)),
                Event::End(_) => {
                    if let Some(done) = open.pop() {
                        close(&mut open, done);
                    }
                }
                Event::Text(text) => add(&mut open, &text.xml10_content()),
                Event::CData(text) => add(&mut open, &text.xml10_content()),
                // « &amp; » et « &#233; ».
                Event::GeneralRef(entity) => match entity.resolve_char_ref() {
                    Ok(Some(letter)) => add(&mut open, letter.encode_utf8(&mut [0; 4])),
                    _ => add(
                        &mut open,
                        resolve_predefined_entity(&entity).unwrap_or_default(),
                    ),
                },
                Event::Eof => break,
                _ => {}
            }
        }
        let file = open.pop().filter(|_| open.is_empty());
        let first = file.and_then(|file| file.children.into_iter().next());
        first.ok_or(ReadError::Content)
    }

    fn new(element: &BytesStart) -> Self {
        let attributes = element.attributes().flatten().filter_map(|own| {
            let value = own.normalized_value(XmlVersion::Implicit1_0).ok()?;
            Some((own.key.local_name().as_ref().to_owned(), value.into_owned()))
        });
        Self {
            name: element.local_name().as_ref().to_owned(),
            attributes: attributes.collect(),
            ..Self::default()
        }
    }

    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.children.iter().filter(move |child| child.name == name)
    }

    pub fn children(&self) -> impl Iterator<Item = &Self> {
        self.children.iter()
    }

    pub fn attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        let all = self.attributes.iter();
        // Ceux qui décrivent le fichier, et non son contenu.
        let own = all.filter(|(name, _)| !name.starts_with("xmlns") && name != "schemaLocation");
        own.map(|(name, value)| (&**name, value.trim()))
    }

    /// Premier élément au bout d'un chemin : « Contents/Layer ».
    pub fn get(&self, path: &str) -> Option<&Self> {
        path.split('/').try_fold(self, |node, name| {
            node.children.iter().find(|child| child.name == name)
        })
    }

    /// Son texte, sans les blancs qui l'entourent. `None` : il n'en a pas.
    pub fn text(&self, path: &str) -> Option<&str> {
        Some(self.get(path)?.content()).filter(|text| !text.is_empty())
    }

    pub fn content(&self) -> &str {
        self.text.trim()
    }

    pub fn number<T: std::str::FromStr>(&self, path: &str) -> Option<T> {
        self.text(path)?.parse().ok()
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        let found = self.attributes.iter().find(|(own, _)| own == name);
        found.map(|(_, value)| value.trim())
    }
}

fn add(open: &mut [Node], text: &str) {
    if let Some(node) = open.last_mut() {
        node.text.push_str(text);
    }
}

fn close(open: &mut [Node], done: Node) {
    if let Some(node) = open.last_mut() {
        node.children.push(done);
    }
}

/// D'anciens serveurs écrivent encore en Latin-1, et le disent dans leur première ligne.
fn decode(bytes: &[u8]) -> Cow<'_, str> {
    let start = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).to_ascii_lowercase();
    let declared = start.split("encoding=").nth(1).unwrap_or_default();
    let latin = ["iso-8859-1", "iso-8859-15", "windows-1252"]
        .iter()
        .any(|name| declared.trim_start_matches(['"', '\'']).starts_with(name));
    if latin {
        return crate::encoding::decode(Some(crate::Encoding::Windows), bytes);
    }
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    String::from_utf8_lossy(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_texts_and_attributes_are_read() {
        let text = r#"<?xml version="1.0" encoding="UTF-8"?>
            <ows:Service xmlns:ows="x"><!-- rien -->
              <ows:Title>Eau &amp; for&#234;t</ows:Title>
              <Get xlink:href="https://a.org/?a=1&amp;b=2"/>
              <Layer><Title><![CDATA[Un <b>]]></Title><Size> 12 </Size></Layer>
              <Layer/>
            </ows:Service>"#;
        let root = Node::read(text.as_bytes()).unwrap();
        assert_eq!(root.name, "Service");
        assert_eq!(root.text("Title"), Some("Eau & forêt"));
        let get = root.get("Get").unwrap();
        assert_eq!(get.attribute("href"), Some("https://a.org/?a=1&b=2"));
        assert_eq!(root.all("Layer").count(), 2);
        assert_eq!(root.text("Layer/Title"), Some("Un <b>"));
        assert_eq!(root.number("Layer/Size"), Some(12));
        assert_eq!(root.text("Layer/Autre"), None);
    }

    #[test]
    fn old_servers_and_broken_answers() {
        let old = b"<?xml version='1.0' encoding=\"ISO-8859-1\"?><a><Title>for\xeat</Title></a>";
        assert_eq!(Node::read(old).unwrap().text("Title"), Some("forêt"));
        for broken in ["", "pas du XML", "<a><b></a>", "<a>"] {
            assert!(Node::read(broken.as_bytes()).is_err(), "{broken}");
        }
        let deep = "<a>".repeat(5000);
        assert!(Node::read(deep.as_bytes()).is_err());
    }
}
