//! How well a list of 13C signals fits the shifts of a known compound.
//!
//! Ported from `ailsa/dereplication/matcher.py` (AILSA, MIT licence, <https://github.com/steinbeck/ailsa>); the numbers and
//! the order must stay the same as there. Every signal takes the nearest shift that is still free and within the
//! tolerance, in the order of rising shift. The score rewards signals that found a shift and shifts that found a signal;
//! it orders the results and is not a probability.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use ts_rs::TS;

/// A 13C signal of the unknown compound.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[ts(rename = "LookupSignal")]
pub struct Signal {
    /// ppm
    pub shift: f64,
    /// Attached hydrogens, if known.
    #[serde(default)]
    pub hydrogens: Option<u8>,
}

/// How far a signal may lie from a shift to count as the same.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tolerance {
    /// 0.8 ppm below 80 ppm, 1.0 below 100, 1.2 below 160, 1.5 from there on.
    Usual,
    /// The same everywhere, in ppm.
    Fixed(f64),
}

impl Tolerance {
    pub fn at(self, shift: f64) -> f64 {
        match self {
            Self::Fixed(ppm) => ppm,
            Self::Usual if shift < 80.0 => 0.8,
            Self::Usual if shift < 100.0 => 1.0,
            Self::Usual if shift < 160.0 => 1.2,
            Self::Usual => 1.5,
        }
    }
}

/// The signals in the order in which they choose, and whether hydrogens are compared.
#[derive(Debug, Clone)]
pub struct Observed {
    pub signals: Vec<Signal>,
    pub tolerance: Tolerance,
    /// At least one signal states its hydrogens.
    pub hydrogens: bool,
}

impl Observed {
    pub fn new(signals: &[Signal], tolerance: Tolerance) -> Self {
        let mut signals = signals.to_vec();
        signals.sort_by(|a, b| a.shift.partial_cmp(&b.shift).unwrap_or(Ordering::Equal));
        let hydrogens = signals.iter().any(|s| s.hydrogens.is_some());
        Self { signals, tolerance, hydrogens }
    }
}

/// How a compound compares.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// From 0 to 1.
    pub score: f64,
    /// Mean absolute deviation of the pairs; infinite without any.
    pub mean: f64,
    pub pairs: usize,
}

/// Working space, so that a million comparisons do not allocate.
#[derive(Debug, Default)]
pub struct Pairs {
    /// For each signal the position of its shift.
    pub of_signal: Vec<Option<usize>>,
    taken: Vec<bool>,
}

/// Compares the signals with the shifts of one compound.
///
/// With the same formula, `carbons` is the number of its carbon atoms: fewer signals then mean that some coincide, and
/// shifts that are missing weigh less. That is how AILSA counts, which always asks for a formula. Without a formula there
/// is no such excuse, and large molecules with something near every signal would come first. `None` therefore lets every
/// shift count; `known` then holds the [`distinct`] ones.
pub fn compare(observed: &Observed, known: &[Signal], carbons: Option<u32>, pairs: &mut Pairs) -> Fit {
    pairs.of_signal.clear();
    pairs.taken.clear();
    pairs.taken.resize(known.len(), false);
    let mut sum = Sum::default();
    let (mut found, mut same_hydrogens) = (0_usize, 0_usize);
    for signal in &observed.signals {
        let tolerance = observed.tolerance.at(signal.shift);
        let mut best: Option<(usize, f64)> = None;
        for (i, (k, taken)) in known.iter().zip(&pairs.taken).enumerate() {
            let deviation = (signal.shift - k.shift).abs();
            if !taken && deviation <= tolerance && best.is_none_or(|(_, least)| deviation < least) {
                best = Some((i, deviation));
            }
        }
        pairs.of_signal.push(best.map(|(i, _)| i));
        let Some((i, deviation)) = best else { continue };
        if let Some(taken) = pairs.taken.get_mut(i) {
            *taken = true;
        }
        found += 1;
        sum.add(deviation);
        if signal.hydrogens.is_some() && signal.hydrogens == known.get(i).and_then(|k| k.hydrogens) {
            same_hydrogens += 1;
        }
    }
    let hydrogens = observed.hydrogens.then_some(same_hydrogens);
    Fit {
        score: score(found, observed.signals.len(), known.len(), carbons, hydrogens),
        mean: if found == 0 { f64::INFINITY } else { sum.total() / real(found) },
        pairs: found,
    }
}

/// Positions of the shifts that differ from all before them: equivalent carbon atoms give one signal.
pub fn distinct(known: &[Signal]) -> Vec<usize> {
    (0..known.len()).filter(|i| known.get(*i).is_some_and(|k| !known.iter().take(*i).any(|o| o == k))).collect()
}

/// No compound with this number of distinct shifts can score higher, if no formula is given.
pub fn highest_score(observed: &Observed, known: usize) -> f64 {
    let signals = observed.signals.len();
    score(signals.min(known), signals, known, None, None)
}

fn real(n: usize) -> f64 {
    // Numbers of carbon atoms are far below the limit of exact integers.
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

fn score(found: usize, signals: usize, known: usize, carbons: Option<u32>, same_hydrogens: Option<usize>) -> f64 {
    if signals == 0 || known == 0 {
        return 0.0;
    }
    let (found, signals) = (real(found), real(signals));
    // Fewer signals than carbons is normal, because signals coincide; missing shifts then weigh less.
    let overlap = carbons.filter(|c| *c > 0).map_or(1.0, |c| f64::min(1.0, signals / f64::from(c)));
    let expected = real(known) * overlap;
    let of_known = if expected > 0.0 { f64::min(1.0, found / expected) } else { 0.0 };
    let mut score = (found / signals * of_known).sqrt();
    if let Some(same) = same_hydrogens
        && found > 0.0
    {
        score *= 0.8 + 0.2 * (real(same) / found);
    }
    score
}

/// Best first: higher score, then smaller mean deviation.
pub fn order(a: &Fit, b: &Fit) -> Ordering {
    b.score
        .partial_cmp(&a.score)
        .unwrap_or(Ordering::Equal)
        .then(a.mean.partial_cmp(&b.mean).unwrap_or(Ordering::Equal))
}

/// Score and mean deviation agree: the shifts do not separate the two compounds.
pub fn same(a: &Fit, b: &Fit) -> bool {
    let close = |x: f64, y: f64| x == y || (x - y).abs() <= 1e-9;
    close(a.score, b.score) && close(a.mean, b.mean)
}

/// Neumaier's compensated sum, which Python uses for `sum()` since 3.12. Plain addition would order some near ties
/// differently.
#[derive(Debug, Default)]
struct Sum {
    total: f64,
    lost: f64,
}

impl Sum {
    fn add(&mut self, x: f64) {
        let next = self.total + x;
        self.lost += if self.total.abs() >= x.abs() { (self.total - next) + x } else { (x - next) + self.total };
        self.total = next;
    }

    fn total(&self) -> f64 {
        self.total + self.lost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signals(shifts: &[f64]) -> Vec<Signal> {
        shifts.iter().map(|s| Signal { shift: *s, hydrogens: None }).collect()
    }

    fn fit(observed: &[f64], known: &[f64], carbons: impl Into<Option<u32>>) -> Fit {
        compare(
            &Observed::new(&signals(observed), Tolerance::Usual),
            &signals(known),
            carbons.into(),
            &mut Pairs::default(),
        )
    }

    #[test]
    fn a_signal_takes_the_nearest_free_shift() {
        let observed = Observed::new(&signals(&[20.5, 20.1]), Tolerance::Usual);
        let mut pairs = Pairs::default();
        let f = compare(&observed, &signals(&[20.6, 20.4]), Some(2), &mut pairs);
        // 20.1 chooses first and takes 20.4, although 20.5 is as near to it.
        assert_eq!(pairs.of_signal, [Some(1), Some(0)]);
        assert_eq!(f.pairs, 2);
        assert!((f.mean - 0.2).abs() < 1e-12);
        assert!((f.score - 1.0).abs() < 1e-12);
    }

    #[test]
    fn the_tolerance_depends_on_the_region() {
        for (shift, allowed) in [(20.0, 0.8), (90.0, 1.0), (128.0, 1.2), (199.0, 1.5)] {
            assert_eq!(fit(&[shift], &[shift + allowed - 0.01], 1).pairs, 1, "{shift}");
            assert_eq!(fit(&[shift], &[shift + allowed + 0.01], 1).pairs, 0, "{shift}");
        }
    }

    #[test]
    fn coinciding_signals_are_not_held_against_a_compound() {
        // Benzene: one signal, six shifts.
        assert!((fit(&[128.4], &[128.4; 6], 6).score - 1.0).abs() < 1e-12);
        // One of two signals fits one of two shifts: root of 1/2 · 1/2.
        assert!((fit(&[20.0, 50.0], &[20.0, 70.0], 2).score - 0.5).abs() < 1e-12);
        assert!(fit(&[20.0], &[70.0], 1).mean.is_infinite());
        assert!((fit(&[20.0], &[], 1).score).abs() < 1e-12);
    }

    #[test]
    fn without_a_formula_size_is_no_excuse() {
        let small = [20.0, 50.0, 128.0];
        let large: Vec<f64> = (0..200).map(f64::from).collect();
        // With the carbon count of the large one, its many shifts would not be held against it.
        assert!((fit(&small, &large, 200).score - 1.0).abs() < 1e-12);
        assert!(fit(&small, &large, None).score < 0.2);
        assert!((fit(&small, &small, None).score - 1.0).abs() < 1e-12);
        assert_eq!(distinct(&signals(&[20.0, 50.0, 20.0, 50.1])), [0, 1, 3]);
    }

    #[test]
    fn sums_are_those_of_python() {
        // Python 3.12 and later: sum([0.1] * 10) == 1.0; adding one after another gives 0.9999999999999999.
        let mut sum = Sum::default();
        for _ in 0..10 {
            sum.add(0.1);
        }
        assert_eq!(sum.total().to_bits(), 1.0_f64.to_bits());
    }

    #[test]
    fn different_hydrogens_cost_up_to_a_fifth() {
        let observed = Observed::new(&[Signal { shift: 20.0, hydrogens: Some(3) }], Tolerance::Usual);
        let known = |h| [Signal { shift: 20.0, hydrogens: h }];
        let score = |h| compare(&observed, &known(h), Some(1), &mut Pairs::default()).score;
        assert!((score(Some(3)) - 1.0).abs() < 1e-12);
        assert!((score(Some(2)) - 0.8).abs() < 1e-12);
        assert!((score(None) - 0.8).abs() < 1e-12);
    }
}
