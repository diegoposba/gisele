//! Description d'un système de coordonnées en texte (WKT 1), comme dans les fichiers `.prj`.
//! Deux logiciels décrivent le même système avec d'autres noms : on compare donc les nombres.

use std::collections::BTreeSet;
use std::sync::LazyLock;

/// Un texte normal n'a que quelques niveaux.
const MAX_DEPTH: usize = 12;
/// En degrés : un centimètre au sol.
const SAME_ANGLE: f64 = 1e-7;
/// En mètres.
const SAME_LENGTH: f64 = 1e-3;
/// Aplatissement inverse. Il y a 1,5 millionième entre les ellipsoïdes GRS 80 et WGS 84,
/// soit un dixième de millimètre au sol.
const SAME_FLATTENING: f64 = 1e-5;
/// Rayon et aplatissement inverse de l'ellipsoïde GRS 80, celui des systèmes récents.
const GRS_80: [f64; 2] = [6_378_137.0, 298.257_222_101];

/// Élément du texte : `NOM["texte", nombre, AUTRE[…]]`.
#[derive(Debug, Default)]
struct Node<'a> {
    keyword: &'a str,
    values: Vec<&'a str>,
    children: Vec<Self>,
}

impl<'a> Node<'a> {
    /// Lit un élément, et rend la suite du texte.
    fn read(text: &'a str, depth: usize) -> Option<(Self, &'a str)> {
        let open = text.find(['[', '('])?;
        let mut node = Self {
            keyword: text[..open].trim(),
            ..Self::default()
        };
        if depth == 0
            || !node
                .keyword
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_')
        {
            return None;
        }
        let mut rest = text[open + 1..].trim_start();
        loop {
            if let Some(quoted) = rest.strip_prefix('"') {
                let end = quoted.find('"')?;
                node.values.push(&quoted[..end]);
                rest = &quoted[end + 1..];
            } else {
                let end = rest.find([',', ']', ')', '[', '('])?;
                if rest[end..].starts_with(['[', '(']) {
                    let (child, after) = Self::read(rest, depth - 1)?;
                    node.children.push(child);
                    rest = after;
                } else {
                    node.values.push(rest[..end].trim());
                    rest = &rest[end..];
                }
            }
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix([']', ')']) {
                return Some((node, after));
            }
            rest = rest.strip_prefix(',')?.trim_start();
        }
    }

    fn is(&self, keyword: &str) -> bool {
        self.keyword.eq_ignore_ascii_case(keyword)
    }

    fn child(&self, keyword: &str) -> Option<&Self> {
        self.children.iter().find(|child| child.is(keyword))
    }

    fn name(&self) -> &'a str {
        self.values.first().copied().unwrap_or("")
    }

    fn number(&self, rank: usize) -> Option<f64> {
        let number = self.values.get(rank)?.parse().ok()?;
        f64::is_finite(number).then_some(number)
    }

    /// Partie à plat : un système peut être accompagné d'un système d'altitudes.
    fn flat(&self) -> Option<&Self> {
        let is_flat = |node: &&Self| node.is("PROJCS") || node.is("GEOGCS");
        if self.is("COMPD_CS") {
            self.children.iter().find(is_flat)
        } else {
            Some(self).filter(is_flat)
        }
    }
}

/// Code EPSG écrit dans la description.
pub fn code(text: &str) -> Option<u16> {
    let (root, _) = Node::read(text, MAX_DEPTH)?;
    let authority = root.flat()?.child("AUTHORITY")?;
    let is_epsg = authority.name().eq_ignore_ascii_case("EPSG");
    is_epsg.then(|| authority.values.get(1)?.parse().ok())?
}

/// Ce qui place les positions d'un système, sous une forme qui se compare.
#[derive(Debug, PartialEq)]
pub struct Description<'a> {
    name: &'a str,
    /// Noms du système géographique.
    datum: [&'a str; 2],
    /// Rayon et aplatissement inverse.
    ellipsoid: [f64; 2],
    /// Passage vers le WGS 84, s'il est écrit.
    shift: Option<[f64; 7]>,
    /// Méridien d'origine d'un système géographique, en degrés, et taille de son unité.
    origin: [f64; 2],
    projection: Option<Projection>,
}

#[derive(Debug, PartialEq)]
struct Projection {
    method: String,
    /// Triés par nom. Angles en degrés, longueurs dans l'unité du système.
    parameters: Vec<(&'static str, f64)>,
    /// En mètres.
    unit: f64,
}

/// Les systèmes de la table, avec leur code. La lire en entier prend un dixième de seconde.
pub static KNOWN: LazyLock<Vec<(u16, Description<'static>)>> = LazyLock::new(|| {
    let read = |code| {
        Some((
            code,
            Description::read(crs_definitions::from_code(code)?.wkt)?,
        ))
    };
    (1..=u16::MAX).filter_map(read).collect()
});

/// Deux descriptions qui placent les positions au même endroit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Match {
    /// Exactement le même ellipsoïde.
    pub same_ellipsoid: bool,
    /// Nombre de noms identiques, puis de mots communs aux deux descriptions.
    pub likeness: (usize, usize),
    /// Passage vers le WGS 84 du système de la table.
    pub shift: [f64; 7],
    /// Le système géographique est confirmé, ou il se confond avec le WGS 84.
    pub certain: bool,
}

impl<'a> Description<'a> {
    pub fn read(text: &'a str) -> Option<Self> {
        let (root, _) = Node::read(text, MAX_DEPTH)?;
        let system = root.flat()?;
        let geographic = if system.is("GEOGCS") {
            system
        } else {
            system.child("GEOGCS")?
        };
        let datum = geographic.child("DATUM")?;
        let spheroid = datum.child("SPHEROID")?;
        let degrees = geographic.child("UNIT")?.number(1)?.to_degrees();
        // Le méridien d'origine est toujours écrit en degrés, même si le système est en grades.
        let meridian = match geographic.child("PRIMEM") {
            Some(meridian) => meridian.number(1)?,
            None => 0.0,
        };
        let projection = if system.is("PROJCS") {
            Some(Projection::read(system, meridian, degrees)?)
        } else {
            None
        };
        Some(Self {
            name: system.name(),
            datum: [geographic.name(), datum.name()],
            ellipsoid: [spheroid.number(1)?, spheroid.number(2)?],
            shift: datum
                .child("TOWGS84")
                .map(|node| std::array::from_fn(|i| node.number(i).unwrap_or(0.0))),
            origin: if projection.is_some() {
                [0.0, 1.0]
            } else {
                [meridian, degrees]
            },
            projection,
        })
    }

    /// Compare avec un système de la table. `None` : il place les positions ailleurs.
    pub fn compare(&self, known: &Description) -> Option<Match> {
        let close = |a: f64, b: f64, tolerance: f64| (a - b).abs() <= tolerance;
        let same = close(self.ellipsoid[0], known.ellipsoid[0], SAME_LENGTH)
            && close(self.ellipsoid[1], known.ellipsoid[1], SAME_FLATTENING)
            && close(self.origin[0], known.origin[0], SAME_ANGLE)
            && close(self.origin[1], known.origin[1], SAME_ANGLE)
            && match (&self.projection, &known.projection) {
                (None, None) => true,
                (Some(a), Some(b)) => a.is_same(b),
                _ => false,
            };
        let shift = known.shift.unwrap_or_default();
        let same_shift = self.shift.is_none_or(|own| {
            let mut pairs = own.iter().zip(shift);
            pairs.all(|(a, b)| close(*a, b, SAME_LENGTH))
        });
        if !same || !same_shift {
            return None;
        }
        // Un seul mot commun ne prouve rien : Fort Desaix est en Martinique, Fort Marigot
        // à Saint-Martin.
        let other = words(&known.datum);
        let confirmed = self.datum.iter().any(|name| {
            let own = words(&[name]);
            own.is_subset(&other) && own.iter().any(|word| word.len() > 1 && !is_number(word))
        });
        // Les systèmes récents sont tous à un ou deux mètres du WGS 84. Pour les anciens,
        // il y a jusqu'à plusieurs centaines de mètres : les nombres seuls ne suffisent pas.
        let modern = shift == [0.0; 7]
            && close(known.ellipsoid[0], GRS_80[0], SAME_LENGTH)
            && close(known.ellipsoid[1], GRS_80[1], SAME_FLATTENING);
        Some(Match {
            same_ellipsoid: close(self.ellipsoid[1], known.ellipsoid[1], 1e-7),
            likeness: (
                (self.names().iter().zip(known.names()))
                    .filter(|(own, other)| words(&[own]) == words(&[other]))
                    .count(),
                words(&self.names())
                    .intersection(&words(&known.names()))
                    .count(),
            ),
            shift,
            certain: modern || confirmed || self.shift.is_some_and(|own| own != [0.0; 7]),
        })
    }

    fn names(&self) -> [&'a str; 3] {
        [self.name, self.datum[0], self.datum[1]]
    }
}

impl Projection {
    /// `meridian` : méridien d'origine, en degrés. `degrees` : taille de l'unité d'angle.
    fn read(system: &Node, meridian: f64, degrees: f64) -> Option<Self> {
        let written = simplify(system.child("PROJECTION")?.name());
        let mut method = match written.as_str() {
            "lambertconformalconic1sp" | "lambertconformalconic2sp" => "lambertconformalconic",
            "gausskruger" => "transversemercator",
            "mercator1sp" | "mercator2sp" => "mercator",
            "doublestereographic" => "obliquestereographic",
            "albers" => "albersconicequalarea",
            "cassini" => "cassinisoldner",
            "platecarree" | "equidistantcylindrical" => "equirectangular",
            "stereographicnorthpole" | "stereographicsouthpole" | "polarstereographicvarianta" => {
                "polarstereographic"
            }
            "rectifiedskeworthomorphicnaturalorigin" => "hotineobliquemercator",
            "rectifiedskeworthomorphiccenter" => "hotineobliquemercatorazimuthcenter",
            other => other,
        };
        // Le Web Mercator est une projection de Mercator sur une sphère. Les bibliothèques libres
        // l'indiquent à part, ce qui le distingue du Mercator ordinaire.
        if method == "mercator" && system.child("EXTENSION").is_some() {
            method = "mercatorauxiliarysphere";
        }
        let mut parameters: Vec<(&'static str, f64)> = Vec::new();
        for node in system.children.iter().filter(|node| node.is("PARAMETER")) {
            let value = node.number(1)?;
            let (name, factor) = match simplify(node.name()).as_str() {
                "falseeasting" => ("false_easting", 1.0),
                "falsenorthing" => ("false_northing", 1.0),
                "scalefactor" => ("scale_factor", 1.0),
                "centralmeridian" | "longitudeofcenter" | "longitudeoforigin" => {
                    ("central_meridian", degrees)
                }
                "latitudeoforigin" | "latitudeofcenter" => ("latitude_of_origin", degrees),
                "standardparallel1" => ("standard_parallel_1", degrees),
                "standardparallel2" => ("standard_parallel_2", degrees),
                "azimuth" => ("azimuth", degrees),
                "rectifiedgridangle" | "xyplanerotation" => ("rectified_grid_angle", degrees),
                "auxiliaryspheretype" if value == 0.0 => continue,
                // Un réglage inconnu change peut-être tout.
                _ => return None,
            };
            parameters.push((name, value * factor));
        }
        let mut projection = Self {
            method: method.to_owned(),
            parameters,
            unit: system.child("UNIT")?.number(1)?,
        };
        let central = projection.get("central_meridian").unwrap_or(0.0);
        projection.set("central_meridian", central + meridian);
        projection.complete();
        Some(projection)
    }

    /// Écrit les valeurs sous-entendues, qui changent d'un logiciel à l'autre.
    fn complete(&mut self) {
        if self.method == "polarstereographic"
            && let Some(first) = self.get("standard_parallel_1")
        {
            self.parameters.retain(|(n, _)| *n != "standard_parallel_1");
            self.set("latitude_of_origin", first);
        }
        if let Some(azimuth) = self.get("azimuth") {
            let grid = self.get("rectified_grid_angle").unwrap_or(azimuth);
            self.set("rectified_grid_angle", grid.rem_euclid(360.0));
            self.set("azimuth", azimuth.rem_euclid(360.0));
        }
        let latitude = self.get("latitude_of_origin").unwrap_or(0.0);
        self.set("latitude_of_origin", latitude);
        for (name, value) in [
            ("false_easting", 0.0),
            ("false_northing", 0.0),
            ("scale_factor", 1.0),
        ] {
            let value = self.get(name).unwrap_or(value);
            self.set(name, value);
        }
        if self.method == "lambertconformalconic" {
            let first = self.get("standard_parallel_1").unwrap_or(latitude);
            self.set("standard_parallel_1", first);
            let second = self.get("standard_parallel_2").unwrap_or(first);
            self.set("standard_parallel_2", second);
        } else if self.method.starts_with("mercator") || self.method == "equirectangular" {
            let first = self.get("standard_parallel_1").unwrap_or(0.0);
            self.set("standard_parallel_1", first);
        }
    }

    fn get(&self, name: &str) -> Option<f64> {
        let mut parameters = self.parameters.iter();
        parameters
            .find(|(n, _)| *n == name)
            .map(|(_, value)| *value)
    }

    fn set(&mut self, name: &'static str, value: f64) {
        self.parameters.retain(|(n, _)| *n != name);
        self.parameters.push((name, value));
        self.parameters.sort_by_key(|(n, _)| *n);
    }

    fn is_same(&self, other: &Self) -> bool {
        let same = |(a, b): (&(&str, f64), &(&str, f64))| {
            let tolerance = match a.0 {
                "scale_factor" => 1e-9,
                "false_easting" | "false_northing" => SAME_LENGTH,
                _ => SAME_ANGLE,
            };
            a.0 == b.0 && (a.1 - b.1).abs() <= tolerance
        };
        self.method == other.method
            && (self.unit / other.unit - 1.0).abs() < 1e-9
            && self.parameters.len() == other.parameters.len()
            && self.parameters.iter().zip(&other.parameters).all(same)
    }
}

/// « Lambert_Conformal_Conic » donne « lambertconformalconic ».
fn simplify(name: &str) -> String {
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

fn is_number(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_digit())
}

/// Mots de plusieurs noms, écrits de la même façon partout : « RGF_1993_Lambert_93 » et
/// « RGF93 / Lambert-93 » donnent tous deux « rgf », « 93 » et « lambert ».
fn words(names: &[&str]) -> BTreeSet<String> {
    let mut words = BTreeSet::new();
    for name in names.iter().map(|name| name.to_lowercase()) {
        // « Unknown based on GRS 1980… » : ce n'est pas un nom.
        if name.contains("unknown") {
            continue;
        }
        for part in name.split(|c: char| !c.is_alphanumeric()) {
            let letters = part.split(|c: char| c.is_ascii_digit());
            let digits = part.split(|c: char| !c.is_ascii_digit());
            for word in letters.chain(digits) {
                match word {
                    // Mots ajoutés par ArcGIS (« GCS_ », « D_ »), ou trop courants.
                    "" | "gcs" | "d" | "zone" | "datum" | "system" => continue,
                    _ => {}
                }
                let year = word.strip_prefix("19").filter(|year| year.len() == 2);
                words.insert(year.unwrap_or(word).to_owned());
            }
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_compared_word_by_word() {
        let set = |name| words(&[name]);
        assert_eq!(set("RGF_1993_Lambert_93"), set("RGF93 / Lambert-93"));
        assert_eq!(set("ETRS_1989_UTM_Zone_32N"), set("ETRS89 / UTM zone 32N"));
        assert_eq!(set("GCS_NTF_Paris"), set("NTF (Paris)"));
        assert!(set("Unknown based on GRS 1980 ellipsoid").is_empty());
        assert!(set("").is_empty());
    }

    #[test]
    fn only_a_complete_description_is_read() {
        let sphere = r#"SPHEROID["WGS 84",6378137,298.257223563]"#;
        let complete = format!(
            r#"GEOGCS["WGS 84", DATUM["WGS_1984",{sphere}],PRIMEM["Greenwich",0],UNIT["degree",0.0174532925199433]]"#
        );
        let expected = Description::read(&complete);
        assert!(expected.is_some());
        // Les parenthèses sont permises, comme la suite d'un autre élément.
        let round = complete.replace('[', "(").replace(']', ")");
        assert_eq!(Description::read(&round), expected);
        let followed = format!("{complete},VERTCS[\"IGN69\"]");
        assert_eq!(Description::read(&followed), expected);
        for end in 0..complete.len() {
            let cut = &complete[..end];
            assert_eq!(Description::read(cut), None, "coupé à {end}");
        }
        for text in [
            "",
            "]",
            "[]",
            "é[é",
            r#"LOCAL_CS["Undefined SRS",UNIT["unknown",0]]"#,
            r#"PROJCS["sans rien"]"#,
        ] {
            assert_eq!(Description::read(text), None, "{text}");
        }
        let wrong = complete.replace("6378137", "beaucoup");
        assert_eq!(Description::read(&wrong), None);
        assert_eq!(Description::read(&"A[".repeat(100_000)), None);
    }
}
