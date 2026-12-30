//! Systèmes de coordonnées des couches : reconnaissance, recherche, et conversion vers la carte.

use std::sync::LazyLock;

use proj4rs::Proj;
use proj4rs::errors::Result as ProjResult;
use proj4rs::transform::{Transform, TransformClosure, transform};

use crate::layer::Position;
use crate::projection::{Projection, lambert_to_world};
use crate::wkt::{self, Description};

/// Dépassement toléré en degrés, dû aux arrondis.
const TOLERANCE: f64 = 1e-6;
/// Zone où une position en Lambert 93 va directement sur une carte en Lambert 93, en mètres.
const LAMBERT_AREA: [[f64; 2]; 2] = [[-1e6, 3e6], [4e6, 9e6]];
/// Nombre de réponses d'une recherche.
const MAX_RESULTS: usize = 40;

/// Système de coordonnées, désigné par son code EPSG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Crs(u16);

/// Versions récentes du RGF93, absentes de la table : à quelques centimètres près, les mêmes.
fn table_code(code: u16) -> (u16, &'static str) {
    match code {
        9793 => (2154, "RGF93 v2"),
        9794 => (2154, "RGF93 v2b"),
        9822..=9830 => (code - 9822 + 3942, "RGF93 v2"),
        9842..=9850 => (code - 9842 + 3942, "RGF93 v2b"),
        9777 | 9779 => (4171, "RGF93 v2"),
        9782 | 9784 => (4171, "RGF93 v2b"),
        _ => (code, "RGF93"),
    }
}

/// Nom d'un système utilisable sur une carte : ni altitudes, ni coordonnées géocentriques.
fn table_name(code: u16) -> Option<String> {
    let (known, realization) = table_code(code);
    let wkt = crs_definitions::from_code(known)?.wkt;
    let text = ["PROJCS[\"", "GEOGCS[\""]
        .iter()
        .find_map(|start| wkt.strip_prefix(start))?;
    let name = text.split('"').next()?;
    Some(if code == known {
        name.to_owned()
    } else {
        name.replacen("RGF93", realization, 1)
    })
}

fn table_projection(code: u16) -> Option<Proj> {
    let definition = crs_definitions::from_code(table_code(code).0)?;
    Proj::from_proj_string(definition.proj4).ok()
}

impl Crs {
    pub const WGS_84: Self = Self(4326);
    pub const LAMBERT_93: Self = Self(2154);

    /// `None` : code inconnu, ou système que Gisèle ne sait pas convertir.
    pub fn from_code(code: u16) -> Option<Self> {
        table_name(code)?;
        table_projection(code).map(|_| Self(code))
    }

    /// Lit les écritures courantes : « EPSG:2154 », « urn:ogc:def:crs:EPSG::2154 »,
    /// « urn:ogc:def:crs:OGC:1.3:CRS84 »… À défaut de code, un nom officiel écrit en entier.
    pub fn from_name(name: &str) -> Option<Self> {
        let code = name.trim().rsplit([':', '/']).next()?;
        if code.eq_ignore_ascii_case("CRS84") {
            return Some(Self::WGS_84);
        }
        match code.parse() {
            Ok(code) => Self::from_code(code),
            Err(_) => Self::from_title(name),
        }
    }

    /// Lit la description complète d'un système (WKT), comme dans un fichier `.prj`.
    /// Dans le doute, `None` : mieux vaut demander que mal placer la couche.
    pub fn from_wkt(text: &str) -> Option<Self> {
        if let Some(crs) = wkt::code(text).and_then(Self::from_code) {
            return Some(crs);
        }
        let description = Description::read(text)?;
        let mut found: Vec<_> = (wkt::KNOWN.iter())
            .filter_map(|(code, known)| {
                let same = description.compare(known)?;
                Some((same, table_name(*code)?.len(), *code))
            })
            .collect();
        // À ressemblance égale, le nom le plus court : le plus général.
        found.sort_by(|(a, a_length, a_code), (b, b_length, b_code)| {
            (b.same_ellipsoid.cmp(&a.same_ellipsoid))
                .then(b.likeness.cmp(&a.likeness))
                .then((a_length, a_code).cmp(&(b_length, b_code)))
        });
        let (best, _, code) = *found.first()?;
        let rival =
            (found.iter()).any(|(m, ..)| m.likeness >= best.likeness && m.shift != best.shift);
        (best.certain && !rival).then(|| Self::from_code(code))?
    }

    /// Un nom partagé par plusieurs systèmes ne suffit pas.
    fn from_title(name: &str) -> Option<Self> {
        let name = simplify(name);
        let mut same = SEARCHABLE.iter().filter(|(code, text)| {
            text.strip_suffix(&code.to_string())
                .is_some_and(|text| text.trim_end() == name)
        });
        let (code, _) = same.next()?;
        same.next().is_none().then(|| Self::from_code(*code))?
    }

    pub fn code(self) -> u16 {
        self.0
    }

    /// Nom officiel, en anglais.
    pub fn name(self) -> String {
        table_name(self.0).unwrap_or_default()
    }

    /// Positions en degrés, et non en mètres.
    pub fn is_geographic(self) -> bool {
        let known = crs_definitions::from_code(table_code(self.0).0);
        known.is_some_and(|known| known.wkt.starts_with("GEOGCS"))
    }

    /// Degrés confondus avec le WGS 84 : l'écart est inférieur au mètre
    /// (4171 : RGF93, 4258 : ETRS89).
    fn is_wgs84(self) -> bool {
        matches!(table_code(self.0).0, 4326 | 4171 | 4258)
    }

    fn is_lambert93(self) -> bool {
        table_code(self.0).0 == Self::LAMBERT_93.0
    }

    /// Cherche par code ou par mots du nom, sans tenir compte des accents, tirets et majuscules.
    pub fn search(text: &str) -> Vec<Self> {
        let words: Vec<String> = simplify(text).split(' ').map(str::to_owned).collect();
        let mut found: Vec<&(u16, String)> = SEARCHABLE
            .iter()
            .filter(|(_, name)| words.iter().all(|word| name.contains(word.as_str())))
            .collect();
        // Le code exact d'abord, puis les noms les plus courts : les plus généraux.
        found.sort_by_key(|(code, name)| (code.to_string() != text.trim(), name.len(), *code));
        found
            .into_iter()
            .filter_map(|(code, _)| Self::from_code(*code))
            .take(MAX_RESULTS)
            .collect()
    }

    /// Systèmes français probables d'après l'étendue des coordonnées, le plus courant d'abord.
    pub fn suggest(positions: impl Iterator<Item = Position>) -> Vec<Self> {
        let Some([west, south, east, north]) =
            positions.map(|[x, y]| [x, y, x, y]).reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            })
        else {
            return Vec::new();
        };
        let within =
            |[x0, y0, x1, y1]: [f64; 4]| x0 <= west && y0 <= south && east <= x1 && north <= y1;
        let zones = (0..9u16).map(|i| {
            // Chaque zone conique conforme a sa propre origine, à un million de mètres des autres.
            let origin = f64::from(i) * 1e6 + 1.2e6;
            (3942 + i, [1.0e6, origin - 1.7e5, 2.4e6, origin + 1.7e5])
        });
        let areas = [
            (4326, [-180.0, -90.0, 180.0, 90.0]),
            (2154, [0.0, 6.0e6, 1.3e6, 7.2e6]),
            (27572, [0.0, 1.6e6, 1.25e6, 2.7e6]),
            (5490, [4.0e5, 1.55e6, 8.0e5, 2.05e6]),
            (2972, [1.0e5, 2.0e5, 6.0e5, 7.0e5]),
            (2975, [3.0e5, 7.6e6, 4.0e5, 7.72e6]),
            (4471, [4.9e5, 8.5e6, 5.5e5, 8.65e6]),
        ];
        let near = areas.into_iter().chain(zones);
        near.filter(|(_, area)| within(*area))
            .map(|(code, _)| Self(code))
            .collect()
    }
}

/// Codes et noms simplifiés de toute la table.
static SEARCHABLE: LazyLock<Vec<(u16, String)>> = LazyLock::new(|| {
    (1..=u16::MAX)
        .filter_map(|code| Some((code, format!("{} {code}", simplify(&table_name(code)?)))))
        .collect()
});

/// Minuscules et mots séparés par une seule espace : « RGF93 / Lambert-93 » donne « rgf93 lambert 93 ».
fn simplify(text: &str) -> String {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    words.join(" ")
}

/// Positions converties une à une. Celles qui n'ont pas de sens deviennent `NaN`,
/// sans arrêter les autres.
struct Each<'a>(&'a mut [Position]);

impl Transform for Each<'_> {
    fn transform_coordinates<F: TransformClosure>(&mut self, f: &mut F) -> ProjResult<()> {
        for p in self.0.iter_mut() {
            *p = match f(p[0], p[1], 0.0) {
                Ok((x, y, _)) if x.is_finite() && y.is_finite() => [x, y],
                _ => [f64::NAN; 2],
            };
        }
        Ok(())
    }
}

static WGS_84: LazyLock<Proj> =
    LazyLock::new(|| table_projection(4326).expect("WGS 84 dans la table"));
/// `+over` : la carte s'ouvre au 180e méridien, comme les données, et non à l'opposé du 3e.
static LAMBERT_93: LazyLock<Proj> = LazyLock::new(|| {
    let definition = crs_definitions::from_code(2154).expect("Lambert 93 dans la table");
    let text = format!("{} +over", definition.proj4);
    Proj::from_proj_string(&text).expect("Lambert 93 pris en charge")
});

fn convert(from: &Proj, to: &Proj, positions: &mut [Position]) {
    let scale = |positions: &mut [Position], factor: f64| {
        for p in positions {
            *p = p.map(|v| v * factor);
        }
    };
    // Les degrés s'échangent en radians.
    if from.is_latlong() {
        scale(positions, 1f64.to_radians());
    }
    if transform(from, to, &mut Each(positions)).is_err() {
        positions.fill([f64::NAN; 2]);
    }
    if to.is_latlong() {
        scale(positions, 1f64.to_degrees());
    }
}

/// Vers des longitudes et latitudes en degrés (WGS 84). `NaN` si la position n'a pas de sens.
pub fn to_degrees(crs: Crs, positions: &mut [Position]) {
    if crs == Crs::LAMBERT_93 {
        convert(&LAMBERT_93, &WGS_84, positions);
    } else if !crs.is_wgs84() {
        match table_projection(crs.0) {
            Some(source) => convert(&source, &WGS_84, positions),
            None => positions.fill([f64::NAN; 2]),
        }
    }
}

/// Inverse de [`to_degrees`].
pub(crate) fn from_degrees(crs: Crs, positions: &mut [Position]) {
    if crs == Crs::LAMBERT_93 {
        convert(&WGS_84, &LAMBERT_93, positions);
    } else if let (false, Some(target)) = (crs.is_wgs84(), table_projection(crs.0)) {
        convert(&WGS_84, &target, positions);
    }
}

/// Position placée dans le monde de la carte.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub world: [f64; 2],
    /// Côtés de la carte dépassés, un bit pour chacun. La position est alors ramenée au bord :
    /// un trait entre deux positions qui dépassent du même côté ne représente rien.
    pub beyond: u8,
}

impl Placed {
    pub fn is_visible(self) -> bool {
        self.beyond == 0
    }
}

/// Place les positions d'une couche sur la carte.
pub struct Placer {
    source: Crs,
    projection: Option<Proj>,
    target: Projection,
}

impl Placer {
    pub fn new(source: Crs, target: Projection) -> Self {
        Self {
            source,
            // Préparée une fois pour toutes les positions de la couche.
            projection: (!source.is_wgs84())
                .then(|| table_projection(source.0))
                .flatten(),
            target,
        }
    }

    /// Projection de la carte.
    pub fn target(&self) -> Projection {
        self.target
    }

    /// `None` : la position n'a pas de sens dans ce système.
    pub fn place(&self, positions: &[Position]) -> Vec<Option<Placed>> {
        if self.is_direct(positions) {
            let placed = |p: &Position| {
                Some(Placed {
                    world: lambert_to_world(*p),
                    beyond: 0,
                })
            };
            return positions.iter().map(placed).collect();
        }
        let mut degrees = positions.to_vec();
        if let Some(source) = &self.projection {
            convert(source, &WGS_84, &mut degrees);
        }
        let known: Vec<bool> = (degrees.iter())
            .map(|p| p.iter().all(|v| v.is_finite()))
            .collect();
        let [west, south, east, north] = self.target.domain();
        let beyond: Vec<u8> = degrees
            .iter_mut()
            .map(|p| {
                let [lon, lat] = *p;
                *p = [lon.clamp(west, east), lat.clamp(south, north)];
                u8::from(lon < west - TOLERANCE)
                    | u8::from(lon > east + TOLERANCE) << 1
                    | u8::from(lat < south - TOLERANCE) << 2
                    | u8::from(lat > north + TOLERANCE) << 3
            })
            .collect();
        self.target.place(&mut degrees);
        degrees
            .into_iter()
            .zip(beyond)
            .zip(known)
            .map(|((world, beyond), known)| known.then_some(Placed { world, beyond }))
            .collect()
    }

    /// Du Lambert 93 sur une carte en Lambert 93 : rien à convertir.
    fn is_direct(&self, positions: &[Position]) -> bool {
        let [xs, ys] = LAMBERT_AREA;
        self.target == Projection::Lambert93
            && self.source.is_lambert93()
            && positions
                .iter()
                .all(|[x, y]| (xs[0]..xs[1]).contains(x) && (ys[0]..ys[1]).contains(y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crs(code: u16) -> Crs {
        Crs::from_code(code).unwrap_or_else(|| panic!("{code} inconnu"))
    }

    /// Positions de référence calculées avec PROJ 9 (`cs2cs`), indépendant de proj4rs.
    #[test]
    fn agrees_with_proj() {
        let references = [
            (2154, [3.0, 46.5], [700_000.0, 6_600_000.0]),
            (2154, [5.4, 43.9], [892_802.901_3, 6_314_151.861_0]),
            (9794, [2.2945, 48.8584], [648_237.301_5, 6_862_271.681_6]),
            (2154, [9.45, 42.7], [1_228_546.045_3, 6_199_420.644_0]),
            (2154, [-4.5, 48.4], [145_709.788_9, 6_837_422.082_6]),
            (3942, [9.45, 42.7], [2_227_985.225_0, 1_297_646.976_8]),
            (3944, [5.4, 43.9], [1_892_774.512_8, 3_191_694.750_6]),
            (9844, [5.4, 43.9], [1_892_774.512_8, 3_191_694.750_6]),
            (3950, [2.2945, 48.8584], [1_648_226.108_0, 9_073_280.151_2]),
            (3035, [5.4, 43.9], [3_950_828.711_7, 2_321_409.045_2]),
            (32631, [5.4, 43.9], [692_743.004_6, 4_863_566.122_9]),
            (5490, [-61.5, 16.2], [660_342.312_4, 1_791_644.131_5]),
            (2972, [-52.3, 4.9], [355_855.438_4, 541_750.163_6]),
            (2975, [55.5, -21.1], [344_197.575_4, 7_666_050.711_0]),
            (4471, [45.2, -12.8], [521_705.548_0, 8_584_972.962_5]),
        ];
        for (code, degrees, projected) in references {
            let mut position = [projected];
            to_degrees(crs(code), &mut position);
            let error = position[0].map(|v| v);
            let meters = (error[0] - degrees[0]).hypot(error[1] - degrees[1]) * 111_320.0;
            assert!(meters < 0.001, "{code} : {meters} m");
        }
    }

    /// Sans la grille de l'IGN, l'ancien système français reste à quelques mètres.
    #[test]
    fn the_old_french_system_is_a_few_meters_off() {
        for (degrees, projected) in [
            ([2.2945, 48.8584], [596_916.022_6, 2_428_896.926_1]),
            ([5.4, 43.9], [846_336.675_9, 1_882_404.806_1]),
        ] {
            let mut position = [projected];
            to_degrees(crs(27572), &mut position);
            let [lon, lat] = position[0];
            let meters = (lon - degrees[0]).hypot(lat - degrees[1]) * 111_320.0;
            assert!(meters < 8.0, "{meters} m");
        }
    }

    #[test]
    fn reads_the_usual_names() {
        for name in [
            "EPSG:2154",
            "epsg:2154",
            "urn:ogc:def:crs:EPSG::2154",
            "http://www.opengis.net/def/crs/EPSG/0/2154",
        ] {
            assert_eq!(Crs::from_name(name), Some(Crs::LAMBERT_93), "{name}");
        }
        let crs84 = "urn:ogc:def:crs:OGC:1.3:CRS84";
        assert_eq!(Crs::from_name(crs84), Some(Crs::WGS_84));
        // Inconnu, trop grand, altitudes seules (IGN69) et coordonnées géocentriques.
        for name in [
            "",
            "Lambert 93",
            "EPSG:1",
            "ESRI:102110",
            "EPSG:5720",
            "EPSG:4978",
        ] {
            assert_eq!(Crs::from_name(name), None, "{name}");
        }
    }

    /// Description comme en écrit ArcGIS, sans code.
    fn esri(name: &str, geographic: &str, projection: &str, parameters: &[(&str, f64)]) -> String {
        let parameters: String = (parameters.iter())
            .map(|(name, value)| format!(r#"PARAMETER["{name}",{value:?}],"#))
            .collect();
        format!(
            r#"PROJCS["{name}",{geographic},PROJECTION["{projection}"],{parameters}UNIT["Meter",1.0]]"#
        )
    }

    fn geographic(name: &str, datum: &str, spheroid: &str) -> String {
        format!(
            r#"GEOGCS["{name}",DATUM["{datum}",SPHEROID[{spheroid}]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]]"#
        )
    }

    const GRS_80: &str = r#""GRS_1980",6378137.0,298.257222101"#;
    const WGS_84: &str = r#""WGS_1984",6378137.0,298.257223563"#;
    const CLARKE: &str = r#""Clarke_1880_IGN",6378249.2,293.4660212936265"#;
    const BESSEL: &str = r#""Bessel_1841",6377397.155,299.1528128"#;

    /// Zone UTM, avec le méridien central donné.
    fn utm(meridian: f64) -> [(&'static str, f64); 5] {
        [
            ("False_Easting", 500_000.0),
            ("False_Northing", 0.0),
            ("Central_Meridian", meridian),
            ("Scale_Factor", 0.9996),
            ("Latitude_Of_Origin", 0.0),
        ]
    }

    #[test]
    fn recognizes_a_system_without_its_code() {
        let wgs_84 = geographic("GCS_WGS_1984", "D_WGS_1984", WGS_84);
        let rgf_93 = geographic("GCS_RGF_1993", "D_RGF_1993", GRS_80);
        let etrs_89 = geographic("GCS_ETRS_1989", "D_ETRS_1989", GRS_80);
        let ntf = geographic("GCS_NTF_Paris", "D_NTF", CLARKE)
            .replace(r#""Greenwich",0.0"#, r#""Paris",2.33722917"#)
            .replace(
                r#""Degree",0.0174532925199433"#,
                r#""Grad",0.01570796326794897"#,
            );
        let swiss = geographic("GCS_CH1903+", "D_CH1903+", BESSEL);
        let lambert_93 = [
            ("False_Easting", 700_000.0),
            ("False_Northing", 6_600_000.0),
            ("Central_Meridian", 3.0),
            ("Standard_Parallel_1", 49.0),
            ("Standard_Parallel_2", 44.0),
            ("Latitude_Of_Origin", 46.5),
        ];
        let lambert_2 = [
            ("False_Easting", 600_000.0),
            ("False_Northing", 2_200_000.0),
            ("Central_Meridian", 0.0),
            ("Standard_Parallel_1", 52.0),
            ("Scale_Factor", 0.99987742),
            ("Latitude_Of_Origin", 52.0),
        ];
        let web = [
            ("False_Easting", 0.0),
            ("False_Northing", 0.0),
            ("Central_Meridian", 0.0),
            ("Standard_Parallel_1", 0.0),
            ("Auxiliary_Sphere_Type", 0.0),
        ];
        let lv95 = [
            ("False_Easting", 2_600_000.0),
            ("False_Northing", 1_200_000.0),
            ("Scale_Factor", 1.0),
            ("Azimuth", 90.0),
            ("Longitude_Of_Center", 7.43958333333333),
            ("Latitude_Of_Center", 46.9524055555556),
        ];
        let south_pole = [("Central_Meridian", 0.0), ("Standard_Parallel_1", -71.0)];
        let conic = "Lambert_Conformal_Conic";
        for (code, text) in [
            (4326, wgs_84.clone()),
            (4171, rgf_93.clone()),
            (4258, etrs_89.clone()),
            (
                2154,
                esri("RGF_1993_Lambert_93", &rgf_93, conic, &lambert_93),
            ),
            // Le nom ne compte pas quand les nombres suffisent.
            (2154, esri("Lambert_93_bis", &rgf_93, conic, &lambert_93)),
            (
                3857,
                esri(
                    "WGS_1984_Web_Mercator_Auxiliary_Sphere",
                    &wgs_84,
                    "Mercator_Auxiliary_Sphere",
                    &web,
                ),
            ),
            (
                25832,
                esri(
                    "ETRS_1989_UTM_Zone_32N",
                    &etrs_89,
                    "Transverse_Mercator",
                    &utm(9.0),
                ),
            ),
            (
                32632,
                esri(
                    "WGS_1984_UTM_Zone_32N",
                    &wgs_84,
                    "Transverse_Mercator",
                    &utm(9.0),
                ),
            ),
            // Le méridien de Paris, en grades.
            (
                27572,
                esri("NTF_Paris_Lambert_Zone_II", &ntf, conic, &lambert_2),
            ),
            (
                2056,
                esri(
                    "CH1903+_LV95",
                    &swiss,
                    "Hotine_Oblique_Mercator_Azimuth_Center",
                    &lv95,
                ),
            ),
            (
                3031,
                esri(
                    "WGS_1984_Antarctic_Polar_Stereographic",
                    &wgs_84,
                    "Stereographic_South_Pole",
                    &south_pole,
                ),
            ),
        ] {
            assert_eq!(Crs::from_wkt(&text).map(Crs::code), Some(code), "{text}");
        }
    }

    #[test]
    fn an_unsure_description_is_not_guessed() {
        let fort_desaix = geographic(
            "GCS_Fort_Desaix",
            "D_Fort_Desaix",
            r#""International_1924",6378388.0,297.0"#,
        );
        let unknown = geographic("GCS_Unknown", "D_Unknown", CLARKE);
        let wgs_84 = geographic("GCS_WGS_1984", "D_WGS_1984", WGS_84);
        let mercator = "Transverse_Mercator";
        for text in [
            // Ancien système de la Martinique, à 600 m de celui de Saint-Martin.
            esri("Fort_Desaix_UTM_20N", &fort_desaix, mercator, &utm(-63.0)),
            unknown,
            // Projection faite sur mesure, et réglage inconnu.
            esri("Perso", &wgs_84, mercator, &utm(8.5)),
            esri("Perso", &wgs_84, mercator, &[("Tilt", 1.0)]),
            r#"LOCAL_CS["Undefined SRS",UNIT["unknown",0]]"#.to_owned(),
            String::new(),
        ] {
            assert_eq!(Crs::from_wkt(&text), None, "{text}");
        }
    }

    #[test]
    fn a_written_code_comes_first() {
        let lambert = crs_definitions::EPSG_2154.wkt;
        assert_eq!(Crs::from_wkt(lambert), Some(Crs::LAMBERT_93));
        // Code inconnu de Gisèle : la description prend le relais.
        let renamed = lambert.replace(r#"AUTHORITY["EPSG","2154"]"#, r#"AUTHORITY["EPSG","1"]"#);
        assert_ne!(renamed, lambert);
        assert_eq!(Crs::from_wkt(&renamed), Some(Crs::LAMBERT_93));
        let with_heights = format!(
            r#"COMPD_CS["RGF93 / Lambert-93 + NGF-IGN69 height",{lambert},VERT_CS["NGF-IGN69 height"]]"#
        );
        assert_eq!(Crs::from_wkt(&with_heights), Some(Crs::LAMBERT_93));
    }

    #[test]
    fn finds_a_system_by_name_or_code() {
        let codes = |text| -> Vec<u16> { Crs::search(text).iter().map(|c| c.code()).collect() };
        assert_eq!(codes("2154")[0], 2154);
        assert_eq!(codes(" lambert-93")[0], 2154);
        assert!(codes("Lambert 93").contains(&9794));
        assert_eq!(codes("rgf93 cc44")[0], 3944);
        assert!(codes("utm 20n").contains(&5490));
        assert!(codes("zzz").is_empty());
        assert!(codes("utm").len() <= MAX_RESULTS);
        assert_eq!(crs(9844).name(), "RGF93 v2b / CC44");
        assert_eq!(crs(4326).name(), "WGS 84");
    }

    #[test]
    fn suggests_from_the_coordinates() {
        let first = |position| {
            Crs::suggest([position].into_iter())
                .first()
                .map(|c| c.code())
        };
        assert_eq!(first([5.4, 43.9]), Some(4326));
        assert_eq!(first([892_390.2, 6_313_510.1]), Some(2154));
        assert_eq!(first([1_892_774.5, 3_191_694.7]), Some(3944));
        assert_eq!(first([846_336.6, 1_882_404.8]), Some(27572));
        assert_eq!(first([344_197.5, 7_666_050.7]), Some(2975));
        assert_eq!(first([1e9, 1e9]), None);
        assert!(Crs::suggest(std::iter::empty()).is_empty());
    }

    #[test]
    fn the_same_place_from_any_system() {
        let place = |code, position, target| {
            let placed = Placer::new(crs(code), target).place(&[position]);
            let placed = placed[0].expect("position abandonnée");
            assert!(placed.is_visible());
            placed.world
        };
        for target in [
            Projection::WebMercator,
            Projection::Wgs84,
            Projection::Lambert93,
        ] {
            let expected = target.to_world(5.4, 43.9);
            for (code, position) in [
                (4326, [5.4, 43.9]),
                (2154, [892_802.901_3, 6_314_151.861_0]),
                (3944, [1_892_774.512_8, 3_191_694.750_6]),
            ] {
                let [x, y] = place(code, position, target);
                let error = (x - expected[0]).hypot(y - expected[1]) * 4e7;
                assert!(error < 0.01, "{code} vers {target:?} : {error} m");
            }
        }
    }

    #[test]
    fn what_is_off_the_map_stays_at_the_edge() {
        let positions = [[0.0, -80.0], [90.0, -75.0], [55.5, -21.1], [0.0, 89.0]];
        let placer = Placer::new(Crs::WGS_84, Projection::Lambert93);
        let placed = placer.place(&positions);
        let [Some(antarctica), Some(dome_c), Some(reunion), Some(pole)] = placed[..] else {
            panic!("une position a disparu");
        };
        assert!(reunion.is_visible() && !antarctica.is_visible() && !pole.is_visible());
        assert_ne!(antarctica.beyond & dome_c.beyond, 0);
        assert_eq!(antarctica.beyond & pole.beyond, 0);
        assert_eq!(antarctica.beyond & reunion.beyond, 0);
        // Des coordonnées absurdes sont abandonnées.
        let placer = Placer::new(crs(32631), Projection::WebMercator);
        let placed = placer.place(&[[f64::NAN, 0.0], [5e5, 5e6], [1e300, 1e300]]);
        assert!(matches!(placed[..], [None, Some(_), None]));
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        assert_eq!(placer.place(&[[f64::INFINITY, 0.0]]), [None]);
    }
}
