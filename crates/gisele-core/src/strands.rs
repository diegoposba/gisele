//! Lignes à nommer. Des tronçons qui se suivent et portent le même texte n'en font qu'une : une rue
//! coupée à chaque carrefour n'a son nom qu'une fois.

use std::ops::Range;

use crate::camera::FixedArea;
use crate::crs::Placer;
use crate::layer::{Position, VectorData};
use crate::pick::share;

/// Lignes mesurées d'un coup.
const BATCH: usize = 256;

/// Tronçon : son rang dans [`VectorData::lines`], et s'il se parcourt depuis sa fin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Piece {
    line: u32,
    reversed: bool,
}

/// Ligne à nommer, d'un ou de plusieurs tronçons.
#[derive(Debug, Clone, PartialEq)]
pub struct Strand {
    pub area: FixedArea,
    pieces: Range<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Strands {
    list: Vec<Strand>,
    pieces: Vec<Piece>,
}

/// Ce que l'on sait d'une ligne une fois placée.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measure {
    /// Son milieu, voir `Projection::to_fixed`.
    pub middle: [u32; 2],
    /// En unités entières.
    pub length: f64,
}

/// Sommet d'une ligne sur la carte, et sa distance au début, en unités entières.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub at: [u32; 2],
    pub along: f64,
}

/// Ligne sur la carte, coupée là où elle en sort.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    pub runs: Vec<Vec<Step>>,
    pub length: f64,
}

impl Path {
    fn new(data: &VectorData, pieces: &[Piece], placer: &Placer) -> Self {
        let projection = placer.target();
        let mut path = Self::default();
        let mut run: Vec<Step> = Vec::new();
        for piece in pieces {
            let mut placed = placer.place(&data.lines[piece.line as usize]);
            if piece.reversed {
                placed.reverse();
            }
            for placed in placed {
                let Some(placed) = placed.filter(|placed| placed.is_visible()) else {
                    path.close(&mut run);
                    continue;
                };
                let at = projection.to_fixed(placed.world);
                if let Some(last) = run.last() {
                    // Le début d'un tronçon est la fin du précédent.
                    if last.at == at {
                        continue;
                    }
                    let away = [0, 1].map(|k| f64::from(at[k]) - f64::from(last.at[k]));
                    path.length += away[0].hypot(away[1]);
                }
                let along = path.length;
                run.push(Step { at, along });
            }
        }
        path.close(&mut run);
        path
    }

    fn close(&mut self, run: &mut Vec<Step>) {
        if run.len() > 1 {
            self.runs.push(std::mem::take(run));
        }
        run.clear();
    }

    /// Lieu à cette distance du début.
    fn at(&self, along: f64) -> Option<[u32; 2]> {
        let run =
            (self.runs.iter()).find(|run| run.last().is_some_and(|end| end.along >= along))?;
        let next = run.partition_point(|step| step.along < along).max(1);
        let (a, b) = (run.get(next - 1)?, run.get(next)?);
        let part = ((along - a.along) / (b.along - a.along)).clamp(0.0, 1.0);
        Some([0, 1].map(|k| {
            let (from, to) = (f64::from(a.at[k]), f64::from(b.at[k]));
            (from + part * (to - from)).round() as u32
        }))
    }

    fn area(&self) -> Option<FixedArea> {
        let mut places = self.runs.iter().flatten().map(|step| step.at);
        let first = FixedArea::point(places.next()?);
        Some(places.fold(first, |area, at| FixedArea {
            min: [0, 1].map(|k| area.min[k].min(at[k])),
            max: [0, 1].map(|k| area.max[k].max(at[k])),
        }))
    }
}

impl Strands {
    /// `lines` : rang de chaque tronçon à nommer, et de son texte. Donne aussi la mesure de chaque
    /// ligne ; celles que la carte ne montre pas sont laissées de côté.
    pub fn new(data: &VectorData, lines: &[(u32, u32)], placer: &Placer) -> (Self, Vec<Measure>) {
        let (pieces, ends) = chain(data, lines);
        let starts = [0].into_iter().chain(ends.iter().copied());
        let ranges: Vec<Range<u32>> = starts.zip(&ends).map(|(from, to)| from..*to).collect();
        let batches: Vec<_> = ranges.chunks(BATCH).collect();
        let measured = share(&batches, |batch| {
            let measure = |range: &Range<u32>| {
                let own = &pieces[range.start as usize..range.end as usize];
                let path = Path::new(data, own, placer);
                let middle = path.at(path.length / 2.0)?;
                let measure = Measure {
                    middle,
                    length: path.length,
                };
                let strand = Strand {
                    area: path.area()?,
                    pieces: range.clone(),
                };
                Some((strand, measure))
            };
            batch.iter().filter_map(measure).collect()
        });
        let (list, measures) = measured.into_iter().unzip();
        (Self { list, pieces }, measures)
    }

    pub fn get(&self, rank: u32) -> &Strand {
        &self.list[rank as usize]
    }

    /// Tronçons d'une ligne : leurs rangs dans [`VectorData::lines`].
    pub fn lines(&self, rank: u32) -> impl Iterator<Item = u32> {
        self.pieces(rank).iter().map(|piece| piece.line)
    }

    fn pieces(&self, rank: u32) -> &[Piece] {
        let Range { start, end } = self.get(rank).pieces;
        &self.pieces[start as usize..end as usize]
    }

    pub fn path(&self, rank: u32, data: &VectorData, placer: &Placer) -> Path {
        Path::new(data, self.pieces(rank), placer)
    }
}

/// Met bout à bout les tronçons de même texte qui se touchent. Là où il y en a plus de deux, on ne
/// sait pas lesquels se suivent : rien n'est réuni. Donne les tronçons ligne après ligne, et où
/// finit chacune.
fn chain(data: &VectorData, lines: &[(u32, u32)]) -> (Vec<Piece>, Vec<u32>) {
    // Chaque tronçon a deux bouts : 2 × son rang dans `lines`, et le suivant.
    let bits = |at: &Position| at.map(|value| (value + 0.0).to_bits());
    let mut ends: Vec<(u32, [u64; 2], u32)> = Vec::with_capacity(2 * lines.len());
    for (rank, (line, text)) in (0..).zip(lines) {
        if let [first, .., last] = &data.lines[*line as usize][..] {
            ends.push((*text, bits(first), 2 * rank));
            ends.push((*text, bits(last), 2 * rank + 1));
        }
    }
    ends.sort_unstable();
    const ALONE: u32 = u32::MAX;
    let mut links = vec![ALONE; 2 * lines.len()];
    for touching in ends.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
        if let [(.., a), (.., b)] = touching
            && a / 2 != b / 2
        {
            links[*a as usize] = *b;
            links[*b as usize] = *a;
        }
    }
    let mut seen = vec![false; lines.len()];
    let (mut pieces, mut finished) = (Vec::with_capacity(lines.len()), Vec::new());
    for rank in 0..lines.len() as u32 {
        if seen[rank as usize] {
            continue;
        }
        // Un bout de la ligne, en remontant. Une boucle commence n'importe où.
        let mut start = 2 * rank;
        while links[start as usize] != ALONE {
            start = links[start as usize] ^ 1;
            if start == 2 * rank {
                break;
            }
        }
        let mut next = start;
        while next != ALONE && !seen[next as usize / 2] {
            seen[next as usize / 2] = true;
            pieces.push(Piece {
                line: lines[next as usize / 2].0,
                reversed: next % 2 == 1,
            });
            next = links[(next ^ 1) as usize];
        }
        finished.push(pieces.len() as u32);
    }
    (pieces, finished)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crs::Crs;
    use crate::projection::Projection;

    fn strands(lines: &[&[Position]], texts: &[u32]) -> (Strands, Vec<Measure>, VectorData) {
        let data = VectorData {
            lines: lines.iter().map(|line| line.to_vec()).collect(),
            ..VectorData::default()
        };
        let all: Vec<(u32, u32)> = (0..).zip(texts.iter().copied()).collect();
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        let (strands, measures) = Strands::new(&data, &all, &placer);
        (strands, measures, data)
    }

    fn lines(strands: &Strands) -> Vec<Vec<u32>> {
        let ranks = 0..strands.list.len() as u32;
        ranks.map(|rank| strands.lines(rank).collect()).collect()
    }

    /// Un degré au bord de l'équateur, en unités entières.
    const DEGREE: f64 = 4_294_967_296.0 / 360.0;

    #[test]
    fn pieces_of_a_street_become_one_line() {
        // La deuxième est tracée dans l'autre sens, la troisième porte un autre nom.
        let (strands, measures, data) = strands(
            &[
                &[[1.0, 0.0], [2.0, 0.0]],
                &[[1.0, 0.0], [0.0, 0.0]],
                &[[2.0, 0.0], [3.0, 0.0]],
                &[[2.0, 0.0], [2.0, 2.0]],
            ],
            &[5, 5, 5, 6],
        );
        assert_eq!(lines(&strands), [vec![1, 0, 2], vec![3]]);
        assert!((measures[0].length / DEGREE - 3.0).abs() < 1e-6);
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        let path = strands.path(0, &data, &placer);
        assert_eq!(path.runs.len(), 1);
        let along: Vec<f64> = path.runs[0]
            .iter()
            .map(|step| step.along / DEGREE)
            .collect();
        for (at, expected) in along.iter().zip([0.0, 1.0, 2.0, 3.0]) {
            assert!((at - expected).abs() < 1e-6, "{along:?}");
        }
        // Son milieu est à un degré et demi du début.
        let middle = f64::from(measures[0].middle[0]) / DEGREE - 180.0;
        assert!((middle - 1.5).abs() < 1e-6, "{middle}");
    }

    #[test]
    fn a_crossing_of_the_same_name_joins_nothing() {
        let (strands, ..) = strands(
            &[
                &[[0.0, 0.0], [1.0, 0.0]],
                &[[1.0, 0.0], [2.0, 0.0]],
                &[[1.0, 0.0], [1.0, 1.0]],
            ],
            &[1, 1, 1],
        );
        assert_eq!(lines(&strands), [[0], [1], [2]]);
    }

    #[test]
    fn a_loop_ends_where_it_starts() {
        let corner = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
        let (strands, measures, _) = strands(
            &[
                &[corner[0], corner[1]],
                &[corner[1], corner[2]],
                &[corner[2], corner[0]],
                // Fermée à elle seule.
                &[[5.0, 0.0], [6.0, 0.0], [6.0, 1.0], [5.0, 0.0]],
                &[[7.0, 0.0]],
            ],
            &[1, 1, 1, 1, 1],
        );
        assert_eq!(
            lines(&strands).len(),
            2,
            "un seul point ne fait pas une ligne"
        );
        assert_eq!(lines(&strands)[0].len(), 3);
        let round = 2.0 + 2f64.sqrt();
        for measure in measures {
            assert!((measure.length / DEGREE - round).abs() < 1e-3);
        }
    }

    #[test]
    fn a_line_stops_at_the_edge_of_the_map() {
        // Le pôle n'est pas sur une carte Web Mercator.
        let (strands, measures, data) = strands(
            &[&[
                [0.0, 0.0],
                [0.0, 60.0],
                [0.0, 89.0],
                [1.0, 60.0],
                [1.0, 0.0],
            ]],
            &[1],
        );
        let placer = Placer::new(Crs::WGS_84, Projection::WebMercator);
        let path = strands.path(0, &data, &placer);
        assert_eq!(path.runs.len(), 2);
        assert_eq!(path.length, measures[0].length);
    }
}
