//! Lecture d'un Shapefile. Il tient en plusieurs fichiers voisins : les géométries (`.shp`), leurs
//! emplacements (`.shx`), les attributs (`.dbf`) et le système de coordonnées (`.prj`). Seul le
//! premier est indispensable ; les attributs ne sont pas encore lus.

use std::fs::{self, File};
use std::io::{BufReader, Cursor, Read};
use std::num::NonZero;
use std::ops::Range;
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::thread;

use gisele_core::crs::Crs;
use gisele_core::layer::{Position, VectorData};
use shapefile::{Error, Patch, Point, PointM, PointZ, PolygonRing, Shape, ShapeReader};

use crate::vector::{Dataset, ReadError};

/// Extensions des fichiers qui accompagnent un `.shp`.
const COMPANIONS: [&str; 13] = [
    "shx", "dbf", "prj", "qpj", "cpg", "cst", "sbn", "sbx", "qix", "qmd", "qml", "fix", "xml",
];

/// Nombre d'objets qui justifie de partager la lecture.
const SHARE: usize = 1000;

/// Retire les fichiers qui accompagnent un `.shp` de la même liste : on les choisit souvent
/// ensemble, et ils s'ouvrent avec lui.
pub fn without_companions(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let lower = |path: &Path| path.as_os_str().to_string_lossy().to_lowercase();
    let is = |path: &Path, extensions: &[&str]| {
        let extension = path.extension().unwrap_or_default().to_string_lossy();
        extensions.iter().any(|e| extension.eq_ignore_ascii_case(e))
    };
    let main: Vec<String> = (paths.iter().filter(|path| is(path, &["shp"])))
        .map(|path| lower(&path.with_extension("")))
        .collect();
    let mut kept = paths;
    kept.retain(|path| {
        let stem = path.with_extension("");
        // « routes.shp.xml »
        let stem = if is(&stem, &["shp"]) {
            stem.with_extension("")
        } else {
            stem
        };
        !is(path, &COMPANIONS) || !main.contains(&lower(&stem))
    });
    kept
}

pub fn read(path: &Path) -> Result<Dataset, ReadError> {
    // En mémoire : l'index fait sauter d'un objet à l'autre, ce que le disque rend très lent.
    let bytes = fs::read(path).map_err(|_| ReadError::File)?;
    let deleted = deleted(path);
    let index = fs::read(path.with_extension("shx")).unwrap_or_default();
    // Un index abîmé, ou resté d'une ancienne version, n'empêche pas de lire la suite des objets.
    let data = read_indexed(&bytes, &index, &deleted)
        .or_else(|_| read_in_order(&bytes, &deleted))
        .map_err(|_| ReadError::Content)?;
    Dataset::new(data, find_crs(path))
}

/// Système décrit par le `.prj` ou, à défaut, par le `.qpj` des anciennes versions de QGIS.
fn find_crs(path: &Path) -> Option<Crs> {
    ["prj", "qpj"].iter().find_map(|extension| {
        let text = fs::read(path.with_extension(extension)).ok()?;
        Crs::from_wkt(String::from_utf8_lossy(&text).trim_start_matches('\u{feff}'))
    })
}

/// Objets supprimés : ils restent dans le `.shp`, et seul le `.dbf` le dit.
fn deleted(path: &Path) -> Vec<bool> {
    let read = || -> std::io::Result<Vec<bool>> {
        let mut file = BufReader::new(File::open(path.with_extension("dbf"))?);
        let mut header = [0; 32];
        file.read_exact(&mut header)?;
        let short = |i: usize| i64::from(u16::from_le_bytes([header[i], header[i + 1]]));
        let (start, length) = (short(8), short(10));
        file.seek_relative(start - 32)?;
        let mut marks = Vec::new();
        let mut mark = [0];
        let count = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        for _ in 0..count {
            // Un `.dbf` coupé : le reste n'est pas marqué.
            if length == 0 || file.read_exact(&mut mark).is_err() {
                break;
            }
            marks.push(mark == *b"*");
            file.seek_relative(length - 1)?;
        }
        Ok(marks)
    };
    read().unwrap_or_default()
}

/// L'index donne la place de chaque objet : tous les cœurs lisent le fichier en même temps.
fn read_indexed(bytes: &[u8], index: &[u8], deleted: &[bool]) -> Result<VectorData, Error> {
    let open = || ShapeReader::with_shx(Cursor::new(bytes), index);
    let count = open()?.shape_count()?;
    let cores = thread::available_parallelism().map_or(1, NonZero::get);
    let share = count.div_ceil(cores).max(SHARE);
    let read = |ranks: Range<usize>| -> Result<VectorData, Error> {
        let mut reader = open()?;
        let mut data = VectorData::default();
        for rank in ranks {
            // Un par un : le parcours de la crate suppose les objets rangés dans l'ordre.
            let shape = reader
                .read_nth_shape(rank)
                .ok_or(Error::MissingIndexFile)??;
            if deleted.get(rank) != Some(&true) {
                add(&mut data, shape);
            }
        }
        Ok(data)
    };
    thread::scope(|scope| {
        let starts = (0..count).step_by(share);
        let parts: Vec<_> = starts
            .map(|start| scope.spawn(move || read(start..count.min(start + share))))
            .collect();
        let mut data = VectorData::default();
        for part in parts {
            data.append(part.join().unwrap_or_else(|panic| resume_unwind(panic))?);
        }
        Ok(data)
    })
}

/// Sans index : les objets se suivent dans le fichier.
fn read_in_order(bytes: &[u8], deleted: &[bool]) -> Result<VectorData, Error> {
    let mut data = VectorData::default();
    let mut reader = ShapeReader::new(Cursor::new(bytes))?;
    for (rank, shape) in reader.iter_shapes().enumerate() {
        let shape = shape?;
        if deleted.get(rank) != Some(&true) {
            add(&mut data, shape);
        }
    }
    Ok(data)
}

fn add(data: &mut VectorData, shape: Shape) {
    data.features += 1;
    match shape {
        // Objet sans géométrie.
        Shape::NullShape => {}
        Shape::Point(point) => add_points(data, &[point]),
        Shape::PointM(point) => add_points(data, &[point]),
        Shape::PointZ(point) => add_points(data, &[point]),
        Shape::Multipoint(points) => add_points(data, points.points()),
        Shape::MultipointM(points) => add_points(data, points.points()),
        Shape::MultipointZ(points) => add_points(data, points.points()),
        Shape::Polyline(line) => add_lines(data, line.parts()),
        Shape::PolylineM(line) => add_lines(data, line.parts()),
        Shape::PolylineZ(line) => add_lines(data, line.parts()),
        Shape::Polygon(polygon) => add_rings(data, polygon.rings()),
        Shape::PolygonM(polygon) => add_rings(data, polygon.rings()),
        Shape::PolygonZ(polygon) => add_rings(data, polygon.rings()),
        Shape::Multipatch(surfaces) => add_patches(data, surfaces.patches()),
    }
}

/// Est et nord d'un point, avec ou sans altitude et mesure.
trait Place {
    fn place(&self) -> Position;
}

macro_rules! place {
    ($($point:ty),*) => {
        $(impl Place for $point {
            fn place(&self) -> Position {
                [self.x, self.y]
            }
        })*
    };
}
place!(Point, PointM, PointZ);

/// Vide si une coordonnée n'est pas un nombre : la géométrie est alors ignorée.
fn positions(points: &[impl Place]) -> Vec<Position> {
    let positions: Vec<_> = points.iter().map(Place::place).collect();
    let valid = positions.iter().flatten().all(|v| v.is_finite());
    if valid { positions } else { Vec::new() }
}

fn add_points<P: Place>(data: &mut VectorData, points: &[P]) {
    for point in points {
        data.points.extend(positions(std::slice::from_ref(point)));
    }
}

fn add_lines<P: Place>(data: &mut VectorData, parts: &[Vec<P>]) {
    let lines = parts.iter().map(|part| positions(part));
    data.lines.extend(lines.filter(|line| !line.is_empty()));
}

/// Les contours et les trous se suivent sans ordre imposé : seul leur sens les distingue.
fn add_rings<P: Place>(data: &mut VectorData, rings: &[PolygonRing<P>]) {
    let mut polygons = Vec::new();
    let mut holes = Vec::new();
    for ring in rings {
        let positions = positions(ring.points());
        if positions.is_empty() {
            continue;
        }
        match ring {
            PolygonRing::Outer(_) => polygons.push(vec![positions]),
            PolygonRing::Inner(_) => holes.push(positions),
        }
    }
    let boxes: Vec<_> = polygons
        .iter()
        .map(|polygon| Bounds::of(&polygon[0]))
        .collect();
    let mut alone = Vec::new();
    for hole in holes {
        let bounds = Bounds::of(&hole);
        // Une île dans un lac a aussi ses lacs : le bon contour est le plus petit.
        let owner = (0..boxes.len())
            .filter(|&i| boxes[i].contains(&bounds))
            .filter(|&i| surrounds(&polygons[i][0], &hole))
            .min_by(|&a, &b| boxes[a].area().total_cmp(&boxes[b].area()));
        match owner {
            Some(i) => polygons[i].push(hole),
            // Contour dessiné dans le mauvais sens.
            None => alone.push(vec![hole]),
        }
    }
    data.polygons.extend(polygons);
    data.polygons.extend(alone);
}

/// Surfaces d'un objet en volume : seule leur emprise au sol est dessinée.
fn add_patches(data: &mut VectorData, patches: &[Patch]) {
    for patch in patches {
        let positions = positions(patch.points());
        if positions.is_empty() {
            continue;
        }
        match patch {
            Patch::TriangleStrip(_) => {
                let triangles = positions.windows(3).map(|triangle| vec![triangle.to_vec()]);
                data.polygons.extend(triangles);
            }
            Patch::TriangleFan(_) => {
                let sides = positions[1..].windows(2);
                let triangles = sides.map(|side| vec![vec![positions[0], side[0], side[1]]]);
                data.polygons.extend(triangles);
            }
            Patch::OuterRing(_) | Patch::FirstRing(_) => data.polygons.push(vec![positions]),
            Patch::InnerRing(_) | Patch::Ring(_) => match data.polygons.last_mut() {
                Some(polygon) => polygon.push(positions),
                None => data.polygons.push(vec![positions]),
            },
        }
    }
}

struct Bounds {
    min: Position,
    max: Position,
}

impl Bounds {
    fn of(ring: &[Position]) -> Self {
        let mut bounds = Self {
            min: [f64::INFINITY; 2],
            max: [f64::NEG_INFINITY; 2],
        };
        for &[x, y] in ring {
            bounds.min = [bounds.min[0].min(x), bounds.min[1].min(y)];
            bounds.max = [bounds.max[0].max(x), bounds.max[1].max(y)];
        }
        bounds
    }

    fn contains(&self, other: &Self) -> bool {
        (0..2).all(|i| self.min[i] <= other.min[i] && other.max[i] <= self.max[i])
    }

    fn area(&self) -> f64 {
        (self.max[0] - self.min[0]) * (self.max[1] - self.min[1])
    }
}

/// Un trou peut toucher son contour : on interroge plusieurs de ses côtés, et la majorité décide.
fn surrounds(contour: &[Position], hole: &[Position]) -> bool {
    const ASKED: usize = 5;
    let sides: Vec<_> = hole.windows(2).collect();
    let step = sides.len().div_ceil(ASKED).max(1);
    let (mut inside, mut asked) = (0, 0);
    for side in sides.iter().step_by(step) {
        let middle = [0, 1].map(|axis| f64::midpoint(side[0][axis], side[1][axis]));
        inside += usize::from(is_inside(contour, middle));
        asked += 1;
    }
    2 * inside > asked
}

/// Compte les côtés du contour croisés en allant vers l'est.
fn is_inside(contour: &[Position], [x, y]: Position) -> bool {
    let mut inside = false;
    for (i, a) in contour.iter().enumerate() {
        let b = contour[(i + 1) % contour.len()];
        if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            inside = !inside;
        }
    }
    inside
}

#[cfg(test)]
mod tests {
    use gisele_core::layer::GeometryKind;
    use shapefile::record::EsriShape;
    use shapefile::{Multipatch, Multipoint, NO_DATA, Polygon, PolygonZ, Polyline, ShapeWriter};
    use tempfile::TempDir;

    use super::*;

    const LAMBERT_93: &str = r#"PROJCS["RGF_1993_Lambert_93",GEOGCS["GCS_RGF_1993",DATUM["D_RGF_1993",SPHEROID["GRS_1980",6378137.0,298.257222101]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],PROJECTION["Lambert_Conformal_Conic"],PARAMETER["False_Easting",700000.0],PARAMETER["False_Northing",6600000.0],PARAMETER["Central_Meridian",3.0],PARAMETER["Standard_Parallel_1",49.0],PARAMETER["Standard_Parallel_2",44.0],PARAMETER["Latitude_Of_Origin",46.5],UNIT["Meter",1.0]]"#;

    fn write<S: EsriShape>(shapes: &[S]) -> (TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Forêt d’été.shp");
        let writer = ShapeWriter::from_path(&path).unwrap();
        writer.write_shapes(shapes).unwrap();
        (folder, path)
    }

    /// Carré dans le sens des aiguilles d'une montre : un contour. `size` négatif : un trou.
    fn square(x: f64, y: f64, size: f64) -> Vec<Point> {
        let mut ring = vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        if size < 0.0 {
            ring.reverse();
        }
        ring.into_iter()
            .map(|[dx, dy]| Point::new(x + dx * size.abs(), y + dy * size.abs()))
            .collect()
    }

    fn rings(list: Vec<Vec<Point>>) -> Polygon {
        Polygon::with_rings(list.into_iter().map(PolygonRing::from).collect())
    }

    /// Coin en bas à gauche de chaque anneau, polygone par polygone.
    fn corners(data: &VectorData) -> Vec<Vec<Position>> {
        let polygons = data.polygons.iter();
        polygons
            .map(|rings| rings.iter().map(|ring| Bounds::of(ring).min).collect())
            .collect()
    }

    #[test]
    fn reads_points_lines_and_missing_geometries() {
        let (_folder, path) = write(&[Point::new(5.4, 43.9), Point::new(f64::NAN, 1.0)]);
        let read = super::read(&path).unwrap();
        assert_eq!(read.data.points, [[5.4, 43.9]]);
        assert_eq!((read.data.features, read.crs), (2, None));

        let several = Multipoint::new(vec![Point::new(1.0, 2.0), Point::new(3.0, 4.0)]);
        let (_folder, path) = write(&[several]);
        let data = super::read(&path).unwrap().data;
        assert_eq!((data.points.len(), data.features), (2, 1));

        let part = |x: f64| vec![Point::new(x, 0.0), Point::new(x + 1.0, 1.0)];
        let (_folder, path) = write(&[Polyline::with_parts(vec![part(0.0), part(5.0)])]);
        let data = super::read(&path).unwrap().data;
        assert_eq!(
            data.lines,
            [[[0.0, 0.0], [1.0, 1.0]], [[5.0, 0.0], [6.0, 1.0]]]
        );
        assert_eq!((data.features, data.kind()), (1, Some(GeometryKind::Lines)));
    }

    #[test]
    fn heights_are_left_out() {
        let corner = |x: f64, y: f64| PointZ::new(x, y, 120.0, NO_DATA);
        let ring = vec![
            corner(0.0, 0.0),
            corner(0.0, 1.0),
            corner(1.0, 1.0),
            corner(0.0, 0.0),
        ];
        let (_folder, path) = write(&[PolygonZ::new(PolygonRing::Outer(ring))]);
        let data = super::read(&path).unwrap().data;
        assert_eq!(
            data.polygons,
            [[[[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.0, 0.0]]]]
        );
    }

    #[test]
    fn each_hole_joins_its_contour() {
        // Deux îles. La première a un lac, avec une île qui a son propre lac. Un trou touche
        // le bord. Le dernier anneau est un contour dessiné à l'envers.
        let (_folder, path) = write(&[rings(vec![
            square(3.0, 3.0, -1.0),
            square(20.0, 0.0, 10.0),
            square(21.0, 0.0, -1.0),
            square(1.0, 1.0, -8.0),
            square(0.0, 0.0, 10.0),
            square(2.0, 2.0, 5.0),
            square(50.0, 50.0, -1.0),
        ])]);
        let data = super::read(&path).unwrap().data;
        assert_eq!(
            corners(&data),
            [
                vec![[20.0, 0.0], [21.0, 0.0]],
                vec![[0.0, 0.0], [1.0, 1.0]],
                vec![[2.0, 2.0], [3.0, 3.0]],
                vec![[50.0, 50.0]],
            ]
        );
        assert_eq!(data.features, 1);
    }

    #[test]
    fn volumes_are_seen_from_above() {
        let corner = |x: f64, y: f64| PointZ::new(x, y, 3.0, NO_DATA);
        let strip = vec![
            corner(0.0, 0.0),
            corner(1.0, 0.0),
            corner(0.0, 1.0),
            corner(1.0, 1.0),
        ];
        let (_folder, path) = write(&[Multipatch::with_parts(vec![
            Patch::TriangleStrip(strip.clone()),
            Patch::TriangleFan(strip.clone()),
            Patch::OuterRing(strip.clone()),
            Patch::InnerRing(strip),
        ])]);
        let data = super::read(&path).unwrap().data;
        let counts: Vec<_> = data.polygons.iter().map(Vec::len).collect();
        assert_eq!(counts, [1, 1, 1, 1, 2]);
    }

    #[test]
    fn the_neighbours_are_optional() {
        let points = [1.0, 2.0, 3.0].map(|x| Point::new(700_000.0 + x, 6_600_000.0));
        let (_folder, path) = write(&points);
        let neighbour = |extension: &str| path.with_extension(extension);
        let read = || super::read(&path).map(|read| (read.data.points.len(), read.crs));
        assert_eq!(read(), Ok((3, None)));
        fs::write(neighbour("prj"), "un texte quelconque").unwrap();
        assert_eq!(read(), Ok((3, None)));
        fs::write(neighbour("qpj"), LAMBERT_93).unwrap();
        assert_eq!(read(), Ok((3, Some(Crs::LAMBERT_93))));
        fs::write(neighbour("prj"), format!("\u{feff}{LAMBERT_93}\r\n")).unwrap();
        fs::remove_file(neighbour("qpj")).unwrap();
        assert_eq!(read(), Ok((3, Some(Crs::LAMBERT_93))));
        // Sans index, puis avec un index abîmé.
        let index = fs::read(neighbour("shx")).unwrap();
        fs::remove_file(neighbour("shx")).unwrap();
        assert_eq!(read(), Ok((3, Some(Crs::LAMBERT_93))));
        for end in [0, 50, 104, index.len() - 1] {
            fs::write(neighbour("shx"), &index[..end]).unwrap();
            assert_eq!(
                read(),
                Ok((3, Some(Crs::LAMBERT_93))),
                "index coupé à {end}"
            );
        }
    }

    #[test]
    fn a_shared_reading_keeps_the_order() {
        let points: Vec<_> = (0..SHARE * 3 + 7)
            .map(|x| Point::new(x as f64, 0.0))
            .collect();
        let (_folder, path) = write(&points);
        let expected: Vec<_> = points.iter().map(Place::place).collect();
        assert_eq!(super::read(&path).unwrap().data.points, expected);

        // Index à l'envers : le premier objet est le dernier du fichier.
        let index = fs::read(path.with_extension("shx")).unwrap();
        let (header, records) = index.split_at(100);
        let records: Vec<_> = records.chunks(8).rev().collect();
        let backwards = [header, &records.concat()].concat();
        fs::write(path.with_extension("shx"), backwards).unwrap();
        let data = super::read(&path).unwrap().data;
        assert_eq!(data.features, expected.len());
        assert!(data.points.iter().eq(expected.iter().rev()));
    }

    #[test]
    fn deleted_features_stay_out() {
        let (_folder, path) = write(&[1.0, 2.0, 3.0].map(|x| Point::new(x, 0.0)));
        // En-tête : trois objets de quatre octets, à partir du 33e.
        let mut table = vec![0; 33];
        table[4] = 3;
        table[8] = 33;
        table[10] = 4;
        table.extend_from_slice(b" abc*def ghi");
        for (end, expected) in [
            (table.len(), vec![[1.0, 0.0], [3.0, 0.0]]),
            (34, vec![[1.0, 0.0], [2.0, 0.0], [3.0, 0.0]]),
            (10, vec![[1.0, 0.0], [2.0, 0.0], [3.0, 0.0]]),
        ] {
            fs::write(path.with_extension("dbf"), &table[..end]).unwrap();
            let data = super::read(&path).unwrap().data;
            assert_eq!(data.points, expected, "table coupée à {end}");
            assert_eq!(data.features, expected.len());
        }
    }

    #[test]
    fn a_damaged_file_is_refused() {
        let (_folder, path) = write(&[
            rings(vec![square(0.0, 0.0, 10.0)]),
            rings(vec![square(5.0, 5.0, 1.0)]),
        ]);
        let whole = fs::read(&path).unwrap();
        for end in [0, 10, 99, 101, 150, whole.len() - 1] {
            fs::write(&path, &whole[..end]).unwrap();
            assert_eq!(super::read(&path), Err(ReadError::Content), "coupé à {end}");
        }
        // Nombre de points démesuré, puis début qui n'est pas celui d'un Shapefile.
        let count = 100 + 8 + 4 + 32 + 4;
        for (at, value) in [(count, 0xff), (count + 3, 0x7f), (count + 3, 0xff), (0, 1)] {
            let mut bytes = whole.clone();
            bytes[at] = value;
            fs::write(&path, bytes).unwrap();
            assert_eq!(super::read(&path), Err(ReadError::Content), "octet {at}");
        }
        fs::write(&path, &whole[..100]).unwrap();
        fs::remove_file(path.with_extension("shx")).unwrap();
        assert!(super::read(&path).is_err());
    }

    #[test]
    fn files_dropped_with_a_shapefile_are_not_opened() {
        let kept = |names: &[&str]| -> Vec<String> {
            let paths = names
                .iter()
                .map(|name| Path::new("dossier").join(name))
                .collect();
            let kept = without_companions(paths).into_iter();
            kept.map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            kept(&[
                "routes.dbf",
                "Routes.SHP",
                "routes.shx",
                "ROUTES.PRJ",
                "routes.shp.xml",
                "routes.cpg",
                "routes.geojson",
                "ponts.dbf",
                "bourg.v2.shp",
                "bourg.v2.dbf",
            ]),
            ["Routes.SHP", "routes.geojson", "ponts.dbf", "bourg.v2.shp"]
        );
        assert_eq!(kept(&["routes.dbf"]), ["routes.dbf"]);
        let elsewhere = vec!["a/routes.shp".into(), "b/routes.dbf".into()];
        assert_eq!(without_companions(elsewhere.clone()), elsewhere);
    }
}
