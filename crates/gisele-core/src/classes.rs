//! Classes d'une choroplèthe : où couper une suite de nombres.
//!
//! Une limite appartient à la classe qui la précède : une valeur va dans la première classe dont la
//! limite n'est pas dépassée.

/// Écarts-types montrés de part et d'autre de la moyenne. Au-delà, tout va dans la dernière classe.
const SPREAD: f64 = 3.0;

/// Façon de placer les limites.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cut {
    /// Autant d'entités dans chaque classe.
    Quantiles(usize),
    /// Des classes de même étendue.
    Equal(usize),
    /// Les classes les plus homogènes possible.
    Jenks(usize),
    /// Depuis la moyenne, un pas après l'autre. `step` : en écarts-types.
    Deviation { step: f64 },
    /// De part et d'autre de la moyenne, à `by` écarts-types. À zéro, elle est la seule limite.
    Around { by: f64 },
}

/// Nombres d'une couche, rangés, chacun écrit une seule fois.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spread {
    values: Vec<f64>,
    /// Entités dont la valeur ne dépasse pas chacune.
    until: Vec<usize>,
    mean: f64,
    deviation: f64,
}

impl Spread {
    /// Ce qui n'est pas un nombre est laissé de côté.
    pub fn new(numbers: impl Iterator<Item = f64>) -> Self {
        // Zéro s'écrit de deux façons : on n'en garde qu'une.
        let mut all: Vec<f64> = numbers.filter(|v| v.is_finite()).map(|v| v + 0.0).collect();
        all.sort_unstable_by(f64::total_cmp);
        let count = all.len() as f64;
        let mean = all.iter().map(|v| v / count).sum::<f64>();
        let variance = all.iter().map(|v| (v - mean).powi(2) / count).sum::<f64>();
        let (mut values, mut until) = (Vec::new(), Vec::new());
        for (rank, value) in all.into_iter().enumerate() {
            if values.last() == Some(&value) {
                *until.last_mut().expect("autant de rangs que de valeurs") = rank + 1;
            } else {
                values.push(value);
                until.push(rank + 1);
            }
        }
        Self {
            values,
            until,
            mean,
            deviation: variance.sqrt(),
        }
    }

    /// Plus petite et plus grande valeur. `None` : il n'y a aucun nombre.
    pub fn range(&self) -> Option<[f64; 2]> {
        Some([*self.values.first()?, *self.values.last()?])
    }

    pub fn mean(&self) -> f64 {
        self.mean
    }

    /// Nombre d'entités.
    pub fn count(&self) -> usize {
        self.until.last().copied().unwrap_or_default()
    }

    /// Valeur de l'entité de ce rang, de la plus petite à la plus grande.
    fn nth(&self, rank: usize) -> f64 {
        self.values[self.until.partition_point(|until| *until <= rank)]
    }

    /// Limites entre les classes, par ordre croissant : une de moins que de classes. Il peut y en
    /// avoir moins que demandé : deux valeurs égales restent ensemble.
    pub fn cut(&self, cut: Cut) -> Vec<f64> {
        let Some([min, max]) = self.range() else {
            return Vec::new();
        };
        let mut limits: Vec<f64> = match cut {
            Cut::Quantiles(classes) => {
                let last = (self.count() - 1) as f64;
                let place = |rank: usize| rank as f64 / classes as f64 * last;
                // Entre deux entités, la limite se place en proportion.
                let between = |place: f64| {
                    let low = self.nth(place as usize);
                    let high = self.nth(place.ceil() as usize);
                    low + (high - low) * place.fract()
                };
                (1..classes).map(|rank| between(place(rank))).collect()
            }
            Cut::Equal(classes) => {
                let step = (max - min) / classes as f64;
                (1..classes).map(|rank| min + step * rank as f64).collect()
            }
            Cut::Jenks(classes) => self.jenks(classes),
            Cut::Deviation { step } => {
                let most = (SPREAD / step) as i32;
                let steps = (-most..=most).map(|rank| f64::from(rank) * step);
                steps.map(|by| self.mean + by * self.deviation).collect()
            }
            Cut::Around { by } => {
                let away = by * self.deviation;
                vec![self.mean - away, self.mean + away]
            }
        };
        limits.retain(|limit| (min..max).contains(limit));
        if let Cut::Quantiles(_) = cut {
            // Deux limites entre les mêmes entités ne feraient qu'une classe vide.
            limits.dedup_by_key(|limit| self.values.partition_point(|value| *value <= *limit));
        }
        limits.dedup();
        limits
    }

    /// Coupe là où la somme des carrés des écarts à la moyenne de chaque classe est la plus petite
    /// (W. D. Fisher, « On Grouping for Maximum Homogeneity », 1958). Le résultat est exact, sans
    /// tirage au sort : chaque classe de plus se place d'après les précédentes, et sa première
    /// valeur ne recule jamais quand la dernière avance, ce qui évite de tout essayer.
    fn jenks(&self, classes: usize) -> Vec<f64> {
        let count = self.values.len();
        let classes = classes.min(count);
        let cost = Cost::new(self);
        let mut best: Vec<f64> = (0..count).map(|last| cost.of(0, last)).collect();
        let mut starts = Vec::new();
        for class in 1..classes {
            let mut next = vec![0.0; count];
            let mut start = vec![0; count];
            let range = [class, count - 1];
            place(
                &cost,
                &best,
                &mut next,
                &mut start,
                range,
                [class, count - 1],
            );
            best = next;
            starts.push(start);
        }
        // De la dernière classe à la première, chacune dit où finit celle d'avant.
        let mut last = count - 1;
        let mut limits: Vec<f64> = (starts.iter().rev())
            .map(|start| {
                last = start[last] - 1;
                self.values[last]
            })
            .collect();
        limits.reverse();
        limits
    }

    /// Nombre d'entités dans chacun des `bins` intervalles égaux entre les deux extrêmes.
    pub fn histogram(&self, bins: usize) -> Vec<usize> {
        let mut counts = vec![0; bins];
        let Some([min, max]) = self.range() else {
            return counts;
        };
        let mut before = 0;
        for (value, until) in self.values.iter().zip(&self.until) {
            let place = if max > min {
                ((value - min) / (max - min) * bins as f64) as usize
            } else {
                bins / 2
            };
            counts[place.min(bins - 1)] += until - before;
            before = *until;
        }
        counts
    }
}

/// Somme des carrés des écarts à la moyenne d'une suite de valeurs, sans la reparcourir.
struct Cost {
    /// Sommes depuis la première valeur : entités, valeurs, carrés.
    sums: Vec<[f64; 3]>,
}

impl Cost {
    fn new(spread: &Spread) -> Self {
        let mut sums = Vec::with_capacity(spread.values.len() + 1);
        let mut sum = [0.0; 3];
        let mut before = 0;
        sums.push(sum);
        for (value, until) in spread.values.iter().zip(&spread.until) {
            let weight = (until - before) as f64;
            before = *until;
            // Autour de la moyenne, les nombres restent petits, et leurs carrés précis.
            let value = value - spread.mean;
            let more = [weight, weight * value, weight * value * value];
            sum = std::array::from_fn(|i| sum[i] + more[i]);
            sums.push(sum);
        }
        Self { sums }
    }

    /// De la valeur `first` à la valeur `last`, comprises.
    fn of(&self, first: usize, last: usize) -> f64 {
        let (from, to) = (self.sums[first], self.sums[last + 1]);
        let [weight, sum, squares]: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
        (squares - sum * sum / weight).max(0.0)
    }
}

/// Ajoute une classe. Pour chaque dernière valeur de `lasts`, cherche dans `firsts` où elle
/// commence. `best` : le meilleur total avec une classe de moins.
fn place(
    cost: &Cost,
    best: &[f64],
    next: &mut [f64],
    start: &mut [usize],
    lasts: [usize; 2],
    firsts: [usize; 2],
) {
    let last = lasts[0].midpoint(lasts[1]);
    let total = |first: usize| best[first - 1] + cost.of(first, last);
    let mut found = firsts[0];
    let mut least = total(found);
    for first in firsts[0] + 1..=firsts[1].min(last) {
        let total = total(first);
        if total < least {
            (found, least) = (first, total);
        }
    }
    (next[last], start[last]) = (least, found);
    if lasts[0] < last {
        let (lasts, firsts) = ([lasts[0], last - 1], [firsts[0], found]);
        place(cost, best, next, start, lasts, firsts);
    }
    if last < lasts[1] {
        let (lasts, firsts) = ([last + 1, lasts[1]], [found, firsts[1]]);
        place(cost, best, next, start, lasts, firsts);
    }
}

/// Rang de la classe d'une valeur.
pub fn class_of(value: f64, limits: &[f64]) -> usize {
    limits.partition_point(|limit| *limit < value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spread(values: &[f64]) -> Spread {
        Spread::new(values.iter().copied())
    }

    /// Suite sans régularité, toujours la même.
    fn scattered(count: usize, most: u64) -> Vec<f64> {
        let mut seed = 7u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % most
        };
        (0..count)
            .map(|_| (next() * next() % most) as f64 / 10.0)
            .collect()
    }

    /// Les mêmes classes, en essayant tous les découpages.
    fn tried(values: &[f64], classes: usize) -> f64 {
        fn least(values: &[f64], classes: usize) -> f64 {
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            let whole = values.iter().map(|v| (v - mean).powi(2)).sum();
            if classes == 1 {
                return whole;
            }
            (1..values.len())
                .map(|cut| least(&values[..cut], 1) + least(&values[cut..], classes - 1))
                .fold(whole, f64::min)
        }
        let mut values = values.to_vec();
        values.sort_by(f64::total_cmp);
        least(&values, classes)
    }

    fn scatter(values: &[f64], limits: &[f64]) -> f64 {
        let mut classes = vec![Vec::new(); limits.len() + 1];
        values
            .iter()
            .for_each(|v| classes[class_of(*v, limits)].push(*v));
        let own = |class: &Vec<f64>| {
            let mean = class.iter().sum::<f64>() / class.len() as f64;
            class.iter().map(|v| (v - mean).powi(2)).sum::<f64>()
        };
        classes.iter().map(own).sum()
    }

    /// Limites calculées avec R 4.5 (`classInt`), et avec QGIS 3.40 pour les deux premières.
    #[test]
    fn agrees_with_r() {
        let values = (1..=200).map(|i| ((2.0 * f64::from(i).sin() + 2.0).exp() * 100.0).round());
        let spread = Spread::new(values.map(|v| v / 100.0));
        let references = [
            (Cut::Quantiles(3), vec![2.71, 19.83]),
            (Cut::Quantiles(5), vec![1.484, 3.964, 14.012, 37.224]),
            (
                Cut::Quantiles(8),
                vec![1.1675, 1.8, 3.475, 7.46, 15.985, 30.49, 46.60875],
            ),
            (Cut::Equal(5), vec![11.718, 22.436, 33.154, 43.872]),
            (Cut::Jenks(3), vec![12.7, 34.74]),
            (Cut::Jenks(5), vec![7.26, 18.83, 32.02, 44.86]),
            (
                Cut::Jenks(8),
                vec![4.37, 10.33, 17.12, 24.98, 32.79, 41.27, 48.95],
            ),
            (
                Cut::Deviation { step: 1.0 },
                vec![16.89595, 35.185_527_526, 53.475_105_053],
            ),
        ];
        for (cut, expected) in references {
            let limits = spread.cut(cut);
            let near = |(a, b): (&f64, &f64)| (a - b).abs() < 1e-6;
            let same = limits.len() == expected.len() && limits.iter().zip(&expected).all(near);
            assert!(same, "{cut:?} : {limits:?} au lieu de {expected:?}");
        }
    }

    #[test]
    fn jenks_finds_the_best_classes_of_all() {
        for (count, most) in [(12, 90), (15, 1000), (18, 40)] {
            let values = scattered(count, most);
            for classes in 2..=5 {
                let limits = spread(&values).cut(Cut::Jenks(classes));
                let (own, best) = (scatter(&values, &limits), tried(&values, classes));
                assert!(
                    (own - best).abs() < 1e-6,
                    "{values:?} : {own} au lieu de {best}"
                );
            }
        }
    }

    #[test]
    fn equal_values_stay_together() {
        let values = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 5.0, 9.0];
        let limits = spread(&values).cut(Cut::Quantiles(5));
        assert_eq!(
            limits.len(),
            2,
            "trois limites tombent sur zéro : {limits:?}"
        );
        assert_eq!(class_of(0.0, &limits), 0);
        assert_eq!(class_of(-0.0, &limits), 0);
        assert_eq!(spread(&values).cut(Cut::Jenks(20)), [0.0, 1.0, 2.0, 5.0]);
        for cut in [
            Cut::Quantiles(5),
            Cut::Equal(5),
            Cut::Jenks(5),
            Cut::Deviation { step: 0.5 },
            Cut::Around { by: 0.5 },
        ] {
            assert!(
                spread(&[4.0; 6]).cut(cut).is_empty(),
                "une seule classe : {cut:?}"
            );
            assert!(spread(&[]).cut(cut).is_empty(), "aucune valeur : {cut:?}");
        }
    }

    #[test]
    fn a_class_can_surround_the_mean() {
        // Moyenne 5, écart-type 2.
        let spread = spread(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]);
        assert_eq!(spread.cut(Cut::Around { by: 1.0 }), [3.0, 7.0]);
        assert_eq!(spread.cut(Cut::Around { by: 0.5 }), [4.0, 6.0]);
        assert_eq!(spread.cut(Cut::Around { by: 0.0 }), [5.0]);
        assert_eq!(spread.cut(Cut::Around { by: 1.6 }), [8.2], "rien dessous");
    }

    #[test]
    fn a_limit_belongs_to_the_class_below() {
        let limits = [2.0, 4.0];
        assert_eq!(
            [1.0, 2.0, 2.1, 4.0, 90.0].map(|v| class_of(v, &limits)),
            [0, 0, 1, 1, 2]
        );
    }

    #[test]
    fn far_values_do_not_add_classes_without_end() {
        let mut values = vec![1.0; 500];
        values.push(1e6);
        let limits = spread(&values).cut(Cut::Deviation { step: 0.5 });
        assert!(limits.len() <= 13, "{limits:?}");
    }

    #[test]
    fn the_histogram_counts_everyone_once() {
        let spread = spread(&[0.0, 0.5, 0.5, 9.9, 10.0, f64::NAN]);
        assert_eq!(spread.histogram(10), [3, 0, 0, 0, 0, 0, 0, 0, 0, 2]);
        assert_eq!(spread.count(), 5);
    }
}
