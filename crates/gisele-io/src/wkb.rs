//! Le WKB, l'écriture binaire des géométries : norme ISO, et variante de PostGIS à la lecture.

use std::fmt;

use gisele_core::layer::{Position, VectorData};
use serde::Deserialize;
use serde::de::{Deserializer, SeqAccess, Visitor};

use crate::vector::ReadError;

/// Emboîtement maximal des collections. Au-delà, le fichier est abîmé ou piégé.
const MAX_DEPTH: usize = 16;

/// Ajoute une géométrie à une couche. L'altitude et la mesure éventuelles sont ignorées.
pub fn read(bytes: &[u8], data: &mut VectorData) -> Result<(), ReadError> {
    let mut reader = Reader {
        bytes,
        little_endian: true,
    };
    reader.geometry(data, 0)
}

struct Reader<'a> {
    /// Ce qui reste à lire.
    bytes: &'a [u8],
    little_endian: bool,
}

impl Reader<'_> {
    fn geometry(&mut self, data: &mut VectorData, depth: usize) -> Result<(), ReadError> {
        if depth > MAX_DEPTH {
            return Err(ReadError::Content);
        }
        self.little_endian = match self.take::<1>()? {
            [0] => false,
            [1] => true,
            _ => return Err(ReadError::Content),
        };
        let code = self.integer()?;
        // PostGIS signale les dimensions et le système par les bits du haut, la norme par les milliers.
        let flag = |bit: u32| code & (1 << bit) != 0;
        if flag(29) {
            self.integer()?;
        }
        let code = code & 0x1fff_ffff;
        let extra = match code / 1000 {
            0 => usize::from(flag(31)) + usize::from(flag(30)),
            1 | 2 => 1,
            3 => 2,
            _ => return Err(ReadError::Content),
        };
        match code % 1000 {
            1 => {
                let position = self.position(extra)?;
                // Un point vide s'écrit avec des coordonnées « NaN ».
                if !position.iter().all(|v| v.is_nan()) {
                    data.points.push(finite(position)?);
                }
            }
            2 => {
                let line = self.positions(extra)?;
                if !line.is_empty() {
                    data.lines.push(line);
                }
            }
            // Polygone, ou triangle.
            3 | 17 => {
                let count = self.integer()?;
                let rings: Result<Vec<_>, _> = (0..count).map(|_| self.positions(extra)).collect();
                let rings = rings?;
                // Un premier contour vide rend le polygone vide, quels que soient ses trous.
                if rings.first().is_some_and(|ring| !ring.is_empty()) {
                    data.polygons.push(rings);
                }
            }
            // Objets multiples, collections et surfaces : une suite de géométries complètes.
            4..=7 | 11 | 12 | 15 | 16 => {
                for _ in 0..self.integer()? {
                    self.geometry(data, depth + 1)?;
                }
            }
            8..=10 | 13 | 14 => return Err(ReadError::Curves),
            _ => return Err(ReadError::Content),
        }
        Ok(())
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], ReadError> {
        let (head, rest) = self.bytes.split_first_chunk().ok_or(ReadError::Content)?;
        self.bytes = rest;
        Ok(*head)
    }

    fn integer(&mut self) -> Result<u32, ReadError> {
        let bytes = self.take()?;
        Ok(if self.little_endian {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    }

    fn number(&mut self) -> Result<f64, ReadError> {
        let bytes = self.take()?;
        Ok(if self.little_endian {
            f64::from_le_bytes(bytes)
        } else {
            f64::from_be_bytes(bytes)
        })
    }

    /// `extra` : nombre de valeurs après l'est et le nord.
    fn position(&mut self, extra: usize) -> Result<Position, ReadError> {
        let position = [self.number()?, self.number()?];
        for _ in 0..extra {
            self.number()?;
        }
        Ok(position)
    }

    fn positions(&mut self, extra: usize) -> Result<Vec<Position>, ReadError> {
        let count = self.integer()? as usize;
        // Un nombre faux ne doit pas réserver toute la mémoire.
        if count > self.bytes.len() / (8 * (2 + extra)) {
            return Err(ReadError::Content);
        }
        (0..count).map(|_| finite(self.position(extra)?)).collect()
    }
}

/// Géométrie telle que l'écrit le GeoJSON.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct Shape {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    coordinates: Places,
    #[serde(default)]
    geometries: Vec<Shape>,
}

/// Positions, aussi emboîtées que le veut la géométrie.
#[derive(Debug, Clone, Default, PartialEq)]
enum Places {
    #[default]
    None,
    One(Position),
    Many(Vec<Places>),
}

impl<'de> Deserialize<'de> for Places {
    fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        /// Le contenu d'une liste dit ce qu'elle est : des nombres, c'est une position.
        enum Item {
            Number(f64),
            Places(Places),
        }
        struct Items;
        impl<'de> Visitor<'de> for Items {
            type Value = Item;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("des coordonnées")
            }
            fn visit_f64<E>(self, value: f64) -> Result<Item, E> {
                Ok(Item::Number(value))
            }
            fn visit_i64<E>(self, value: i64) -> Result<Item, E> {
                Ok(Item::Number(value as f64))
            }
            fn visit_u64<E>(self, value: u64) -> Result<Item, E> {
                Ok(Item::Number(value as f64))
            }
            fn visit_unit<E>(self) -> Result<Item, E> {
                Ok(Item::Places(Places::None))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Item, A::Error> {
                let mut many = Vec::new();
                let mut numbers = [f64::NAN; 2];
                let mut count = 0;
                while let Some(item) = list.next_element::<Item>()? {
                    match item {
                        Item::Number(value) => {
                            // L'altitude et la mesure éventuelles sont ignorées.
                            if let Some(place) = numbers.get_mut(count) {
                                *place = value;
                            }
                            count += 1;
                        }
                        Item::Places(places) => many.push(places),
                    }
                }
                Ok(Item::Places(if count > 0 {
                    Places::One(numbers)
                } else {
                    Places::Many(many)
                }))
            }
        }
        impl<'de> Deserialize<'de> for Item {
            fn deserialize<D: Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
                reader.deserialize_any(Items)
            }
        }
        Ok(match reader.deserialize_any(Items)? {
            Item::Places(places) => places,
            Item::Number(_) => Self::None,
        })
    }
}

impl Places {
    fn list(&self) -> &[Self] {
        match self {
            Self::Many(list) => list,
            _ => &[],
        }
    }
}

impl Shape {
    /// Écrit une géométrie, et renvoie son type pour un GeoPackage. `extent` s'agrandit avec elle.
    /// `None` : elle est vide, ou mal faite.
    pub fn write(&self, out: &mut Vec<u8>, extent: &mut Option<[f64; 4]>) -> Option<&'static str> {
        let (code, name) = match self.kind.as_str() {
            "Point" => (1, "POINT"),
            "LineString" => (2, "LINESTRING"),
            "Polygon" => (3, "POLYGON"),
            "MultiPoint" => (4, "MULTIPOINT"),
            "MultiLineString" => (5, "MULTILINESTRING"),
            "MultiPolygon" => (6, "MULTIPOLYGON"),
            "GeometryCollection" => (7, "GEOMETRYCOLLECTION"),
            _ => return None,
        };
        if code == 7 {
            start(out, code);
            count(out, self.geometries.len());
            for shape in &self.geometries {
                shape.write(out, extent)?;
            }
            return (!self.geometries.is_empty()).then_some(name);
        }
        write(&self.coordinates, code, out, extent).then_some(name)
    }
}

fn start(out: &mut Vec<u8>, code: u32) {
    out.push(1);
    out.extend(code.to_le_bytes());
}

fn count(out: &mut Vec<u8>, count: usize) {
    out.extend((count as u32).to_le_bytes());
}

/// Faux : les positions ne conviennent pas à ce type de géométrie.
fn write(places: &Places, code: u32, out: &mut Vec<u8>, extent: &mut Option<[f64; 4]>) -> bool {
    start(out, code);
    match code {
        1 => position(places, out, extent),
        2 => positions(places, out, extent),
        3 => {
            count(out, places.list().len());
            let mut rings = places.list().iter();
            !places.list().is_empty() && rings.all(|ring| positions(ring, out, extent))
        }
        _ => {
            count(out, places.list().len());
            let mut parts = places.list().iter();
            !places.list().is_empty() && parts.all(|part| write(part, code - 3, out, extent))
        }
    }
}

fn positions(places: &Places, out: &mut Vec<u8>, extent: &mut Option<[f64; 4]>) -> bool {
    count(out, places.list().len());
    let mut all = places.list().iter();
    !places.list().is_empty() && all.all(|place| position(place, out, extent))
}

fn position(place: &Places, out: &mut Vec<u8>, extent: &mut Option<[f64; 4]>) -> bool {
    let Places::One([x, y]) = *place else {
        return false;
    };
    let [x0, y0, x1, y1] = extent.unwrap_or([x, y, x, y]);
    *extent = Some([x0.min(x), y0.min(y), x1.max(x), y1.max(y)]);
    out.extend(x.to_le_bytes());
    out.extend(y.to_le_bytes());
    x.is_finite() && y.is_finite()
}

fn finite(position: Position) -> Result<Position, ReadError> {
    let valid = position.iter().all(|v| v.is_finite());
    valid.then_some(position).ok_or(ReadError::Content)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Écrit une géométrie simple : code, puis contenu.
    pub fn geometry(code: u32, body: &[u8]) -> Vec<u8> {
        [&[1], &code.to_le_bytes()[..], body].concat()
    }

    pub fn numbers(values: &[f64]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    /// Une suite précédée de son nombre d'éléments.
    pub fn list(items: &[Vec<u8>]) -> Vec<u8> {
        [&(items.len() as u32).to_le_bytes()[..], &items.concat()].concat()
    }

    fn line(values: &[[f64; 2]]) -> Vec<u8> {
        list(&values.iter().map(|p| numbers(p)).collect::<Vec<_>>())
    }

    fn parse(bytes: &[u8]) -> Result<VectorData, ReadError> {
        let mut data = VectorData::default();
        read(bytes, &mut data).map(|()| data)
    }

    #[test]
    fn reads_every_kind_of_geometry() {
        let point = geometry(1, &numbers(&[1.0, 2.0]));
        let segment = geometry(2, &line(&[[1.0, 2.0], [3.0, 4.0]]));
        let outline = line(&[[0.0, 0.0], [9.0, 0.0], [9.0, 9.0], [0.0, 0.0]]);
        let hole = line(&[[4.0, 1.0], [5.0, 1.0], [5.0, 2.0], [4.0, 1.0]]);
        let polygon = geometry(3, &list(&[outline, hole]));
        let twice = |item: &Vec<u8>| list(&[item.clone(), item.clone()]);
        let all = list(&[
            point.clone(),
            segment.clone(),
            polygon.clone(),
            geometry(4, &twice(&point)),
            geometry(5, &twice(&segment)),
            geometry(6, &twice(&polygon)),
        ]);
        let data = parse(&geometry(7, &all)).unwrap();
        assert_eq!(data.points, [[1.0, 2.0]; 3]);
        assert_eq!(data.lines, vec![vec![[1.0, 2.0], [3.0, 4.0]]; 3]);
        assert_eq!(data.polygons.len(), 3);
        assert_eq!(data.polygons[0].len(), 2, "le trou est gardé");
    }

    #[test]
    fn ignores_altitudes_measures_and_byte_order() {
        // Altitude, mesure, puis les deux : écritures de la norme et de PostGIS.
        for (code, extra) in [
            (1001, 1),
            (2001, 1),
            (3001, 2),
            (0x8000_0001, 1),
            (0x4000_0001, 1),
            (0xc000_0001, 2),
        ] {
            let values = [&[1.0, 2.0][..], &vec![7.0; extra]].concat();
            let two = list(&vec![geometry(code, &numbers(&values)); 2]);
            let data = parse(&geometry(4, &two)).unwrap();
            assert_eq!(data.points, [[1.0, 2.0]; 2], "{code}");
        }
        // Système de PostGIS, placé avant les coordonnées.
        let body = [&2154u32.to_le_bytes()[..], &numbers(&[1.0, 2.0])].concat();
        assert_eq!(
            parse(&geometry(0x2000_0001, &body)).unwrap().points.len(),
            1
        );
        let reversed = [
            &[0, 0, 0, 0, 1][..],
            &1f64.to_be_bytes(),
            &2f64.to_be_bytes(),
        ]
        .concat();
        assert_eq!(parse(&reversed).unwrap().points, [[1.0, 2.0]]);
    }

    #[test]
    fn empty_geometries_draw_nothing() {
        let nothing = list(&[]);
        for bytes in [
            geometry(1, &numbers(&[f64::NAN, f64::NAN])),
            geometry(2, &nothing),
            geometry(3, &nothing),
            geometry(3, &list(&[nothing.clone(), line(&[[1.0, 2.0]])])),
            geometry(6, &nothing),
        ] {
            assert_eq!(parse(&bytes).unwrap(), VectorData::default());
        }
    }

    #[test]
    fn refuses_what_is_damaged() {
        let whole = geometry(2, &line(&[[1.0, 2.0], [3.0, 4.0]]));
        for length in 0..whole.len() {
            assert_eq!(parse(&whole[..length]), Err(ReadError::Content), "{length}");
        }
        let endless = [&u32::MAX.to_le_bytes()[..], &[0; 64]].concat();
        for code in [2, 3, 6, 7, 99, 4001] {
            assert_eq!(parse(&geometry(code, &endless)), Err(ReadError::Content));
        }
        let infinite = geometry(1, &numbers(&[f64::INFINITY, 2.0]));
        assert_eq!(parse(&infinite), Err(ReadError::Content));
        let nested = (0..=MAX_DEPTH).fold(geometry(7, &list(&[])), |inner, _| {
            geometry(7, &list(&[inner]))
        });
        assert_eq!(parse(&nested), Err(ReadError::Content));
        assert_eq!(parse(&geometry(8, &endless)), Err(ReadError::Curves));
    }
}
