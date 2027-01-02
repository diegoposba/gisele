//! Texte le long d'une ligne : où il peut se mettre, et la place de chacune de ses lettres.
//!
//! La ligne est adoucie sous le texte, sans quoi les lettres danseraient sur les méandres d'une
//! rivière. Le même calcul sert à choisir sa place, puis à le dessiner à chaque image : il suit la
//! ligne quand la carte bouge, tourne ou s'incline.

use gisele_core::camera::Sight;
use gisele_core::strands::Path;

use crate::letters::{Letter, Line, REACH_SHARE};

/// Cadre à l'écran : gauche, haut, droite, bas.
pub type Frame = [f32; 4];

/// Entre deux points de la ligne adoucie, puis étendue du lissage, par rapport à la taille du texte.
const STEP: f64 = 0.4;
const SOFTNESS: f64 = 0.8;
/// Ce que la ligne garde au-delà du texte, de chaque côté, par rapport à sa largeur : de quoi
/// zoomer un peu avant le prochain choix.
const TAIL: f64 = 0.5;
/// Moitié de la plus petite largeur sur laquelle une lettre prend sa direction.
const LEAST_HALF: f32 = 0.2;
/// En deçà, une ligne est presque verticale : le texte garde son sens plutôt que de basculer.
const UPRIGHT: f64 = 0.1;

/// Point d'une ligne.
#[derive(Debug, Clone, Copy)]
pub struct Spot {
    pub screen: [f64; 2],
    /// En unités entières, voir `Projection::to_fixed`.
    ground: [f64; 2],
    /// Distance depuis le premier point visible, en pixels.
    pub far: f64,
    /// Distance depuis le début de la ligne, en unités entières.
    pub along: f64,
}

fn mix(a: [f64; 2], b: [f64; 2], part: f64) -> [f64; 2] {
    [0, 1].map(|k| a[k] + part * (b[k] - a[k]))
}

/// Parties d'une ligne qui passent dans un cadre de l'écran.
pub fn visible(path: &Path, sight: &Sight, copy: i32, frame: Frame) -> Vec<Vec<Spot>> {
    let frame = frame.map(f64::from);
    let mut runs: Vec<Vec<Spot>> = Vec::new();
    for steps in &path.runs {
        let mut run: Vec<Spot> = Vec::new();
        for pair in steps.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let mut first = true;
            let mut end = 0.0;
            sight.stretch([a.at, b.at], copy, frame, |part, screen| {
                end = part;
                let far = match run.last() {
                    // Le début de ce trait est la fin du précédent.
                    Some(_) if first && part == 0.0 => {
                        first = false;
                        return;
                    }
                    Some(_) if first => {
                        runs.push(std::mem::take(&mut run));
                        0.0
                    }
                    Some(last) => {
                        let away = [0, 1].map(|k| screen[k] - last.screen[k]);
                        last.far + away[0].hypot(away[1])
                    }
                    None => 0.0,
                };
                first = false;
                run.push(Spot {
                    screen,
                    ground: mix(a.at.map(f64::from), b.at.map(f64::from), part),
                    far,
                    along: a.along + part * (b.along - a.along),
                });
            });
            if end < 1.0 && !run.is_empty() {
                runs.push(std::mem::take(&mut run));
            }
        }
        if !run.is_empty() {
            runs.push(run);
        }
    }
    runs.retain(|run| run.len() > 1);
    runs
}

/// Point d'une ligne, d'après une des distances qu'elle retient.
fn find(run: &[Spot], at: f64, distance: impl Fn(&Spot) -> f64) -> Spot {
    let next = run.partition_point(|spot| distance(spot) < at);
    let next = next.clamp(1, run.len() - 1);
    let (a, b) = (&run[next - 1], &run[next]);
    let length = distance(b) - distance(a);
    let part = if length > 0.0 {
        ((at - distance(a)) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Spot {
        screen: mix(a.screen, b.screen, part),
        ground: mix(a.ground, b.ground, part),
        far: a.far + part * (b.far - a.far),
        along: a.along + part * (b.along - a.along),
    }
}

/// À cette distance depuis le début de la ligne.
pub fn at_ground(run: &[Spot], along: f64) -> Spot {
    find(run, along, |spot| spot.along)
}

/// À cette distance depuis le premier point visible.
pub fn at_screen(run: &[Spot], far: f64) -> Spot {
    find(run, far, |spot| spot.far)
}

/// Ligne sous un texte.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    /// Rang de la ligne, et place du milieu du texte entre ses deux bouts, de 0 à 1.
    pub strand: u32,
    pub part: f32,
    /// Ses points, adoucis, voir `Projection::to_fixed`, et le rang de celui sous le milieu du
    /// texte.
    points: Vec<[u32; 2]>,
    middle: usize,
    /// Le texte la parcourt depuis sa fin.
    pub reversed: bool,
    /// De la ligne au milieu du texte, en pixels : vers le bas si c'est positif.
    pub shift: f32,
}

/// Ce que doit savoir un texte pour se poser.
#[derive(Debug, Clone, Copy)]
pub struct Manner {
    /// En pixels.
    pub size: f32,
    pub shift: f32,
    /// Il suit la courbe.
    pub curved: bool,
}

/// Place d'une lettre : le milieu de son dessin en largeur et du texte en hauteur, puis le cosinus
/// et le sinus de son angle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stance {
    pub at: [f32; 2],
    pub turn: [f32; 2],
}

/// Texte posé.
#[derive(Debug, Clone)]
pub struct Laid {
    pub stances: Vec<Stance>,
    pub reversed: bool,
    /// Plus grand angle entre deux lettres qui se suivent, puis entre deux lettres du texte, en
    /// radians.
    bend: f32,
    sweep: f32,
    /// Plus grande distance entre la ligne et un texte droit, par rapport à sa taille.
    stray: f32,
}

impl Laid {
    /// Il se lit sans effort.
    pub fn is_gentle(&self) -> bool {
        self.bend < 0.2 && self.sweep < 0.8 && self.stray < 0.5
    }

    /// Il se lit encore. `slack` : un peu plus de tolérance, pour un texte déjà en place.
    pub fn is_legible(&self, slack: bool) -> bool {
        let most = if slack { 1.15 } else { 1.0 };
        self.bend < 0.5 * most && self.sweep < 2.1 * most && self.stray < 2.0 * most
    }
}

/// Largeur du dessin d'une lettre, sans ce qui l'entoure dans l'atlas.
fn ink(letter: &Letter) -> f32 {
    (letter.size[0] - 2.0 * REACH_SHARE).max(0.0)
}

impl Track {
    /// Adoucit une ligne autour d'un texte de cette largeur, dont le milieu est à `far` pixels du
    /// premier point visible. Donne aussi ses points à l'écran.
    pub fn new(run: &[Spot], far: f64, width: f32, size: f32) -> (Self, Vec<[f64; 2]>) {
        let size = f64::from(size);
        let step = (size * STEP).max(1.0);
        let wanted = f64::from(width) * (0.5 + TAIL) + 3.0 * size;
        let end = run.last().map_or(0.0, |spot| spot.far);
        // Autant de points qu'il en tient de chaque côté.
        let count = |room: f64| (wanted.min(room.max(0.0)) / step) as usize;
        let (before, after) = (count(far), count(end - far));
        let spots: Vec<Spot> = (0..=before + after)
            .map(|rank| at_screen(run, far + (rank as f64 - before as f64) * step))
            .collect();
        let reach = (2.0 * SOFTNESS * size / step).ceil() as usize;
        let weight = |away: usize| (-0.5 * (away as f64 * step / (SOFTNESS * size)).powi(2)).exp();
        let weights: Vec<f64> = (0..=reach).map(weight).collect();
        let soften = |rank: usize| {
            // Autant d'un côté que de l'autre : les bouts restent à leur place.
            let reach = reach.min(rank).min(spots.len() - 1 - rank);
            let mut total = 0.0;
            let mut sum = [[0.0; 2]; 2];
            for (other, spot) in (rank - reach..).zip(&spots[rank - reach..=rank + reach]) {
                let weight = weights[other.abs_diff(rank)];
                total += weight;
                for (sum, place) in sum.iter_mut().zip([spot.screen, spot.ground]) {
                    let parts = sum.iter_mut().zip(place);
                    parts.for_each(|(sum, value)| *sum += weight * value);
                }
            }
            sum.map(|sum| sum.map(|value| value / total))
        };
        let soft: Vec<_> = (0..spots.len()).map(soften).collect();
        let track = Self {
            strand: 0,
            part: 0.0,
            points: soft
                .iter()
                .map(|[_, ground]| ground.map(|v| v.round() as u32))
                .collect(),
            middle: before,
            reversed: false,
            shift: 0.0,
        };
        (track, soft.into_iter().map(|[screen, _]| screen).collect())
    }

    /// Lieu sous le milieu du texte.
    pub fn at(&self) -> [u32; 2] {
        self.points[self.middle]
    }

    /// Ses points à l'écran. `None` : elle passe derrière l'observateur.
    pub fn screen(&self, sight: &Sight, copy: i32) -> Option<Vec<[f64; 2]>> {
        self.points
            .iter()
            .map(|at| sight.place(*at, copy))
            .collect()
    }

    /// Pose un texte sur ses points à l'écran. `before` : le sens qu'il avait.
    pub fn lay(
        &self,
        points: &[[f64; 2]],
        line: &Line,
        manner: Manner,
        before: Option<bool>,
    ) -> Option<Laid> {
        let Manner {
            size,
            shift,
            curved,
        } = manner;
        let half = f64::from(line.width * size) / 2.0;
        // De gauche à droite ; presque verticale, de bas en haut.
        let ends = Walk::new(points.to_vec(), self.middle)?.ends(half);
        let [across, down] = [0, 1].map(|k| ends[1][k] - ends[0][k]);
        let length = across.hypot(down).max(1e-9);
        let reversed = match before {
            _ if across.abs() > UPRIGHT * length => across < 0.0,
            Some(before) => before,
            None => down > 0.0,
        };
        let mut points = points.to_vec();
        let mut middle = self.middle;
        if reversed {
            points.reverse();
            middle = points.len() - 1 - middle;
        }
        if shift != 0.0 {
            points = beside(&points, f64::from(shift));
        }
        let walk = Walk::new(points, middle)?;
        let ends = walk.ends(half);
        let (straight, _) = direction(ends[0], ends[1]);
        let center = walk.at(0.0);
        let mut laid = Laid {
            stances: Vec::with_capacity(line.letters.len()),
            reversed,
            bend: 0.0,
            sweep: 0.0,
            stray: 0.0,
        };
        let (mut angle, mut least, mut most) = (0.0f64, 0.0f64, 0.0f64);
        let mut last: Option<[f64; 2]> = None;
        // Du côté où se met le texte, et jusqu'où la ligne y avance sous un texte droit.
        let aside = [-straight[1], straight[0]].map(|v| v * f64::from(shift.signum()));
        let mut bulge = 0.0f64;
        for (letter, at) in &line.letters {
            let from_start = at[0] + letter.from[0] + letter.size[0] / 2.0;
            let far = f64::from((from_start - line.width / 2.0) * size);
            let on_line = walk.at(far);
            let (place, turn) = if curved {
                let half = f64::from((ink(letter) / 2.0).max(LEAST_HALF) * size);
                (
                    on_line,
                    direction(walk.at(far - half), walk.at(far + half)).0,
                )
            } else {
                let place = [0, 1].map(|k| center[k] + far * straight[k]);
                let stray = [0, 1].map(|k| on_line[k] - place[k]);
                laid.stray = laid.stray.max(stray[0].hypot(stray[1]) as f32 / size);
                bulge = bulge.max(stray[0] * aside[0] + stray[1] * aside[1]);
                (place, straight)
            };
            if let Some(last) = last {
                let bend = (last[0] * turn[1] - last[1] * turn[0])
                    .atan2(last[0] * turn[0] + last[1] * turn[1]);
                angle += bend;
                (least, most) = (least.min(angle), most.max(angle));
                laid.bend = laid.bend.max(bend.abs() as f32);
            }
            last = Some(turn);
            laid.stances.push(Stance {
                at: place.map(|v| v as f32),
                turn: turn.map(|v| v as f32),
            });
        }
        laid.sweep = (most - least) as f32;
        if shift != 0.0 {
            for stance in &mut laid.stances {
                for (at, aside) in stance.at.iter_mut().zip(aside) {
                    *at += (bulge * aside) as f32;
                }
            }
        }
        Some(laid)
    }
}

/// Direction d'un trait, et sa longueur.
fn direction(a: [f64; 2], b: [f64; 2]) -> ([f64; 2], f64) {
    let along = [0, 1].map(|k| b[k] - a[k]);
    let length = along[0].hypot(along[1]);
    if length > 0.0 {
        (along.map(|v| v / length), length)
    } else {
        ([1.0, 0.0], 0.0)
    }
}

/// La même ligne, à côté : à droite de son sens, donc en dessous quand elle va vers la droite.
fn beside(points: &[[f64; 2]], shift: f64) -> Vec<[f64; 2]> {
    (0..points.len())
        .map(|rank| {
            let (before, after) = (rank.saturating_sub(1), (rank + 1).min(points.len() - 1));
            let ([x, y], _) = direction(points[before], points[after]);
            [points[rank][0] - y * shift, points[rank][1] + x * shift]
        })
        .collect()
}

/// Ligne parcourue depuis son milieu.
struct Walk {
    points: Vec<[f64; 2]>,
    far: Vec<f64>,
}

impl Walk {
    fn new(points: Vec<[f64; 2]>, middle: usize) -> Option<Self> {
        if points.len() < 2 {
            return None;
        }
        let mut far = vec![0.0; points.len()];
        for rank in 1..points.len() {
            far[rank] = far[rank - 1] + direction(points[rank - 1], points[rank]).1;
        }
        let start = far[middle];
        far.iter_mut().for_each(|far| *far -= start);
        Some(Self { points, far })
    }

    /// Point à cette distance du milieu. Au-delà d'un bout, la ligne continue tout droit.
    fn at(&self, far: f64) -> [f64; 2] {
        let next = self.far.partition_point(|own| *own < far);
        let next = next.clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[next - 1], self.points[next]);
        let length = self.far[next] - self.far[next - 1];
        if length == 0.0 {
            return a;
        }
        mix(a, b, (far - self.far[next - 1]) / length)
    }

    fn ends(&self, half: f64) -> [[f64; 2]; 2] {
        [-half, half].map(|far| self.at(far))
    }
}

/// Cadre droit autour d'une lettre tournée. `tall` : moitié de sa hauteur, `around` : ce qui reste
/// libre autour d'elle, en pixels.
pub fn frame(letter: &Letter, stance: &Stance, size: f32, tall: f32, around: f32) -> Frame {
    let wide = ink(letter) / 2.0 * size;
    let [cos, sin] = stance.turn.map(f32::abs);
    let half = [
        cos * wide + sin * tall + around,
        sin * wide + cos * tall + around,
    ];
    let [x, y] = stance.at;
    [x - half[0], y - half[1], x + half[0], y + half[1]]
}
