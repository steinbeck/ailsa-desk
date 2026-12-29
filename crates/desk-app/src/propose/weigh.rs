//! Weighing the evidence: how many carbons a signal stands for and how many hydrogens they carry.
//!
//! Each signal has ten possible readings: foreign to the substance, or one, two or three carbons with 0 to 3 hydrogens each. Every
//! spectrum makes some readings more likely than others. The formula and the integrals tie the signals together: carbons and
//! hydrogens have to add up, and the protons in a stretch of the 1H spectrum have to fill its area. The readings are weighed against
//! each other by passing messages between signals, stretches and formula until they agree (belief propagation).
//!
//! The numbers that say how reliable a kind of evidence is were set by looking at measured cases, see `docs/dev/proposals.md`. The
//! frequencies of hydrogens and hybridisations at a shift come from `carbon_kinds.json`.
//!
//! The result is used for one purpose only: to leave open what is not practically certain. It is never shown as a number.

use super::evidence::{Evidence, Member, Signal, Stretch};
use case_engine::formula::Formula;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Carbons and hydrogens on each of them.
pub const READINGS: [(u8, u8); 10] = [(0, 0), (1, 0), (1, 1), (1, 2), (1, 3), (2, 0), (2, 1), (2, 2), (2, 3), (3, 3)];
type Weights = [f64; READINGS.len()];

#[derive(Deserialize)]
struct Kinds {
    first: f64,
    step: f64,
    without_nitrogen: Vec<[f64; 12]>,
    with_nitrogen: Vec<[f64; 12]>,
    with_nitrogen_and_sulfur: Vec<[f64; 12]>,
}

static KINDS: LazyLock<Option<Kinds>> = LazyLock::new(|| serde_json::from_str(include_str!("carbon_kinds.json")).ok());

/// Shares of hydrogens (first index) and of sp, sp2, sp3 (second) among carbons at a shift.
pub fn kinds_at(ppm: f64, formula: &Formula) -> [[f64; 3]; 4] {
    let mut share = [[1.0 / 12.0; 3]; 4];
    let Some(k) = KINDS.as_ref() else { return share };
    let nitrogen = formula.count("N") > 0;
    let table = match (nitrogen, formula.count("S") > 0) {
        (false, _) => &k.without_nitrogen,
        (true, false) => &k.with_nitrogen,
        (true, true) => &k.with_nitrogen_and_sulfur,
    };
    // Between the middles of two bins their mean counts; a few carbons are added everywhere, because rare is not impossible.
    let place = (ppm - k.first) / k.step - 0.5;
    let low = place.floor();
    let part = place - low;
    let row = |i: f64| (i >= 0.0).then(|| table.get(i as usize)).flatten();
    let all = |r: &[f64; 12]| r.iter().sum::<f64>().max(1.0);
    let mut sum = 0.0;
    for (h, of_h) in share.iter_mut().enumerate() {
        for (y, value) in of_h.iter_mut().enumerate() {
            let at = |r: Option<&[f64; 12]>| r.map_or(0.0, |r| r[3 * h + y] / all(r));
            *value = at(row(low)) * (1.0 - part) + at(row(low + 1.0)) * part + 0.0005;
            sum += *value;
        }
    }
    share.iter_mut().flatten().for_each(|v| *v /= sum);
    share
}

fn bell(x: f64, sigma: f64) -> f64 {
    -0.5 * (x / sigma).powi(2) - sigma.ln()
}

/// Usual logarithmic height of a carbon with hydrogen and how much lower one without is.
struct Heights {
    carrying: f64,
    bare: f64,
    /// Middle and spread of lines that are not of the substance, where there are enough of them to tell.
    foreign: Option<(f64, f64)>,
}

fn heights(e: &Evidence, carbons: u32) -> Option<Heights> {
    let carries = |s: &Signal| {
        s.dept135.is_some_and(|v| v.abs() > 0.2)
            || s.cross.first().is_some_and(|c| c.doubt.is_none() && c.height.abs() > 0.2)
    };
    let log = |s: &Signal| (s.height > 0.0).then(|| s.height.ln());
    // only as many as the formula has carbons, the strongest: the rest is not of the substance
    let mut strongest: Vec<&Signal> = e.signals.iter().collect();
    strongest.sort_by(|a, b| b.height.total_cmp(&a.height));
    let mut rest: Vec<f64> =
        strongest.split_off(strongest.len().min(carbons as usize)).into_iter().filter_map(log).collect();
    rest.sort_by(f64::total_cmp);
    let foreign = (rest.len() >= 5).then(|| {
        let at = |part: f64| rest[((rest.len() - 1) as f64 * part) as usize];
        (at(0.5), ((at(0.84) - at(0.16)) / 2.0).max(0.7))
    });
    let mut with: Vec<f64> = strongest.iter().filter(|s| carries(s)).filter_map(|s| log(s)).collect();
    let mut without: Vec<f64> = strongest.iter().filter(|s| !carries(s)).filter_map(|s| log(s)).collect();
    with.sort_by(f64::total_cmp);
    without.sort_by(|a, b| b.total_cmp(a));
    if with.len() < 3 {
        let mut all: Vec<f64> = e.signals.iter().filter_map(log).collect();
        all.sort_by(|a, b| b.total_cmp(a));
        all.truncate(carbons as usize);
        let upper = all.get(all.len() / 4).copied()?;
        return Some(Heights { carrying: upper, bare: upper - 0.9, foreign });
    }
    let carrying = with[with.len() / 2];
    let bare = without.get(without.len() / 2).map_or(carrying - 0.9, |b| b.clamp(carrying - 2.0, carrying));
    Some(Heights { carrying, bare, foreign })
}

/// Logarithmic weight of each reading from everything seen of the signal itself.
fn alone(s: &Signal, e: &Evidence, formula: &Formula, heights: Option<&Heights>, crowd: f64) -> Weights {
    let kinds = kinds_at(s.ppm - e.axis_error, formula);
    let mut w = [0.0; READINGS.len()];
    for (value, &(n, h)) in w.iter_mut().zip(&READINGS) {
        let foreign = n == 0;
        let hi = usize::from(h);
        *value = if foreign {
            crowd.ln()
        } else {
            let of_h: f64 = kinds[hi].iter().sum();
            // equivalent carbons: ring CH beside a mirror plane, methyl groups at one carbon, rarely others
            let several = match (n, h) {
                (1, _) => 1.0,
                (2, 1) if (100.0..140.0).contains(&s.ppm) => 0.30,
                (2, 3) if s.ppm < 35.0 => 0.10,
                (2, 3) => 0.06,
                (2, _) => 0.03,
                _ if (20.0..35.0).contains(&s.ppm) => 0.03,
                _ => 0.002,
            };
            (1.0 - crowd).ln() + of_h.ln() + f64::ln(several)
        };
        // a small line close beside a large one is its shoulder or an impurity alike
        let beside = |t: &Signal| (t.ppm - s.ppm).abs() < 0.15 && t.height > 3.0 * s.height.abs();
        if foreign && e.signals.iter().any(beside) {
            *value += 6f64.ln();
        }
        if s.unseen {
            *value += f64::ln(if foreign { 0.7 } else { 0.3 });
        } else if s.height <= 0.0 && s.apt.is_none() {
            // a negative line in an ordinary 13C spectrum is an artefact
            *value += if foreign { 0.0 } else { -12.0 };
        }
        if let Some(q) = heights
            && s.height > 0.0
        {
            let y = s.height.ln();
            *value += if foreign {
                match q.foreign {
                    Some((middle, spread)) => bell(y - middle, spread).max(-9.0),
                    None => bell(y - (q.carrying - 3.0), 1.3).max(-5.0),
                }
            } else if h == 0 {
                bell(y - q.bare - f64::from(n).ln(), 0.65).max(-7.0)
            } else {
                bell(y - q.carrying - f64::from(n).ln(), 0.5).max(-7.0)
            };
        }
        if let Some(v) = s.dept135 {
            *value += dept_weight(v, foreign, h).ln();
        }
        if let Some(v) = s.dept90 {
            // the pulse is never exactly 90 degrees, so CH3 and CH2 leave remainders
            let size = v.abs();
            *value += f64::ln(match (foreign, h) {
                (true, _) => 0.5,
                (_, 1) => {
                    if size > 0.4 {
                        0.9
                    } else if size > 0.1 {
                        0.08
                    } else {
                        0.02
                    }
                }
                _ => {
                    if size > 0.4 {
                        0.03
                    } else if size > 0.1 {
                        0.17
                    } else {
                        0.8
                    }
                }
            });
        }
        if let Some(up) = s.apt {
            // which way CH points depends on who processed the spectrum; read here as in the literature
            *value += f64::ln(match (foreign, h) {
                (true, _) => 0.5,
                (_, 0 | 2) => {
                    if up > 0.0 {
                        0.985
                    } else {
                        0.015
                    }
                }
                _ => {
                    if up < 0.0 {
                        0.985
                    } else {
                        0.015
                    }
                }
            });
        }
        if s.in_hsqc {
            *value += cross_weight(s, e, foreign, h);
        }
        if let Some(first) = s.cross.first().filter(|c| c.doubt.is_none())
            && !foreign
            && !usual_proton(h, s.ppm - e.axis_error, first.at[1])
        {
            *value += 0.05f64.ln();
        }
        // The two protons of a CH2 rarely differ by more than one ppm.
        if h == 2
            && let [a, b, ..] = s.cross.as_slice()
            && a.doubt.is_none()
            && b.doubt.is_none()
            && b.height.abs() > 0.4 * a.height.abs()
            && (a.at[1] - b.at[1]).abs() > 1.0
        {
            *value += 0.05f64.ln();
        }
    }
    w
}

fn cross_weight(s: &Signal, e: &Evidence, foreign: bool, h: u8) -> f64 {
    // A carbon with hydrogen shows no cross-peak if it is broad, under the solvent, or if the spectrum is too weak.
    let missed = 0.008 + 0.12 * (-e.hsqc_snr / 40.0).exp();
    // What is much weaker than usual is a remainder of something else.
    let seen = s.cross.first().filter(|c| c.height.abs() > 0.05);
    let Some(first) = seen else {
        // A cross-peak within reach went to a neighbour but may be of this carbon: nothing is known then, except by the sign.
        if let Some(near) = s.shared.first().filter(|_| !foreign) {
            let fits = !e.edited || h == 0 || (near.height > 0.0) != (h == 2);
            return f64::ln(if fits { 0.5 } else { 0.1 });
        }
        return f64::ln(match (foreign, h) {
            (true, _) => 0.85,
            (_, 0) => 0.97,
            _ => missed,
        });
    };
    let size = first.height.abs();
    // How much the presence of this peak says: little if it may be an artefact or that of a neighbour.
    let clear = first.doubt.is_none() && size > 0.1;
    let mut weight = f64::ln(match (clear, foreign, h) {
        (true, true, _) => 0.15,
        (true, _, 0) => {
            if first.rival {
                0.12
            } else if size > 0.3 {
                0.006
            } else {
                0.03
            }
        }
        (true, _, _) => 0.95,
        (false, true, _) => 0.4,
        (false, _, 0) => 0.4,
        // a true cross-peak is rarely the one with a doubt
        (false, _, _) => 0.03 + missed,
    });
    if foreign || h == 0 || !clear {
        return weight;
    }
    if e.edited {
        let right = (h == 2) == (first.height < 0.0);
        let sure = if first.rival || size < 0.25 { 0.9 } else { 0.985 };
        weight += f64::ln(if right { sure } else { 1.0 - sure });
    }
    // two different shifts: a CH2 beside a stereocentre
    let second = s.cross.get(1).filter(|c| c.doubt.is_none() && (c.height > 0.0) == (first.height > 0.0));
    if let Some(second) = second {
        let alike = second.height.abs() / size;
        weight += f64::ln(match h {
            2 => 0.5,
            _ => {
                if first.rival || second.rival || alike < 0.3 {
                    0.15
                } else {
                    0.03
                }
            }
        });
    } else {
        weight += f64::ln(if h == 2 { 0.5 } else { 0.9 });
    }
    // typical shifts of a methyl group's protons
    let at = first.at[1];
    if h == 3 && !(0.3..4.4).contains(&at) {
        weight -= 5.0;
    }
    weight
}

/// How likely a line of this height (relative to the usual one, 0: nothing) is in a DEPT-135.
fn dept_weight(v: f64, foreign: bool, h: u8) -> f64 {
    // A small remainder of a carbon without hydrogen is common, a weak line of one with hydrogen less so.
    let (trace, weak) = (v.abs() < 0.05, v.abs() < 0.15);
    let up = v > 0.0;
    if v == 0.0 {
        return if foreign {
            0.8
        } else if h == 0 {
            0.96
        } else {
            0.012
        };
    }
    if foreign {
        return 0.1;
    }
    match (h, trace, weak) {
        (0, true, _) => 0.030,
        (0, _, true) => 0.012,
        (0, _, _) => 0.002,
        _ if up == (h == 2) => 0.003,
        (_, true, _) => 0.006,
        (_, _, true) => 0.04,
        _ => 0.94,
    }
}

/// Hydrogens a reading puts into a stretch, with the probability of each number.
/// Whether a proton at this shift is usual for a carbon with so many hydrogens: =CH2 between 4.4 and 6.6 ppm, CH3 below 4.6, CH2 of a
/// saturated carbon below 6.3.
fn usual_proton(h: u8, carbon: f64, proton: f64) -> bool {
    match h {
        3 => proton < 4.6,
        2 if carbon > 100.0 => (4.4..6.6).contains(&proton),
        2 => proton < 6.3,
        _ => true,
    }
}

fn contribution(m: &Member, reading: (u8, u8)) -> [(usize, f64); 2] {
    let (n, h) = (usize::from(reading.0), usize::from(reading.1));
    if m.maybe {
        return [(n * h, 0.7), (0, 0.3)];
    }
    if n == 2 && h != 2 && m.of == 2 {
        // two different carbons that happen to have the same shift, each with its own proton signal, or two equivalent ones
        return [(h * usize::from(m.shifts), 0.6), (if m.main { n * h } else { 0 }, 0.4)];
    }
    if h == 2 && n > 0 {
        return if m.of == 2 {
            [(n * usize::from(m.shifts), 1.0), (0, 0.0)]
        } else {
            // the second proton may lie elsewhere, hidden from the HSQC
            [(2 * n, 0.85), (n, 0.15)]
        };
    }
    [(if m.main { n * h } else { 0 }, 1.0), (0, 0.0)]
}

/// Weight of an area if the carbons account for `count` hydrogens.
fn fill(area: f64, count: usize) -> f64 {
    let c = count as f64;
    let sigma = 0.15 + 0.07 * c + 0.03 * area;
    let rest = area - c;
    let near = (-0.5 * (rest / sigma).powi(2)).exp() / (sigma * 2.507);
    // more than expected: hydroxyl groups, water, impurities; less only by a bad baseline or slow relaxation
    let above = if rest > 0.0 { 0.12 * (-rest / 2.0).exp() / 2.0 } else { 0.0 };
    0.86 * near + above + 0.002
}

const MOST_H: usize = 48;

fn normalise(w: &mut Weights) -> f64 {
    let sum: f64 = w.iter().sum();
    if sum > 0.0 && sum.is_finite() {
        w.iter_mut().for_each(|v| *v /= sum);
        sum
    } else {
        *w = [1.0 / READINGS.len() as f64; READINGS.len()];
        1e-300
    }
}

/// Messages of a stretch to its members, given theirs. Returns also the logarithm of its own weight.
fn stretch_messages(stretch: &Stretch, scale: f64, from: &[Weights]) -> (Vec<Weights>, f64) {
    let n = stretch.members.len();
    let spread = |i: usize| -> Vec<f64> {
        let mut v = vec![0.0; MOST_H];
        for (reading, w) in READINGS.iter().zip(&from[i]) {
            for (count, p) in contribution(&stretch.members[i], *reading) {
                if p > 0.0 && count < MOST_H {
                    v[count] += w * p;
                }
            }
        }
        v
    };
    let each: Vec<Vec<f64>> = (0..n).map(spread).collect();
    let join = |a: &[f64], b: &[f64]| -> Vec<f64> {
        let mut out = vec![0.0; MOST_H];
        for (i, x) in a.iter().enumerate().filter(|(_, x)| **x > 0.0) {
            for (j, y) in b.iter().enumerate().take(MOST_H - i).filter(|(_, y)| **y > 0.0) {
                out[i + j] += x * y;
            }
        }
        out
    };
    let mut start = vec![0.0; MOST_H];
    start[0] = 1.0;
    let mut before = vec![start.clone()];
    for i in 0..n {
        before.push(join(&before[i], &each[i]));
    }
    let mut after = vec![start; n + 1];
    for i in (0..n).rev() {
        after[i] = join(&after[i + 1], &each[i]);
    }
    let fits: Vec<f64> = (0..MOST_H).map(|c| fill(stretch.area * scale, c)).collect();
    let whole: f64 = before[n].iter().zip(&fits).map(|(p, f)| p * f).sum();
    let messages = (0..n)
        .map(|i| {
            let rest = join(&before[i], &after[i + 1]);
            let mut m = [0.0; READINGS.len()];
            for (value, reading) in m.iter_mut().zip(&READINGS) {
                for (count, p) in contribution(&stretch.members[i], *reading) {
                    if p > 0.0 {
                        *value += p * (0..MOST_H - count.min(MOST_H)).map(|c| rest[c] * fits[c + count]).sum::<f64>();
                    }
                }
            }
            normalise(&mut m);
            m
        })
        .collect();
    (messages, whole.max(1e-300).ln())
}

/// Messages of the formula: carbons and hydrogens have to add up, some of them unseen. Also how well they do, as a logarithm.
fn formula_messages(formula: &Formula, from: &[Weights]) -> (Vec<Weights>, f64) {
    let (carbons, hydrogens) = (formula.count("C") as usize, formula.count("H") as usize);
    let (rows, columns) = (carbons + 1, hydrogens + 1);
    let mobile = (formula.count("O") + 2 * formula.count("N") + formula.count("S")) as usize;
    // Hydrogens on O, N and S: each one a little less likely than one fewer.
    let exchangeable = |e: usize| if e <= mobile { 0.85f64.powi(e as i32) } else { 0.0 };
    // Carbons without a signal, mostly those without hydrogen.
    let bare = [0.70, 0.16, 0.09, 0.05];
    let mut hidden = vec![vec![0.0; columns]; rows];
    hidden[0][0] = 1.0;
    for m in 1..rows {
        for h in 0..columns {
            hidden[m][h] = (0..4.min(h + 1)).map(|k| hidden[m - 1][h - k] * bare[k] * 0.30).sum();
        }
    }
    let mut target = vec![vec![0.0; columns]; rows];
    for (c, row) in target.iter_mut().enumerate() {
        for (h, value) in row.iter_mut().enumerate() {
            let (missing, left) = (carbons - c, hydrogens - h);
            *value = (0..=left).map(|k| hidden[missing][k] * exchangeable(left - k)).sum::<f64>();
        }
    }
    let size = rows * columns;
    let add = |a: &[f64], w: &Weights| -> Vec<f64> {
        let mut out = vec![0.0; size];
        for (reading, p) in READINGS.iter().zip(w).filter(|(_, p)| **p > 1e-12) {
            let (dc, dh) = (usize::from(reading.0), usize::from(reading.0 * reading.1));
            for c in 0..rows.saturating_sub(dc) {
                for h in 0..columns.saturating_sub(dh) {
                    out[(c + dc) * columns + h + dh] += p * a[c * columns + h];
                }
            }
        }
        out
    };
    let n = from.len();
    let mut start = vec![0.0; size];
    start[0] = 1.0;
    let mut before = vec![start];
    for w in from {
        let next = before.last().map(|b| add(b, w)).unwrap_or_default();
        before.push(next);
    }
    // From the other end: what is left to reach from a sum of the first ones.
    let mut reach: Vec<f64> = target.into_iter().flatten().collect();
    let fit: f64 = before.last().map_or(0.0, |all| all.iter().zip(&reach).map(|(a, b)| a * b).sum());
    let mut messages = vec![[0.0; READINGS.len()]; n];
    for i in (0..n).rev() {
        let mut next = vec![0.0; size];
        for (k, (reading, p)) in READINGS.iter().zip(&from[i]).enumerate() {
            let (dc, dh) = (usize::from(reading.0), usize::from(reading.0 * reading.1));
            let mut sum = 0.0;
            for c in 0..rows.saturating_sub(dc) {
                for h in 0..columns.saturating_sub(dh) {
                    let value = reach[(c + dc) * columns + h + dh];
                    sum += before[i][c * columns + h] * value;
                    next[c * columns + h] += p * value;
                }
            }
            messages[i][k] = sum;
        }
        let most = next.iter().copied().fold(0.0, f64::max).max(1e-300);
        next.iter_mut().for_each(|v| *v /= most);
        reach = next;
        normalise(&mut messages[i]);
    }
    (messages, fit.max(1e-300).ln())
}

/// Probability of each reading of each signal.
#[derive(Debug, Clone, Serialize)]
pub struct Weighed {
    pub readings: Vec<Weights>,
    /// Factor from the first guess of the areas to hydrogens.
    pub scale: f64,
    pub turned: Turned,
}

impl Weighed {
    pub fn foreign(&self, i: usize) -> f64 {
        self.readings.get(i).map_or(0.0, |r| r[0])
    }

    /// Probability of a number of carbons, given that the signal is of the substance.
    pub fn carbons(&self, i: usize, n: u8) -> f64 {
        self.given(i, |r| r.0 == n)
    }

    /// Probability of a number of hydrogens, given that the signal is of the substance.
    pub fn hydrogens(&self, i: usize, h: u8) -> f64 {
        self.given(i, |r| r.1 == h)
    }

    /// Probability of a number of hydrogens per carbon, given that the signal stands for several carbons.
    pub fn hydrogens_of_several(&self, i: usize, h: u8) -> f64 {
        self.given(i, |r| r.0 >= 2 && r.1 == h) / self.given(i, |r| r.0 >= 2).max(1e-12)
    }

    fn given(&self, i: usize, is: impl Fn((u8, u8)) -> bool) -> f64 {
        let Some(r) = self.readings.get(i) else { return 0.0 };
        let sum = |f: &dyn Fn((u8, u8)) -> bool| {
            READINGS.iter().zip(r).filter(|(k, _)| k.0 > 0 && f(**k)).map(|(_, p)| p).sum::<f64>()
        };
        sum(&is) / sum(&|_| true).max(1e-12)
    }
}

/// Which way CH points in a DEPT-135, an APT and an edited HSQC depends on who phased the spectrum. Turned over as a whole, the
/// signs may agree much better with the shifts; then they are read that way.
fn upright(e: &Evidence, formula: &Formula, crowd: f64) -> (Evidence, Turned) {
    let has = |f: &dyn Fn(&Signal) -> bool| e.signals.iter().any(f);
    let choices = |present: bool| if present { vec![false, true] } else { vec![false] };
    let mut best: Option<(f64, Evidence, Turned)> = None;
    // What is called a DEPT-90 may be a DEPT-45 or a spoilt one, which shows everything.
    let shown = |s: &Signal| s.dept90.is_some_and(|v| v.abs() > 0.4);
    let in_both = e.signals.iter().filter(|s| shown(s) && s.dept135.is_some_and(|v| v.abs() > 0.4));
    let signs: Vec<bool> = in_both.filter_map(|s| s.dept135).map(|v| v > 0.0).collect();
    let up = signs.iter().filter(|u| **u).count();
    // CH alone means one sign in the DEPT-135
    let few = up.min(signs.len() - up);
    let everything = few >= 2 && few * 5 > signs.len();
    let e = &Evidence {
        signals: e.signals.iter().map(|s| Signal { dept90: s.dept90.filter(|_| !everything), ..s.clone() }).collect(),
        ..e.clone()
    };
    for dept in choices(has(&|s| s.dept135.is_some_and(|v| v != 0.0))) {
        for apt in choices(has(&|s| s.apt.is_some())) {
            // with signs as they are, turned over, or without meaning: a spectrum that is not edited has negative side lobes
            let signs: &[Option<bool>] = match (e.edited, e.edited_for_sure) {
                (false, _) => &[Some(false)],
                (true, true) => &[Some(false), Some(true)],
                (true, false) => &[Some(false), Some(true), None],
            };
            for hsqc in signs.iter().copied() {
                let mut turned = e.clone();
                for s in &mut turned.signals {
                    s.dept135 = s.dept135.map(|v| if dept { -v } else { v });
                    s.apt = s.apt.map(|v| if apt { -v } else { v });
                    s.cross.iter_mut().filter(|_| hsqc == Some(true)).for_each(|c| c.height = -c.height);
                }
                let mut sum = 0.0;
                if e.edited && hsqc.is_none() {
                    turned.edited = false;
                    let first: Vec<bool> = e
                        .signals
                        .iter()
                        .filter_map(|s| s.cross.first())
                        .filter(|c| c.doubt.is_none() && c.height.abs() > 0.2)
                        .map(|c| c.height > 0.0)
                        .collect();
                    let up = first.iter().filter(|u| **u).count();
                    let (most, few) = (up.max(first.len() - up) as f64, up.min(first.len() - up) as f64);
                    sum += most * 0.95f64.ln() + few * 0.05f64.ln();
                }
                let hsqc = hsqc == Some(true);
                for (flag, usual) in [(dept, 0.1f64), (hsqc, 0.25), (apt, 0.5)] {
                    sum += f64::ln(if flag { usual } else { 1.0 - usual });
                }
                for s in &turned.signals {
                    let w = alone(s, &turned, formula, None, crowd);
                    let most = w.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                    sum += most + w.iter().map(|v| (v - most).exp()).sum::<f64>().ln();
                }
                if best.as_ref().is_none_or(|b| sum > b.0) {
                    best = Some((sum, turned, Turned { dept, apt, hsqc }));
                }
            }
        }
    }
    best.map_or_else(|| (e.clone(), Turned::default()), |(_, e, t)| (e, t))
}

/// Spectra read with all signs turned over.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Turned {
    pub dept: bool,
    pub apt: bool,
    pub hsqc: bool,
}

/// Returns the evidence as it was read, with the signs turned over where that is right, and the weights.
pub fn weigh(e: &Evidence, formula: &Formula) -> (Evidence, Weighed) {
    let n = e.signals.len();
    let carbons = formula.count("C");
    let surplus = (n as f64 - f64::from(carbons)).max(0.0) / n.max(1) as f64;
    let crowd = (0.04 + surplus).min(0.9);
    let (read, turned) = upright(e, formula, crowd);
    let e = &read;
    let heights = heights(e, carbons);
    let own: Vec<Weights> = e
        .signals
        .iter()
        .map(|s| {
            let w = alone(s, e, formula, heights.as_ref(), crowd);
            let most = w.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let mut p = w.map(|v| (v - most).exp());
            normalise(&mut p);
            p
        })
        .collect();
    let tied: Vec<&Stretch> = e.stretches.iter().filter(|s| !s.members.is_empty()).collect();
    // Which scale of the integrals fits best: each stretch by itself, then the sums of the formula with what the stretches say.
    let mut best = (f64::NEG_INFINITY, 1.0);
    for k in -14..=14 {
        let scale = (0.05 * f64::from(k)).exp();
        let mut sum = bell(scale.ln(), 0.35);
        let mut with = own.clone();
        for stretch in &tied {
            let from: Vec<Weights> = stretch.members.iter().map(|m| own[m.signal]).collect();
            let (messages, fit) = stretch_messages(stretch, scale, &from);
            sum += fit;
            for (m, message) in stretch.members.iter().zip(messages) {
                with[m.signal].iter_mut().zip(message).for_each(|(v, x)| *v *= x);
            }
        }
        for w in &mut with {
            normalise(w);
        }
        sum += formula_messages(formula, &with).1;
        if sum > best.0 {
            best = (sum, scale);
        }
    }
    let scale = best.1;
    let mut from_stretch: Vec<Vec<Weights>> =
        tied.iter().map(|s| vec![[1.0 / READINGS.len() as f64; READINGS.len()]; s.members.len()]).collect();
    let mut from_formula = vec![[1.0 / READINGS.len() as f64; READINGS.len()]; n];
    let product = |i: usize, stretch: Option<usize>, formula: bool, a: &[Vec<Weights>], b: &[Weights]| -> Weights {
        let mut w = own[i];
        for (k, s) in tied.iter().enumerate().filter(|(k, _)| Some(*k) != stretch) {
            for (m, message) in s.members.iter().zip(&a[k]).filter(|(m, _)| m.signal == i) {
                debug_assert_eq!(m.signal, i);
                w.iter_mut().zip(message).for_each(|(v, x)| *v *= x);
            }
        }
        if formula {
            w.iter_mut().zip(&b[i]).for_each(|(v, x)| *v *= x);
        }
        normalise(&mut w);
        w
    };
    for _ in 0..8 {
        for k in 0..tied.len() {
            let from: Vec<Weights> = tied[k]
                .members
                .iter()
                .map(|m| product(m.signal, Some(k), true, &from_stretch, &from_formula))
                .collect();
            from_stretch[k] = stretch_messages(tied[k], scale, &from).0;
        }
        let from: Vec<Weights> = (0..n).map(|i| product(i, None, false, &from_stretch, &from_formula)).collect();
        let new = formula_messages(formula, &from).0;
        // half a step at a time keeps the exchange from swinging
        for (old, new) in from_formula.iter_mut().zip(new) {
            old.iter_mut().zip(new).for_each(|(o, n)| *o = 0.5 * *o + 0.5 * n);
        }
    }
    let readings = (0..n).map(|i| product(i, None, true, &from_stretch, &from_formula)).collect();
    drop(tied);
    (read, Weighed { readings, scale, turned })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::conclude::conclude;
    use super::super::evidence::{Cross, Evidence, Member, Signal, Stretch};
    use super::*;
    use desk_core::model::{Id, Kind, Origin, Peak, PeakRole};
    use spectro_dsp::cross_peaks::CrossPeak;

    fn signal(ppm: f64, height: f64, dept135: Option<f64>, protons: &[f64]) -> Signal {
        let cross = |h: &f64| Cross {
            peak: CrossPeak { at: [ppm, *h], height: 1.0, snr: 100.0, local_snr: 50.0, lines: vec![], hints: vec![] },
            at: [ppm, *h],
            height: 1.0,
            doubt: None,
            rival: false,
        };
        let peak = Peak {
            id: Id::new(Kind::Peak, 1),
            spectrum: Id::new(Kind::Spectrum, 1),
            at: vec![ppm],
            height,
            snr: Some(100.0),
            width_hz: None,
            role: PeakRole::Signal,
            hint: None,
            origin: Origin::computed("test", ""),
        };
        let cross = protons.iter().map(cross).collect();
        Signal {
            peak,
            ppm,
            height,
            dept135,
            dept90: None,
            apt: None,
            in_hsqc: true,
            cross,
            shared: vec![],
            unseen: false,
        }
    }

    /// Integrals as they follow from the hydrogens of each signal: (signal, hydrogens).
    fn evidence(signals: Vec<Signal>, areas: &[(usize, f64)]) -> Evidence {
        let stretch = |&(signal, area): &(usize, f64)| Stretch {
            from: signal as f64 + 0.1,
            to: signal as f64,
            area,
            members: vec![Member { signal, shifts: 1, of: 1, main: true, maybe: false }],
        };
        Evidence {
            stretches: areas.iter().map(stretch).collect(),
            signals,
            edited: false,
            edited_for_sure: false,
            hsqc_snr: 200.0,
            hsqc_blur: 1.0,
            in_one: 0.0,
            carbon: "13C".into(),
            dept135: Some("DEPT-135".into()),
            dept90: None,
            hsqc: Some("HSQC".into()),
            offsets: vec![],
            axis_error: 0.0,
            of_solvent: vec![],
        }
    }

    /// 4-Methylanisole, C8H10O, with every DEPT height multiplied by `sign`.
    fn methylanisole(sign: f64) -> Evidence {
        let signals = vec![
            signal(157.5, 0.4, Some(0.0), &[]),
            signal(129.9, 2.0, Some(2.0 * sign), &[7.08]),
            signal(129.8, 0.4, Some(0.0), &[]),
            signal(113.7, 2.0, Some(2.0 * sign), &[6.80]),
            signal(55.3, 1.0, Some(sign), &[3.77]),
            signal(20.5, 1.0, Some(sign), &[2.28]),
        ];
        evidence(signals, &[(1, 2.0), (3, 2.0), (4, 3.0), (5, 3.0)])
    }

    #[test]
    fn height_integral_and_formula_show_equivalent_carbons() {
        let formula: Formula = Formula::parse("C8H10O").unwrap();
        let (e, w) = weigh(&methylanisole(1.0), &formula);
        let c = conclude(&e, &w, &formula);
        let read: Vec<(u8, &[u8])> = c.carbons.iter().map(|c| (c.count, c.hydrogens.as_slice())).collect();
        assert_eq!(read, [(1, &[0][..]), (2, &[1]), (1, &[0]), (2, &[1]), (1, &[3]), (1, &[3])]);
        assert_eq!((c.hidden, c.foreign.len()), (0, 0));
        assert!((0.8..1.25).contains(&w.scale), "{}", w.scale);
    }

    #[test]
    fn a_dept_turned_over_as_a_whole_is_read_the_right_way() {
        let formula: Formula = Formula::parse("C8H10O").unwrap();
        let (_, upright) = weigh(&methylanisole(1.0), &formula);
        let (e, w) = weigh(&methylanisole(-1.0), &formula);
        assert_eq!((upright.turned.dept, w.turned.dept), (false, true));
        assert!(conclude(&e, &w, &formula).carbons.iter().all(|c| c.hydrogens != [2]));
    }

    #[test]
    fn weak_lines_beside_strong_ones_are_foreign() {
        let formula: Formula = Formula::parse("C8H10O").unwrap();
        let mut e = methylanisole(1.0);
        let strong = e.signals.len();
        e.signals.extend((0..12).map(|k| signal(25.0 + 9.0 * f64::from(k), 0.06, Some(0.0), &[])));
        let (e, w) = weigh(&e, &formula);
        let c = conclude(&e, &w, &formula);
        assert_eq!((c.carbons.len(), c.foreign.len()), (strong, 12));
    }

    #[test]
    fn what_the_spectra_do_not_say_stays_open() {
        // no DEPT, no integral: CH and CH3 at 20 ppm look alike
        let formula: Formula = Formula::parse("C8H10O").unwrap();
        let mut e = methylanisole(1.0);
        e.dept135 = None;
        e.signals.iter_mut().for_each(|s| s.dept135 = None);
        e.stretches.clear();
        e.signals[5].ppm = 28.0;
        let (e, w) = weigh(&e, &formula);
        let c = conclude(&e, &w, &formula);
        assert!(c.carbons[5].hydrogens.len() > 1, "{:?}", c.carbons[5].hydrogens);
        assert!(c.carbons[0].hydrogens == [0]);
    }

    #[test]
    fn a_carbon_only_the_hsqc_shows_fills_a_gap_and_nothing_else() {
        let formula = Formula::parse("C8H10O").unwrap();
        let mut whole = methylanisole(1.0);
        let mut hidden = signal(53.9, 0.0, None, &[3.01]);
        hidden.unseen = true;
        whole.signals.push(hidden);
        // the lines are judged first; nothing is missing, so it stays out
        let (e, w) = weigh(&whole.with_a_line(), &formula);
        let c = conclude(&e, &w, &formula);
        assert_eq!((c.carbons.len(), c.hidden), (6, 0));
        // without the line of OCH3 it takes the place
        let mut gap = methylanisole(1.0);
        gap.signals[4] = signal(55.3, 0.0, None, &[3.77]);
        gap.signals[4].unseen = true;
        let (e, w) = weigh(&gap, &formula);
        let c = conclude(&e, &w, &formula);
        let found = c.carbons.iter().find(|c| c.peak.is_none()).unwrap();
        assert!((found.ppm - 55.3).abs() < 1e-9 && found.hydrogens.contains(&3) && c.hidden == 0);
    }

    #[test]
    fn a_cross_peak_two_carbons_may_share_excludes_nothing() {
        let formula = Formula::parse("C8H10O").unwrap();
        let mut e = methylanisole(1.0);
        e.dept135 = None;
        e.signals.iter_mut().for_each(|s| s.dept135 = None);
        e.stretches.clear();
        let alone = weigh(&e, &formula).1.hydrogens(2, 1);
        // 129.8 beside 129.9: the HSQC does not tell which of them has the proton
        e.signals[2].shared = e.signals[1].cross.clone();
        let (e, w) = weigh(&e, &formula);
        assert!(w.hydrogens(2, 1) > 50.0 * alone, "{alone} {}", w.hydrogens(2, 1));
        let c = conclude(&e, &w, &formula);
        assert_eq!((c.carbons[2].hydrogens.contains(&1), c.carbons[2].shifts.as_slice()), (true, &[7.08][..]));
    }

    #[test]
    fn a_dept_90_that_shows_everything_says_nothing() {
        let formula = Formula::parse("C5H12O").unwrap();
        // 3-methylbutan-1-ol; CH and CH3 up, CH2 down; the last line is that of two CH3
        let up = |ppm, sign| signal(ppm, 1.0, Some(sign), &[1.5]);
        let mut e = evidence(vec![up(61.0, -1.0), up(41.7, -1.0), up(24.8, 1.0), up(22.6, 1.0)], &[]);
        e.signals[3].height = 2.0;
        e.signals.iter_mut().for_each(|s| s.dept90 = Some(1.0));
        let (read, _) = weigh(&e, &formula);
        assert!(read.signals.iter().all(|s| s.dept90.is_none()));
        // as it should be: the CH alone
        e.signals.iter_mut().for_each(|s| s.dept90 = Some(0.0));
        e.signals[2].dept90 = Some(1.0);
        let (read, w) = weigh(&e, &formula);
        assert!(read.signals.iter().all(|s| s.dept90.is_some()));
        // CH is rare at this shift without nitrogen, so CH3 stays open, but the DEPT-90 makes CH the likelier one
        let ch = w.hydrogens(2, 1);
        assert!(ch > 0.5, "{ch}");
    }
}
