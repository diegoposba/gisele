//! Attributs d'un Shapefile : le `.dbf`, une table de lignes de même longueur.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::attributes::{self, Page, Value};
use crate::column::{Builder, ColumnValues};
use crate::vector::ReadError;

/// Au-delà, un nombre à virgule perdrait des chiffres.
const DIGITS: usize = 15;

/// Taille des morceaux lus à la suite, pour parcourir toute la table.
const PIECE: usize = 1 << 20;

/// Table ouverte avec son Shapefile. Seule sa description reste en mémoire.
#[derive(Debug, Clone, PartialEq)]
pub struct Dbf {
    /// Le `.shp`, dont le `.dbf` est voisin.
    path: PathBuf,
    header: Header,
    encoding: Encoding,
    /// Dernière modification du `.shp`. Ensuite, les lignes ne correspondent plus forcément.
    modified: Option<SystemTime>,
    /// Lignes supprimées, que la couche ne compte pas. Vide s'il n'y en a pas.
    deleted: Vec<bool>,
    /// Ligne de chaque entité, si elle ne se déduit pas de son rang.
    kept: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
struct Header {
    /// Place de la première ligne, longueur de chacune et nombre de lignes.
    start: u64,
    length: usize,
    count: usize,
    columns: Vec<Column>,
    /// Numéro de l'alphabet, laissé à zéro par beaucoup de logiciels.
    alphabet: u8,
}

#[derive(Debug, Clone, PartialEq)]
struct Column {
    /// En octets, faute de connaître encore l'alphabet.
    name: Vec<u8>,
    kind: u8,
    start: usize,
    length: usize,
}

impl Column {
    fn is_numeric(&self) -> bool {
        matches!(self.kind, b'N' | b'F')
    }
}

impl Header {
    fn read(file: &mut impl Read) -> Option<Self> {
        let mut head = [0; 32];
        file.read_exact(&mut head).ok()?;
        let short = |i: usize| usize::from(u16::from_le_bytes([head[i], head[i + 1]]));
        let (start, length) = (short(8), short(10));
        let mut rest = vec![0; start.checked_sub(32)?];
        file.read_exact(&mut rest).ok()?;
        let mut columns: Vec<Column> = Vec::new();
        // Le premier octet de chaque ligne dit si elle est supprimée.
        let mut next = 1;
        for column in rest.chunks_exact(32).take_while(|column| column[0] != 0x0d) {
            let name = column[..11].split(|byte| *byte == 0).next()?;
            let start = next;
            next += usize::from(column[16]);
            columns.push(Column {
                name: name.to_vec(),
                kind: column[11].to_ascii_uppercase(),
                start,
                length: next - start,
            });
        }
        (next <= length).then_some(Self {
            start: start as u64,
            length,
            count: u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize,
            columns,
            alphabet: head[29],
        })
    }
}

/// Dernière modification d'un fichier.
fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|data| data.modified()).ok()
}

impl Dbf {
    /// Ouvre la table d'un Shapefile. `None` : il n'en a pas, ou elle est illisible.
    pub fn open(path: &Path) -> Option<Self> {
        let mut file = BufReader::new(File::open(path.with_extension("dbf")).ok()?);
        let header = Header::read(&mut file)?;
        let mut deleted = Vec::new();
        for _ in 0..header.count {
            let mut mark = [0];
            // Un `.dbf` coupé : le reste n'est pas marqué.
            if file.read_exact(&mut mark).is_err() {
                break;
            }
            deleted.push(mark == *b"*");
            file.seek_relative(header.length as i64 - 1).ok()?;
        }
        let mut kept = Vec::new();
        if deleted.contains(&true) {
            let rows = (0..).zip(&deleted).filter(|(_, deleted)| !**deleted);
            kept.extend(rows.map(|(row, _)| row));
        } else {
            deleted.clear();
        }
        let declared = fs::read(path.with_extension("cpg")).unwrap_or_default();
        Some(Self {
            path: path.to_owned(),
            encoding: Encoding::new(&declared, header.alphabet),
            header,
            modified: modified(path),
            deleted,
            kept,
        })
    }

    /// Lignes supprimées : leurs géométries restent dans le `.shp`, et seul le `.dbf` le dit.
    pub fn deleted(&self) -> &[bool] {
        &self.deleted
    }

    /// Ligne d'une entité. Les lignes supprimées ne comptent pas dans son rang.
    fn row(&self, feature: usize) -> Option<usize> {
        if self.deleted.is_empty() {
            return Some(feature);
        }
        self.kept.get(feature).copied()
    }

    /// Ouvre la table pour la relire, si rien n'a bougé depuis son ouverture.
    fn reopen(&self) -> Result<File, ReadError> {
        let open = |path: &Path| File::open(path).map_err(|_| ReadError::File);
        let mut file = open(&self.path.with_extension("dbf"))?;
        open(&self.path)?;
        // Des lignes ajoutées ou retirées depuis l'ouverture : on lirait celles d'une autre entité.
        // Un attribut corrigé dans un autre logiciel ne change ni le `.shp`, ni ces nombres.
        let header = Header::read(&mut file).ok_or(ReadError::Content)?;
        if header != self.header || modified(&self.path) != self.modified {
            return Err(ReadError::Changed);
        }
        Ok(file)
    }

    pub fn page(&self, features: &[usize]) -> Result<Page, ReadError> {
        let mut file = self.reopen()?;
        let header = &self.header;
        let mut line = vec![0; header.length];
        let mut rows = Vec::with_capacity(features.len());
        for feature in features {
            let row = self.row(*feature).ok_or(ReadError::Content)?;
            if row >= header.count {
                rows.push(Vec::new()); // table plus courte que le `.shp`
                continue;
            }
            let place = header.start + row as u64 * header.length as u64;
            file.seek(SeekFrom::Start(place))
                .and_then(|_| file.read_exact(&mut line))
                .map_err(|_| ReadError::Content)?;
            let value = |column: &Column| {
                let bytes = &line[column.start..column.start + column.length];
                self.value(column.kind, bytes)
            };
            rows.push(header.columns.iter().map(value).collect());
        }
        let column = |column: &Column| attributes::Column {
            name: self.encoding.decode(&column.name),
            numeric: column.is_numeric(),
        };
        Ok(Page {
            columns: header.columns.iter().map(column).collect(),
            rows,
        })
    }

    /// Une colonne entière, en lisant la table d'un trait.
    pub fn column(&self, name: &str, features: usize) -> Result<Option<ColumnValues>, ReadError> {
        let mut file = self.reopen()?;
        let mut columns = self.header.columns.iter();
        let Some(column) = columns.find(|c| self.encoding.decode(&c.name) == name) else {
            return Ok(None);
        };
        file.seek(SeekFrom::Start(self.header.start))
            .map_err(|_| ReadError::File)?;
        let mut file = BufReader::with_capacity(PIECE, file);
        let mut line = vec![0; self.header.length];
        let mut builder = Builder::default();
        // La même écriture revient souvent : elle n'est décodée qu'une fois.
        let mut met: HashMap<Vec<u8>, u32> = HashMap::new();
        for row in 0..self.header.count {
            // Un `.dbf` coupé : la fin de la colonne est vide.
            if file.read_exact(&mut line).is_err() {
                break;
            }
            if self.deleted.get(row) == Some(&true) {
                continue;
            }
            let bytes = &line[column.start..column.start + column.length];
            let code = match met.get(bytes) {
                Some(code) => *code,
                None => {
                    let code = builder.code(&self.value(column.kind, bytes));
                    met.insert(bytes.to_vec(), code);
                    code
                }
            };
            builder.push(code);
        }
        Ok(Some(builder.finish(column.is_numeric(), features)))
    }

    fn value(&self, kind: u8, bytes: &[u8]) -> Value {
        if !matches!(kind, b'C' | b'N' | b'F' | b'L' | b'D') {
            return Value::Binary { size: bytes.len() };
        }
        let text = self.encoding.decode(bytes);
        let text = text.trim_end_matches(['\0', ' ']);
        match (kind, text.trim_start()) {
            (_, "") => Value::Empty,
            (b'C', _) => Value::Text(text.to_owned()),
            (b'L', "T" | "t" | "Y" | "y") => Value::Boolean(true),
            (b'L', "F" | "f" | "N" | "n") => Value::Boolean(false),
            (b'L', _) | (b'D', "00000000") => Value::Empty,
            (b'D', date) if date.len() == 8 && date.is_ascii() => {
                Value::Text(format!("{}-{}-{}", &date[..4], &date[4..6], &date[6..]))
            }
            // Des étoiles : le nombre était trop long pour sa colonne.
            (b'N' | b'F', number) if number.contains('*') => Value::Empty,
            (b'N' | b'F', number) => {
                let digits = number.bytes().filter(u8::is_ascii_digit).count();
                let value = number.parse().ok().filter(|value: &f64| value.is_finite());
                match value.filter(|_| digits <= DIGITS || number.contains('.')) {
                    Some(value) => Value::Number(value),
                    None => Value::Text(number.to_owned()),
                }
            }
            (_, text) => Value::Text(text.to_owned()),
        }
    }
}

/// Alphabet des textes. Les autres, comme le cyrillique, s'affichent mal s'ils ne sont pas en
/// UTF-8.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Encoding {
    Utf8,
    /// Windows et ISO 8859-1, l'Europe de l'Ouest.
    Windows,
    /// Ancien MS-DOS, l'Europe de l'Ouest.
    Dos,
    /// Rien de déclaré : UTF-8 si le texte s'y prête, sinon Windows.
    Unknown,
}

/// Lettres de 128 à 255 pour MS-DOS, et de 128 à 159 pour Windows, qui suit ensuite Unicode.
const DOS: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜø£Ø×ƒáíóúñÑªº¿®¬½¼¡«»░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐└┴┬├─┼ãÃ╚╔╩╦╠═╬¤ðÐÊËÈıÍÎÏ┘┌█▄¦Ì▀ÓßÔÒõÕµþÞÚÛÙýÝ¯´\u{ad}±‗¾¶§÷¸°¨·¹³²■\u{a0}";
const WINDOWS: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";

impl Encoding {
    /// `declared` : contenu du `.cpg`, écrit de bien des façons (« UTF-8 », « ISO 88591 »,
    /// « ANSI 1252 »). `alphabet` : numéro dans le `.dbf`, à défaut.
    fn new(declared: &[u8], alphabet: u8) -> Self {
        let digits = declared.iter().filter(|byte| byte.is_ascii_digit());
        let digits: String = digits.map(|byte| char::from(*byte)).collect();
        match (digits.as_str(), alphabet) {
            ("8" | "65001", _) => Self::Utf8,
            ("1252" | "88591" | "28591" | "885915", _) => Self::Windows,
            ("850" | "437", _) => Self::Dos,
            (_, 0x01 | 0x02) => Self::Dos,
            (_, 0x03 | 0x57..=0x59) => Self::Windows,
            _ => Self::Unknown,
        }
    }

    fn decode(self, bytes: &[u8]) -> String {
        let table = match (self, str::from_utf8(bytes)) {
            (Self::Utf8 | Self::Unknown, Ok(text)) => return text.to_owned(),
            // Un texte trop long a pu être coupé au milieu d'une lettre.
            (Self::Utf8, Err(_)) => {
                let text = String::from_utf8_lossy(bytes);
                return text.trim_end_matches('\u{fffd}').to_owned();
            }
            (Self::Unknown | Self::Windows, _) => WINDOWS,
            (Self::Dos, _) => DOS,
        };
        let letter = |byte: &u8| match byte.checked_sub(128) {
            Some(rank) => table.chars().nth(rank.into()),
            None => None,
        };
        let letters = bytes.iter();
        letters
            .map(|byte| letter(byte).unwrap_or(char::from(*byte)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use shapefile::{Point, ShapeWriter};
    use tempfile::TempDir;

    use super::*;
    use crate::attributes::Attributes;

    /// Shapefile d'essai. `columns` : nom, type et longueur. `rows` : lignes, dont le premier
    /// octet dit si elles sont supprimées.
    fn layer(columns: &[(&[u8], u8, u8)], rows: &[&[u8]]) -> (TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("écoles.shp");
        let points: Vec<_> = rows.iter().map(|_| Point::new(1.0, 2.0)).collect();
        let writer = ShapeWriter::from_path(&path).unwrap();
        writer.write_shapes(&points).unwrap();
        fs::write(path.with_extension("dbf"), table(columns, rows)).unwrap();
        (folder, path)
    }

    fn table(columns: &[(&[u8], u8, u8)], rows: &[&[u8]]) -> Vec<u8> {
        let start = 32 * (columns.len() + 1) + 1;
        let length = 1 + columns.iter().map(|c| usize::from(c.2)).sum::<usize>();
        let mut bytes = vec![3, 125, 12, 26];
        bytes.extend((rows.len() as u32).to_le_bytes());
        bytes.extend([start, length].map(|v| (v as u16).to_le_bytes()).concat());
        bytes.resize(32, 0);
        for (name, kind, length) in columns {
            let mut column = [0; 32];
            column[..name.len()].copy_from_slice(name);
            (column[11], column[16]) = (*kind, *length);
            bytes.extend(column);
        }
        bytes.push(0x0d);
        for row in rows {
            assert_eq!(row.len(), length);
            bytes.extend(*row);
        }
        bytes.push(0x1a);
        bytes
    }

    fn values(dbf: &Dbf, feature: usize) -> Vec<Value> {
        dbf.page(&[feature]).unwrap().rows.remove(0)
    }

    #[test]
    fn values_follow_the_type_of_their_column() {
        let columns: [(&[u8], u8, u8); 6] = [
            (b"NOM", b'C', 5),
            (b"HABITANTS", b'N', 6),
            (b"OUVERT", b'L', 1),
            (b"DATE", b'D', 8),
            (b"SIRET", b'N', 17),
            (b"DIVERS", b'0', 2),
        ];
        let rows: [&[u8; 40]; 4] = [
            b" Apt   11500T20241231   21840003400012  ",
            b"            ?00000000                   ",
            b"  a b  -12.5n        12345678901234567ab",
            b"          .                             ",
        ];
        let rows = rows.map(|row| row.as_slice());
        let (_folder, path) = layer(&columns, &rows);
        let dbf = Dbf::open(&path).unwrap();
        let page = dbf.page(&[2, 0]).unwrap();
        let columns: Vec<_> = (page.columns.iter())
            .map(|column| (column.name.as_str(), column.numeric))
            .collect();
        let (texts, numbers) = (false, true);
        assert_eq!(
            columns,
            [
                ("NOM", texts),
                ("HABITANTS", numbers),
                ("OUVERT", texts),
                ("DATE", texts),
                ("SIRET", numbers),
                ("DIVERS", texts)
            ]
        );
        assert_eq!(page.rows, [values(&dbf, 2), values(&dbf, 0)]);
        // Une colonne entière dit la même chose. La cinquième entité n'a pas de ligne.
        for (rank, (name, numeric)) in columns.iter().enumerate() {
            let column = dbf.column(name, 5).unwrap().unwrap();
            assert_eq!(column.numeric, *numeric);
            assert!((0..4).all(|f| *column.value(f) == values(&dbf, f)[rank]));
            assert_eq!(column.value(4), &Value::Empty);
        }
        assert_eq!(dbf.column("nom", 4), Ok(None));
        let text = |text: &str| Value::Text(text.into());
        let other = Value::Binary { size: 2 };
        assert_eq!(
            values(&dbf, 0),
            [
                text("Apt"),
                Value::Number(11500.0),
                Value::Boolean(true),
                text("2024-12-31"),
                Value::Number(21_840_003_400_012.0),
                other.clone(),
            ]
        );
        // Ce qui n'est pas un nombre se montre comme il est écrit : à chacun de le corriger.
        assert_eq!(values(&dbf, 3)[1], text("."));
        let empty = [const { Value::Empty }; 5];
        assert_eq!(
            values(&dbf, 1),
            [empty.as_slice(), std::slice::from_ref(&other)].concat()
        );
        assert_eq!(
            values(&dbf, 2),
            [
                text(" a b"),
                Value::Number(-12.5),
                Value::Boolean(false),
                Value::Empty,
                text("12345678901234567"),
                other,
            ]
        );
    }

    #[test]
    fn accents_are_read_in_every_usual_alphabet() {
        let read = |bytes: &[u8], declared: Option<&str>, alphabet: u8| {
            let row = [b" ", bytes].concat();
            let (_folder, path) = layer(&[(bytes, b'C', bytes.len() as u8)], &[&row]);
            if let Some(declared) = declared {
                fs::write(path.with_extension("cpg"), declared).unwrap();
            }
            let table = path.with_extension("dbf");
            let mut content = fs::read(&table).unwrap();
            content[29] = alphabet;
            fs::write(&table, content).unwrap();
            let attributes = Attributes::Dbf(Dbf::open(&path).unwrap());
            let field = attributes.read(0).unwrap().remove(0);
            assert_eq!(field.value, Value::Text(field.name.clone()));
            field.name
        };
        let (utf8, windows, dos) = ("Bœuf é".as_bytes(), b"B\x9cuf \xe9", b"Orl\x82ans");
        for declared in ["UTF-8", "utf8\r\n", "65001"] {
            assert_eq!(read(utf8, Some(declared), 0x57), "Bœuf é");
        }
        for declared in ["ISO 88591", "ANSI 1252", "1252"] {
            assert_eq!(read(windows, Some(declared), 0), "Bœuf é");
        }
        assert_eq!(read(dos, Some("850"), 0), "Orléans");
        assert_eq!(read(windows, None, 0x57), "Bœuf é");
        assert_eq!(read(dos, None, 0x02), "Orléans");
        // Rien n'est dit : le texte lui-même aide à choisir.
        assert_eq!(read(utf8, None, 0), "Bœuf é");
        assert_eq!(read(windows, None, 0), "Bœuf é");
        // Lettre coupée en deux par la longueur de la colonne.
        assert_eq!(read(b"caf\xc3", Some("UTF-8"), 0), "caf");
    }

    #[test]
    fn deleted_rows_shift_the_others() {
        let columns: [(&[u8], u8, u8); 1] = [(b"N", b'N', 1)];
        let (_folder, path) = layer(&columns, &[b" 0", b"*1", b" 2", b" 3"]);
        let dbf = Dbf::open(&path).unwrap();
        assert_eq!(dbf.deleted(), [false, true, false, false]);
        assert_eq!(values(&dbf, 1), [Value::Number(2.0)]);
        assert_eq!(values(&dbf, 2), [Value::Number(3.0)]);
        let column = dbf.column("N", 3).unwrap().unwrap();
        assert!(
            [0.0, 2.0, 3.0]
                .map(Value::Number)
                .iter()
                .eq((0..3).map(|f| column.value(f)))
        );
        // Le lecteur du Shapefile compte les entités de la même façon.
        let layer = crate::shapefile::read(&path).unwrap();
        assert_eq!(layer.data.features, 3);
        assert_eq!(
            layer.attributes.read(1).unwrap()[0].value,
            Value::Number(2.0)
        );
    }

    #[test]
    fn a_file_changed_since_its_opening_is_not_misread() {
        let columns: [(&[u8], u8, u8); 1] = [(b"N", b'N', 1)];
        let (_folder, path) = layer(&columns, &[b" 0", b" 1"]);
        let table_path = path.with_extension("dbf");
        let dbf = Dbf::open(&path).unwrap();
        // Une valeur corrigée ailleurs se voit.
        fs::write(&table_path, table(&columns, &[b" 0", b" 7"])).unwrap();
        assert_eq!(values(&dbf, 1), [Value::Number(7.0)]);
        fs::write(&table_path, table(&columns, &[b" 7"])).unwrap();
        assert_eq!(dbf.page(&[0]), Err(ReadError::Changed), "ligne en moins");
        assert_eq!(dbf.column("N", 2), Err(ReadError::Changed));
        fs::write(&table_path, table(&columns, &[b" 0", b" 7"])).unwrap();
        assert!(dbf.page(&[0]).is_ok());
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        let mut shapes = File::options().append(true).open(&path).unwrap();
        shapes.write_all(b" ").unwrap();
        shapes.set_modified(later).unwrap();
        assert_eq!(
            dbf.page(&[0]),
            Err(ReadError::Changed),
            "géométries modifiées"
        );
        fs::remove_file(&table_path).unwrap();
        assert_eq!(dbf.page(&[0]), Err(ReadError::File));
        assert_eq!(Dbf::open(&path), None);
        // Une table abîmée n'empêche pas d'ouvrir la couche.
        fs::write(&table_path, [3; 40]).unwrap();
        assert_eq!(Dbf::open(&path), None);
    }
}
