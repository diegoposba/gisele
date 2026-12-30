//! Tableau CSV. Rien n'y dit le séparateur, l'alphabet, ni quelles colonnes sont des nombres :
//! Gisèle le déduit de son contenu, et l'utilisateur peut la corriger. Les valeurs restent dans le
//! fichier : seule la place de chaque ligne est gardée en mémoire.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ::csv::{ByteRecord, Position, Reader, ReaderBuilder};
use serde::{Deserialize, Serialize};

use crate::attributes::{self, EXACT, Page, Value};
use crate::column::{Builder, ColumnValues};
use crate::encoding::{Encoding, decode};
use crate::points::Points;
use crate::vector::ReadError;

/// Taille des morceaux lus à la suite, pour parcourir tout le fichier.
const PIECE: usize = 1 << 20;
/// Lire quelques lignes n'a pas besoin de plus.
const LINES: usize = 1 << 13;
/// Début du fichier, et nombre de lignes, qui suffisent à reconnaître le séparateur.
const SAMPLE: u64 = 1 << 16;
const SAMPLE_ROWS: usize = 200;

/// Ce qui sépare deux cases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Separator {
    Semicolon,
    Comma,
    Tab,
    Pipe,
}

impl Separator {
    const ALL: [Self; 4] = [Self::Semicolon, Self::Comma, Self::Tab, Self::Pipe];

    fn byte(self) -> u8 {
        match self {
            Self::Semicolon => b';',
            Self::Comma => b',',
            Self::Tab => b'\t',
            Self::Pipe => b'|',
        }
    }

    /// Le plus probable, d'après le début du fichier : celui qui coupe le plus de lignes en autant
    /// de cases que la première. `whole` : ce début est tout le fichier.
    fn guess(sample: &[u8], whole: bool) -> Self {
        let shape = |separator: &Self| {
            let mut reader = reader(sample, *separator, LINES);
            let records = reader
                .byte_records()
                .take(SAMPLE_ROWS)
                .map_while(Result::ok);
            let mut lengths: Vec<usize> = records.map(|record| record.len()).collect();
            if !whole && lengths.len() > 1 && lengths.len() < SAMPLE_ROWS {
                lengths.pop(); // ligne coupée
            }
            let first = *lengths.first()?;
            let same = lengths.iter().filter(|length| **length == first).count();
            (first > 1).then_some((same * SAMPLE_ROWS / lengths.len(), first))
        };
        let candidates = Self::ALL.iter().rev();
        let found = candidates.filter_map(|separator| Some((shape(separator)?, *separator)));
        // Un fichier d'une seule colonne n'a pas de séparateur : tous se valent.
        found
            .max_by_key(|(shape, _)| *shape)
            .map_or(Self::Semicolon, |(_, separator)| separator)
    }
}

/// Façon de lire une colonne.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    /// Nombres à point décimal : « 1.5 ».
    Point,
    /// Nombres à virgule décimale : « 1,5 ».
    Comma,
}

/// Ce que l'utilisateur a corrigé. Le reste est déduit du fichier à chaque lecture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CsvSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub separator: Option<Separator>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoding: Option<Encoding>,
    /// Par nom de colonne.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub kinds: BTreeMap<String, Kind>,
    /// Ses lignes sont des points de la carte.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub points: Option<Points>,
}

impl CsvSettings {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CsvColumn {
    pub name: String,
    pub kind: Kind,
    /// Place dans chaque ligne du fichier.
    #[serde(skip)]
    rank: usize,
}

/// Tableau ouvert, et la façon dont il est lu.
#[derive(Debug, Clone, PartialEq)]
pub struct Csv {
    path: PathBuf,
    pub separator: Separator,
    pub encoding: Encoding,
    pub columns: Vec<CsvColumn>,
    /// Place de chaque ligne dans le fichier, sans celle des noms.
    rows: Vec<u64>,
    /// Dernière modification du fichier. Ensuite, ces places ne valent plus rien.
    modified: Option<SystemTime>,
}

fn reader<R: Read>(source: R, separator: Separator, piece: usize) -> Reader<R> {
    ReaderBuilder::new()
        .delimiter(separator.byte())
        // Une ligne trop courte ou trop longue n'empêche pas de lire les autres.
        .flexible(true)
        .has_headers(false)
        .buffer_capacity(piece)
        .from_reader(source)
}

/// Écriture d'un nombre, avec ce caractère décimal. Un entier trop long perdrait des chiffres.
pub fn number(bytes: &[u8], comma: bool) -> Option<f64> {
    let text = str::from_utf8(bytes).ok()?.trim();
    let parsed: f64 = if !comma {
        text.parse().ok()?
    } else if text.contains('.') {
        return None;
    } else {
        text.replacen(',', ".", 1).parse().ok()?
    };
    let whole = text
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'-');
    let exact = !whole || parsed.abs() <= EXACT as f64;
    (parsed.is_finite() && exact).then_some(parsed)
}

/// Un code, comme `01004` ou `+33…` : il perdrait des caractères en devenant un nombre.
fn is_code(bytes: &[u8]) -> bool {
    match bytes.trim_ascii_start() {
        [b'+', ..] => true,
        [b'-', rest @ ..] | rest => matches!(rest, [b'0', b'0'..=b'9', ..]),
    }
}

/// Ce que les valeurs d'une colonne permettent encore d'en penser.
#[derive(Clone, Copy)]
struct Guess {
    empty: bool,
    point: bool,
    comma: bool,
}

impl Guess {
    const START: Self = Self {
        empty: true,
        point: true,
        comma: true,
    };

    fn meet(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.empty = false;
        if !self.point && !self.comma {
            return;
        }
        let (point, comma) = (bytes.contains(&b'.'), bytes.contains(&b','));
        let fits = !is_code(bytes) && number(bytes, comma).is_some();
        self.point &= fits && !comma;
        self.comma &= fits && !point;
    }

    fn kind(self) -> Kind {
        match self {
            Self { empty: true, .. } => Kind::Text,
            Self { point: true, .. } => Kind::Point,
            Self { comma: true, .. } => Kind::Comma,
            _ => Kind::Text,
        }
    }
}

/// Dernière modification d'un fichier ouvert.
fn modified(file: &File) -> Option<SystemTime> {
    file.metadata().and_then(|data| data.modified()).ok()
}

impl Csv {
    /// Parcourt tout le fichier : une colonne ne contient que des nombres si aucune ligne ne dit le
    /// contraire.
    pub fn open(path: &Path, settings: &CsvSettings) -> Result<Self, ReadError> {
        let mut file = File::open(path).map_err(|_| ReadError::File)?;
        let mut sample = Vec::new();
        (&file)
            .take(SAMPLE)
            .read_to_end(&mut sample)
            .map_err(|_| ReadError::File)?;
        if sample.starts_with(&[0xff, 0xfe]) || sample.starts_with(&[0xfe, 0xff]) {
            return Err(ReadError::Encoding);
        }
        let whole = (sample.len() as u64) < SAMPLE;
        let guessed = || Separator::guess(&sample, whole);
        let separator = settings.separator.unwrap_or_else(guessed);
        file.rewind().map_err(|_| ReadError::File)?;
        let modified = modified(&file);

        let mut reader = reader(file, separator, PIECE);
        let mut record = ByteRecord::new();
        let mut next = |record: &mut ByteRecord| {
            let read = reader.read_byte_record(record);
            read.map_err(|_| ReadError::File)
        };
        if !next(&mut record)? {
            return Err(ReadError::NoRows);
        }
        let head = record.clone();
        let mut utf8 = str::from_utf8(head.as_slice()).is_ok();
        let mut guesses = vec![Guess::START; head.len()];
        let mut rows = Vec::new();
        while next(&mut record)? {
            rows.push(record.position().map_or(0, Position::byte));
            utf8 = utf8 && str::from_utf8(record.as_slice()).is_ok();
            if record.len() > guesses.len() {
                guesses.resize(record.len(), Guess::START);
            }
            for (guess, value) in guesses.iter_mut().zip(&record) {
                guess.meet(value);
            }
        }
        if rows.is_empty() {
            return Err(ReadError::NoRows);
        }
        let guessed = if utf8 {
            Encoding::Utf8
        } else {
            Encoding::Windows
        };
        let encoding = settings.encoding.unwrap_or(guessed);
        Ok(Self {
            path: path.to_owned(),
            separator,
            encoding,
            columns: columns(&head, &guesses, encoding, &settings.kinds),
            rows,
            modified,
        })
    }

    /// Nombre de lignes, sans celle des noms.
    pub fn count(&self) -> usize {
        self.rows.len()
    }

    /// Le fichier est tel qu'à sa lecture.
    pub fn is_current(&self) -> bool {
        File::open(&self.path).is_ok_and(|file| modified(&file) == self.modified)
    }

    /// Rouvre le fichier, si rien n'a bougé depuis sa lecture.
    fn reopen(&self, piece: usize) -> Result<Reader<File>, ReadError> {
        let file = File::open(&self.path).map_err(|_| ReadError::File)?;
        if modified(&file) != self.modified {
            return Err(ReadError::Changed);
        }
        Ok(reader(file, self.separator, piece))
    }

    pub fn page(&self, features: &[usize]) -> Result<Page, ReadError> {
        let mut reader = self.reopen(LINES)?;
        let mut record = ByteRecord::new();
        let mut rows = Vec::with_capacity(features.len());
        let mut next = None;
        for feature in features {
            let start = *self.rows.get(*feature).ok_or(ReadError::Content)?;
            // Des lignes qui se suivent se lisent d'un trait.
            if next != Some(*feature) {
                let mut place = Position::new();
                place.set_byte(start);
                reader.seek(place).map_err(|_| ReadError::File)?;
            }
            next = Some(feature + 1);
            reader
                .read_byte_record(&mut record)
                .map_err(|_| ReadError::File)?;
            let value = |column: &CsvColumn| {
                let bytes = record.get(column.rank).unwrap_or_default();
                self.value(column, bytes)
            };
            rows.push(self.columns.iter().map(value).collect());
        }
        let columns = self.columns.iter().map(|column| attributes::Column {
            name: column.name.clone(),
            numeric: column.kind != Kind::Text,
        });
        Ok(Page {
            columns: columns.collect(),
            rows,
        })
    }

    /// Une colonne entière, en lisant le fichier d'un trait.
    pub fn column(&self, name: &str, features: usize) -> Result<Option<ColumnValues>, ReadError> {
        let Some(column) = self.columns.iter().find(|column| column.name == name) else {
            return Ok(None);
        };
        let mut builder = Builder::default();
        // La même écriture d'un nombre revient souvent : elle n'est lue qu'une fois.
        let mut met: HashMap<Vec<u8>, u32> = HashMap::new();
        self.scan([column], |[bytes]| {
            let code = if column.kind == Kind::Text {
                builder.text(&decode(Some(self.encoding), bytes))
            } else if let Some(code) = met.get(bytes) {
                *code
            } else {
                let code = builder.code(&self.value(column, bytes));
                met.insert(bytes.to_vec(), code);
                code
            };
            builder.push(code);
        })?;
        Ok(Some(builder.finish(column.kind != Kind::Text, features)))
    }

    /// Parcourt ces cases de toutes les lignes, en lisant le fichier d'un trait.
    pub fn scan<const N: usize>(
        &self,
        columns: [&CsvColumn; N],
        mut each: impl FnMut([&[u8]; N]),
    ) -> Result<(), ReadError> {
        let mut reader = self.reopen(PIECE)?;
        let mut record = ByteRecord::new();
        let mut next =
            |record: &mut ByteRecord| matches!(reader.read_byte_record(record), Ok(true));
        next(&mut record); // les noms
        for _ in &self.rows {
            if !next(&mut record) {
                return Err(ReadError::Changed);
            }
            each(columns.map(|column| record.get(column.rank).unwrap_or_default()));
        }
        Ok(())
    }

    pub fn text(&self, bytes: &[u8]) -> String {
        decode(Some(self.encoding), bytes).into_owned()
    }

    /// Une valeur qui n'est pas le nombre attendu reste telle qu'elle est écrite.
    fn value(&self, column: &CsvColumn, bytes: &[u8]) -> Value {
        if bytes.is_empty() {
            return Value::Empty;
        }
        let read = match column.kind {
            Kind::Text => None,
            kind => number(bytes, kind == Kind::Comma),
        };
        read.map_or_else(|| Value::Text(self.text(bytes)), Value::Number)
    }
}

/// Colonnes du tableau. Chacune a un nom, différent des autres : c'est lui que retiennent les
/// filtres et les requêtes. Sans nom ni valeur, elle ne compte pas : les tableurs en ajoutent.
fn columns(
    head: &ByteRecord,
    guesses: &[Guess],
    encoding: Encoding,
    kinds: &BTreeMap<String, Kind>,
) -> Vec<CsvColumn> {
    let mut taken = HashSet::new();
    let mut columns = Vec::new();
    for (rank, guess) in guesses.iter().enumerate() {
        let written = decode(Some(encoding), head.get(rank).unwrap_or_default());
        let mut name = written.trim().to_owned();
        if name.is_empty() {
            if guess.empty {
                continue;
            }
            // Le même dans toutes les langues de l'interface, puisque les requêtes l'écrivent.
            name = format!("field_{}", rank + 1);
        }
        let base = name.clone();
        let mut twin = 1;
        while !taken.insert(name.clone()) {
            twin += 1;
            name = format!("{base}_{twin}");
        }
        columns.push(CsvColumn {
            kind: kinds.get(&name).copied().unwrap_or(guess.kind()),
            name,
            rank,
        });
    }
    columns
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use tempfile::TempDir;

    use super::*;

    fn write(content: &[u8]) -> (TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("données.csv");
        fs::write(&path, content).unwrap();
        (folder, path)
    }

    fn open_with(content: &[u8], settings: &CsvSettings) -> (TempDir, Csv) {
        let (folder, path) = write(content);
        let csv = Csv::open(&path, settings).unwrap();
        (folder, csv)
    }

    fn open(content: &str) -> (TempDir, Csv) {
        open_with(content.as_bytes(), &CsvSettings::default())
    }

    fn kinds(content: &str) -> Vec<(String, Kind)> {
        let columns = open(content).1.columns.into_iter();
        columns.map(|column| (column.name, column.kind)).collect()
    }

    fn text(text: &str) -> Value {
        Value::Text(text.into())
    }

    #[test]
    fn the_separator_is_found() {
        let separator = |content: &str| open(content).1.separator;
        assert_eq!(separator("a;b\n1,5;2,5\n"), Separator::Semicolon);
        assert_eq!(separator("a,b\n\"1;5\",2\n"), Separator::Comma);
        assert_eq!(separator("a\tb\n1,2\t3\n"), Separator::Tab);
        assert_eq!(separator("a|b\r\n1|2\r\n"), Separator::Pipe);
        // Une virgule dans les noms ne trompe pas.
        let commas = "commune, code;nom, officiel;x\n1;Apt;2\n2;Gordes;3\n";
        assert_eq!(separator(commas), Separator::Semicolon);
        assert_eq!(open("nom\nApt, Vaucluse\nGordes\n").1.columns.len(), 1);
    }

    #[test]
    fn codes_stay_texts_and_numbers_are_recognised() {
        use Kind::{Comma, Point, Text};
        let one = |values: &str| kinds(&format!("c;d\n{values}"))[0].1;
        assert_eq!(one("76005;\n27229;\n"), Point);
        assert_eq!(one("76005;\n01004;\n"), Text, "un code garde son zéro");
        assert_eq!(one("76005;\n2A004;\n"), Text);
        assert_eq!(one("+33612345678;\n"), Text);
        assert_eq!(one("0;\n-0.5;\n1e+05;\n;\n"), Point);
        assert_eq!(one("0,5;\n12;\n-3,25;\n"), Comma);
        assert_eq!(one("0,5;\n0.5;\n"), Text, "point et virgule à la fois");
        assert_eq!(one("1,234,567;\n"), Text);
        assert_eq!(
            one("12345678901234567;\n"),
            Text,
            "des chiffres seraient perdus"
        );
        assert_eq!(one("0.30000000000000004;\n"), Point);
        assert_eq!(one("12;\nNA;\n"), Text);
        assert_eq!(one("nan;\ninf;\n"), Text);
        assert_eq!(one(";1\n"), Text, "colonne vide");
        // Chaque colonne a son caractère décimal.
        let mixed = kinds("a,b\n81.4,\"529,7\"\n");
        assert_eq!(mixed, [("a".into(), Point), ("b".into(), Comma)]);
    }

    #[test]
    fn rows_are_read_as_they_are_written() {
        let content = "code;nom;taux\r\n01004;\"Ambérieu; \"\"en Bugey\"\"\";12,5\r\n\r\n\
                       2A004;\"deux\nlignes\";\r\n75056; Paris;7;de trop\r\n13055\r\n";
        let (_folder, csv) = open(content);
        assert_eq!(csv.count(), 4);
        let page = csv.page(&[3, 0, 1, 2]).unwrap();
        let names: Vec<_> = page
            .columns
            .iter()
            .map(|c| (c.name.as_str(), c.numeric))
            .collect();
        let expected = [
            ("code", false),
            ("nom", false),
            ("taux", true),
            ("field_4", false),
        ];
        assert_eq!(names, expected);
        let empty = Value::Empty;
        let first = text("Ambérieu; \"en Bugey\"");
        assert_eq!(
            page.rows,
            [
                [text("13055"), empty.clone(), empty.clone(), empty.clone()],
                [text("01004"), first, Value::Number(12.5), empty.clone()],
                [text("2A004"), text("deux\nlignes"), empty.clone(), empty],
                [
                    text("75056"),
                    text(" Paris"),
                    Value::Number(7.0),
                    text("de trop")
                ],
            ]
        );
        let column = csv.column("taux", 4).unwrap().unwrap();
        assert!(column.numeric);
        assert_eq!(
            column.distinct(),
            [Value::Number(12.5), Value::Empty, Value::Number(7.0)]
        );
        assert_eq!(column.value(3), &Value::Empty);
        assert_eq!(csv.column("absente", 4), Ok(None));
        assert_eq!(csv.page(&[4]), Err(ReadError::Content));
    }

    #[test]
    fn every_column_has_its_own_name() {
        let names = |content: &str| -> Vec<String> {
            let columns = kinds(content).into_iter();
            columns.map(|(name, _)| name).collect()
        };
        assert_eq!(
            names("\u{feff}a;a; b ;a_2\n1;2;3;4\n"),
            ["a", "a_2", "b", "a_2_2"]
        );
        // Les colonnes vides qu'ajoute un tableur ne comptent pas.
        assert_eq!(names(";x;;y;\n1;2;;4;\n"), ["field_1", "x", "y"]);
    }

    #[test]
    fn the_alphabet_is_found_or_chosen() {
        let read = |csv: &Csv| csv.page(&[0]).unwrap().rows[0][0].clone();
        let (_folder, csv) = open_with(b"\xe9tat;b\nB\x9cuf;1\n", &CsvSettings::default());
        assert_eq!(csv.encoding, Encoding::Windows);
        assert_eq!(csv.columns[0].name, "état");
        assert_eq!(read(&csv), text("Bœuf"));
        let dos = CsvSettings {
            encoding: Some(Encoding::Dos),
            ..CsvSettings::default()
        };
        let (_folder, csv) = open_with(b"nom;b\nOrl\x82ans;1\n", &dos);
        assert_eq!(read(&csv), text("Orléans"));
        assert_eq!(open("nom;b\nOrléans;1\n").1.encoding, Encoding::Utf8);
    }

    #[test]
    fn choices_replace_what_was_found() {
        let content = b"code,valeur\n01004,NA\n01005,\"1,5\"\n";
        let choose = |kinds: &[(&str, Kind)], separator| CsvSettings {
            separator,
            kinds: kinds
                .iter()
                .map(|(name, kind)| ((*name).into(), *kind))
                .collect(),
            ..CsvSettings::default()
        };
        let numbers = choose(&[("code", Kind::Point), ("valeur", Kind::Comma)], None);
        let (_folder, csv) = open_with(content, &numbers);
        let rows = csv.page(&[0, 1]).unwrap().rows;
        assert_eq!(
            rows[0],
            [Value::Number(1004.0), text("NA")],
            "NA reste écrit"
        );
        assert_eq!(rows[1], [Value::Number(1005.0), Value::Number(1.5)]);
        let tab = choose(&[("code", Kind::Point)], Some(Separator::Tab));
        let (_folder, csv) = open_with(content, &tab);
        assert_eq!(csv.columns.len(), 1);
        assert_eq!(
            (csv.columns[0].name.as_str(), csv.columns[0].kind),
            ("code,valeur", Kind::Text)
        );

        // Dans un projet, seuls les choix s'écrivent.
        let written = serde_json::to_string(&tab).unwrap();
        assert_eq!(written, r#"{"separator":"tab","kinds":{"code":"point"}}"#);
        assert_eq!(serde_json::from_str::<CsvSettings>(&written).unwrap(), tab);
        assert!(
            serde_json::from_str::<CsvSettings>("{}")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn unreadable_tables_say_why() {
        let error = |content: &[u8]| {
            let (_folder, path) = write(content);
            Csv::open(&path, &CsvSettings::default()).unwrap_err()
        };
        assert_eq!(error(b""), ReadError::NoRows);
        assert_eq!(error(b"a;b\n"), ReadError::NoRows);
        assert_eq!(error(b"\xff\xfea\0;\0b\0\n\0"), ReadError::Encoding);
        let absent = Csv::open(Path::new("absent.csv"), &CsvSettings::default());
        assert_eq!(absent, Err(ReadError::File));
    }

    #[test]
    fn a_table_changed_since_is_not_read() {
        let (folder, csv) = open("a;b\n1;2\n");
        let path = folder.path().join("données.csv");
        fs::write(&path, "nom;a;b\nApt;1;2\n").unwrap();
        let file = File::options().write(true).open(&path).unwrap();
        let later = csv.modified.unwrap() + Duration::from_secs(5);
        file.set_modified(later).unwrap();
        drop(file);
        assert!(!csv.is_current());
        assert_eq!(csv.page(&[0]), Err(ReadError::Changed));
        assert_eq!(csv.column("a", 1), Err(ReadError::Changed));
    }

    #[test]
    fn a_long_table_is_read_to_the_end() {
        let mut content = String::from("code;texte\n");
        for row in 0..20_000 {
            content += &format!("{row};\"ligne {row}\"\n");
        }
        content += "fin;x\n";
        let (_folder, csv) = open(&content);
        assert_eq!(csv.count(), 20_001);
        assert_eq!(
            csv.columns[0].kind,
            Kind::Text,
            "la dernière ligne compte aussi"
        );
        let rows = csv.page(&[19_999, 5, 20_000]).unwrap().rows;
        let first: Vec<_> = rows.iter().map(|row| row[0].clone()).collect();
        assert_eq!(first, ["19999", "5", "fin"].map(text));
    }
}
