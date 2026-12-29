//! From weights to statements: what is fixed, what stays open, and the reasons in words.

use super::evidence::{Evidence, Signal};
use super::weigh::{Weighed, kinds_at};
use case_engine::formula::Formula;
use desk_core::model::{Hybrid, Id};
use desk_core::text;
use desk_core::text::Text;
use spectro_dsp::cross_peaks::CrossPeak;

/// A number of hydrogens less likely than this counts as excluded. An alternative too many costs search time, one too few
/// costs the right structure.
const EXCLUDED: f64 = 0.03;
/// The same for hybridisations; here the frequencies of all molecules speak, not the spectra of this one.
const RARE: f64 = 0.02;
/// Several equivalent carbons are only entered if practically nothing else is possible.
const SEVERAL: f64 = 0.9;
/// The same if otherwise carbons would remain without a signal.
const LIKELY: f64 = 0.7;

/// One signal of the substance.
pub struct Carbon {
    /// None if only the HSQC shows it.
    pub peak: Option<Id>,
    pub ppm: f64,
    /// How many equivalent carbons it stands for.
    pub count: u8,
    pub hydrogens: Vec<u8>,
    pub basis: Text,
    pub hybrid: Vec<Hybrid>,
    pub why_hybrid: Text,
    /// Two different carbons at the same place, each with one of the two proton shifts.
    pub apart: bool,
    pub shifts: Vec<f64>,
    pub protons: Vec<CrossPeak>,
}

pub struct Conclusion {
    pub carbons: Vec<Carbon>,
    /// Signals that probably do not belong to the substance, with the reason.
    pub foreign: Vec<(Text, Signal)>,
    /// Carbons of the formula without a signal.
    pub hidden: u32,
    pub about_foreign: Text,
}

fn join(parts: Vec<Text>) -> Text {
    parts.into_iter().filter(|t| !t.is_empty()).fold(Text::default(), |all, t| {
        if all.is_empty() { t } else { Text::new(format!("{}; {}", all.en, t.en), format!("{}; {}", all.de, t.de)) }
    })
}

/// Number of double bonds and rings.
fn unsaturation(formula: &Formula) -> i64 {
    let n = |e: &str| i64::from(formula.count(e));
    let single: i64 = ["H", "F", "Cl", "Br", "I"].iter().map(|e| n(e)).sum();
    (2 * (n("C") + n("Si")) + 2 + n("N") + n("P") + n("B") - single) / 2
}

pub fn conclude(e: &Evidence, w: &Weighed, formula: &Formula) -> Conclusion {
    let wanted = formula.count("C");
    // Several carbons per signal where that is practically certain, foreign signals left out.
    let mut counts: Vec<u8> = (0..e.signals.len())
        .map(|i| {
            // without a line it only fills a gap, below
            if w.foreign(i) > 0.5 || e.signals[i].unseen {
                0
            } else if w.carbons(i, 3) > SEVERAL {
                3
            } else if w.carbons(i, 2) + w.carbons(i, 3) > SEVERAL {
                2
            } else {
                1
            }
        })
        .collect();
    let total = |c: &[u8]| c.iter().map(|n| u32::from(*n)).sum::<u32>();
    while total(&counts) > wanted {
        // first give up the least certain equivalence, then the signal that fits worst
        let doubled = (0..counts.len()).filter(|i| counts[*i] > 1).min_by(|a, b| {
            let p = |i: usize| w.carbons(i, counts[i]);
            p(*a).total_cmp(&p(*b))
        });
        if let Some(i) = doubled {
            counts[i] -= 1;
            continue;
        }
        let worst = (0..counts.len()).filter(|i| counts[*i] > 0).max_by(|a, b| {
            w.foreign(*a).total_cmp(&w.foreign(*b)).then(e.signals[*b].height.total_cmp(&e.signals[*a].height))
        });
        let Some(i) = worst else { break };
        counts[i] = 0;
    }
    // Half as many signals as carbons, and hydrogens for just half of the formula: the molecule consists of two equal halves.
    let on_carbon = |i: usize| (0..4u8).max_by(|a, b| w.hydrogens(i, *a).total_cmp(&w.hydrogens(i, *b))).unwrap_or(0);
    let seen: u32 = (0..counts.len()).map(|i| u32::from(counts[i]) * u32::from(on_carbon(i))).sum();
    let left = formula.count("H").checked_sub(2 * seen);
    let exchangeable = formula.count("O") + 2 * formula.count("N") + formula.count("S");
    let halves = 2 * total(&counts) == wanted
        && wanted >= 8
        && counts.iter().all(|n| *n < 3)
        && left.is_some_and(|h| h.is_multiple_of(2) && h <= exchangeable);
    if halves {
        counts.iter_mut().for_each(|n| *n *= 2);
    }
    // Two carbons where that is likely, or a signal that may be of the substance: both are better guesses than a carbon nobody sees.
    while total(&counts) < wanted {
        let double = (0..counts.len())
            .filter(|i| counts[*i] == 1 && w.carbons(*i, 2) > LIKELY)
            .max_by(|a, b| w.carbons(*a, 2).total_cmp(&w.carbons(*b, 2)));
        if let Some(i) = double {
            counts[i] = 2;
            continue;
        }
        // first those with a line of their own
        let least = |unseen: bool| {
            let fits = |i: &usize| {
                let s = &e.signals[*i];
                counts[*i] == 0 && s.unseen == unseen && (unseen || s.height > 0.0) && w.foreign(*i) < 0.65
            };
            (0..counts.len()).filter(fits).min_by(|a, b| w.foreign(*a).total_cmp(&w.foreign(*b)))
        };
        let best = least(false).or_else(|| least(true));
        let Some(i) = best else { break };
        counts[i] = 1;
    }
    let hidden = wanted.saturating_sub(total(&counts));
    let pi = unsaturation(formula);
    let could_be_sp = |s: &Signal| -> f64 {
        let k = kinds_at(s.ppm - e.axis_error, formula);
        k[0][0] + k[1][0]
    };
    // An alkyne has two sp carbons between 60 and 100 ppm, one of them without hydrogen unless it is acetylene; a nitrile lies
    // between 110 and 126 ppm and needs nitrogen.
    let place = |i: usize| e.signals[i].ppm - e.axis_error;
    let alkyne = |i: usize| (60.0..100.0).contains(&place(i)) && could_be_sp(&e.signals[i]) > RARE;
    let bare = |i: usize| w.hydrogens(i, 0) > EXCLUDED;
    let partner = |i: usize| {
        hidden > 0 || (0..e.signals.len()).any(|j| j != i && counts[j] > 0 && alkyne(j) && (bare(j) || bare(i)))
    };
    let sp_possible = |i: usize| match place(i) {
        x if x < 100.0 => pi >= 2 && partner(i),
        x if (108.0..128.0).contains(&x) => pi >= 2 && formula.count("N") > 0,
        x => pi >= 2 && x > 190.0,
    };

    let mut carbons: Vec<Carbon> = Vec::new();
    let mut of_signal: Vec<Option<usize>> = vec![None; e.signals.len()];
    for (i, s) in e.signals.iter().enumerate().filter(|(i, _)| counts[*i] > 0) {
        let chance = |h: u8| if counts[i] >= 2 && !halves { w.hydrogens_of_several(i, h) } else { w.hydrogens(i, h) };
        let mut hydrogens: Vec<u8> = (0..4).filter(|h| chance(*h) > EXCLUDED).collect();
        if hydrogens.is_empty() {
            hydrogens = vec![0, 1, 2, 3];
        }
        // the likely ones first: the search tries them in this order
        hydrogens.sort_by(|a, b| chance(*b).total_cmp(&chance(*a)));
        let (hybrid, why_hybrid) = hybrid(s, e.axis_error, w, i, &hydrogens, formula, pi, sp_possible(i));
        let clear: Vec<&super::evidence::Cross> = s.cross.iter().filter(|c| c.doubt.is_none()).collect();
        let most = if hydrogens.contains(&2) { 2 } else { 1 };
        let carries = hydrogens.iter().any(|h| *h > 0);
        let mut used: Vec<&super::evidence::Cross> =
            if carries { clear.iter().take(most).copied().collect() } else { Vec::new() };
        if used.len() == 2 && hydrogens != [2] && used[1].height.abs() < 0.4 * used[0].height.abs() {
            used.truncate(1);
        }
        // Two carbons with hydrogens 1 or 3 and two proton signals: different carbons at the same place.
        let apart = counts[i] == 2
            && matches!(hydrogens.as_slice(), [1] | [3])
            && clear.len() >= 2
            && clear[1].height.abs() > 0.4 * clear[0].height.abs();
        if apart {
            used = clear.iter().take(2).copied().collect();
        }
        used.sort_by(|a, b| b.at[1].total_cmp(&a.at[1]));
        of_signal[i] = Some(carbons.len());
        carbons.push(Carbon {
            peak: (!s.unseen).then(|| s.peak.id.clone()),
            ppm: s.ppm,
            count: counts[i],
            basis: if halves {
                join(vec![
                    reasons(e, w, i, counts[i] / 2, &hydrogens),
                    text!(
                        "the spectra show half of the carbons and hydrogens of the formula: two equal halves",
                        "die Spektren zeigen die Hälfte der Kohlenstoffe und Wasserstoffe der Formel: zwei gleiche Hälften"
                    ),
                ])
            } else {
                reasons(e, w, i, counts[i], &hydrogens)
            },
            hydrogens,
            hybrid,
            why_hybrid,
            apart,
            shifts: match s.shared.first().filter(|_| carries && used.is_empty() && clear.is_empty()) {
                // the proton of a neighbour that the HSQC does not separate may be that of this carbon
                Some(near) => vec![near.at[1]],
                None => used.iter().map(|c| c.at[1]).collect(),
            },
            protons: used.iter().map(|c| c.peak.clone()).collect(),
        });
    }
    second_protons(e, w.scale, &of_signal, &mut carbons);
    let foreign: Vec<(Text, Signal)> = e
        .signals
        .iter()
        .enumerate()
        .filter(|(i, s)| counts[*i] == 0 && !s.unseen)
        .map(|(_, s)| (why_foreign(e, s), s.clone()))
        .collect();
    let about_foreign = about(e, &foreign, &counts);
    Conclusion { carbons, foreign, hidden, about_foreign }
}

/// Finds second protons of CH2 groups whose cross-peak is hidden under that of a neighbouring carbon.
///
/// If a stretch of the 1H spectrum holds one hydrogen more than was assigned to it, and just one CH2 nearby still lacks its second
/// proton, that proton lies here.
fn second_protons(e: &Evidence, scale: f64, of_signal: &[Option<usize>], carbons: &mut [Carbon]) {
    for stretch in &e.stretches {
        let mut assigned = 0.0;
        let mut open = stretch.members.is_empty();
        for m in &stretch.members {
            let Some(c) = of_signal[m.signal].map(|k| &carbons[k]) else {
                open = true;
                continue;
            };
            let n = f64::from(c.count);
            match c.hydrogens.as_slice() {
                [2] if c.shifts.len() == 2 => assigned += n * f64::from(m.shifts),
                [h] => assigned += n * f64::from(*h),
                _ => open = true,
            }
        }
        let area = stretch.area * scale;
        if open || !(0.6..=1.45).contains(&(area - assigned)) {
            continue;
        }
        let inside = |c: &Carbon| c.shifts.iter().any(|s| s + e.in_one < stretch.from && s + e.in_one > stretch.to);
        let beside = |c: &Carbon| {
            let near = |m: &super::evidence::Member| (e.signals[m.signal].ppm - c.ppm).abs() <= e.hsqc_blur;
            stretch.members.iter().find(|m| near(m)).and_then(|m| {
                let cross = &e.signals[m.signal].cross;
                cross.iter().find(|x| x.at[1] + e.in_one < stretch.from && x.at[1] + e.in_one > stretch.to)
            })
        };
        let lacking: Vec<(usize, &super::evidence::Cross)> = carbons
            .iter()
            .enumerate()
            .filter(|(_, c)| c.count == 1 && c.hydrogens == [2] && c.shifts.len() == 1 && !inside(c))
            .filter_map(|(k, c)| Some((k, beside(c)?)))
            .collect();
        let [(k, cross)] = lacking.as_slice() else { continue };
        let c = &mut carbons[*k];
        let shift = cross.at[1];
        c.shifts.push(shift);
        c.protons.push(cross.peak.clone());
        c.shifts.sort_by(|a, b| b.total_cmp(a));
        c.protons.sort_by(|a, b| b.at[1].total_cmp(&a.at[1]));
        c.basis = join(vec![
            c.basis.clone(),
            text!(
                "second proton at {:.2}: the integral there is {:.1} H and the cross-peaks of neighbouring carbons overlap",
                "zweites Proton bei {:.2}: Das Integral dort beträgt {:.1} H, und die Kreuzsignale benachbarter Kohlenstoffe überlagern sich";
                shift, area
            ),
        ]);
    }
}

#[allow(clippy::too_many_arguments)]
fn hybrid(
    s: &Signal,
    axis_error: f64,
    w: &Weighed,
    i: usize,
    hydrogens: &[u8],
    formula: &Formula,
    pi: i64,
    sp_possible: bool,
) -> (Vec<Hybrid>, Text) {
    let shown = format!("{:.1} ppm", s.ppm);
    if hydrogens == [3] {
        return (vec![Hybrid::Sp3], text!("a methyl group", "eine Methylgruppe"));
    }
    let kinds = kinds_at(s.ppm - axis_error, formula);
    let proton = s.cross.first().filter(|c| c.doubt.is_none()).map(|c| c.at[1]);
    let mut share = [0.0; 3];
    for h in hydrogens {
        let row = &kinds[usize::from(*h)];
        let of_h: f64 = row.iter().sum();
        for (y, (total, value)) in share.iter_mut().zip(row).enumerate() {
            // The proton says more than the carbon: that of an alkyne lies between 1.6 and 3.6 ppm, at a double bond above 4, at a
            // saturated carbon with two oxygens below 6.3.
            let fits = match (y, *h, proton) {
                (0, 1, Some(p)) => (1.6..3.6).contains(&p),
                (1, 1 | 2, Some(p)) => p > 4.0,
                (2, 1, Some(p)) => p < 6.3,
                _ => true,
            };
            *total += w.hydrogens(i, *h) * value / of_h.max(1e-12) * if fits { 1.0 } else { 0.02 };
        }
    }
    let all: f64 = share.iter().sum::<f64>().max(1e-12);
    let isocyanate = pi >= 2 && formula.count("N") > 0 && formula.count("S") > 0;
    let possible = [sp_possible || (isocyanate && s.ppm > 100.0), pi >= 1, true];
    // The carbon of an isothiocyanate lies among the aromatic ones, too rarely for the statistics to show it.
    let isothiocyanate = hydrogens.contains(&0)
        && formula.count("N") > 0
        && formula.count("S") > 0
        && (126.0..140.0).contains(&(s.ppm - axis_error));
    let names = [Hybrid::Sp, Hybrid::Sp2, Hybrid::Sp3];
    let mut allowed: Vec<Hybrid> = (0..3)
        .filter(|k| possible[*k] && (share[*k] / all > RARE || *k == 0 && isothiocyanate))
        .map(|k| names[k])
        .collect();
    if allowed.is_empty() {
        allowed = (1..3).filter(|k| possible[*k]).map(|k| names[k]).collect();
    }
    let chance = |h: &Hybrid| names.iter().position(|n| n == h).map_or(0.0, |k| share[k]);
    allowed.sort_by(|a, b| chance(b).total_cmp(&chance(a)));
    let word = |h: Hybrid| match h {
        Hybrid::Sp => "sp",
        Hybrid::Sp2 => "sp2",
        Hybrid::Sp3 => "sp3",
    };
    let text = if let [one] = allowed.as_slice() {
        let name = word(*one);
        text!("{} is typical of {} carbon", "{} ist typisch für {}-Kohlenstoff"; shown, name)
    } else {
        let list = allowed.iter().map(|h| word(*h)).collect::<Vec<_>>();
        let (en, de) = (list.join(" and "), list.join(" und "));
        Text::new(format!("at {shown} both {en} carbon occur"), format!("bei {shown} kommen {de} vor"))
    };
    (allowed, text)
}

fn why_foreign(e: &Evidence, s: &Signal) -> Text {
    if s.height <= 0.0 && s.apt.is_none() {
        return text!(
            "a negative line in an ordinary 13C spectrum: artefact",
            "eine negative Linie im gewöhnlichen 13C-Spektrum: Artefakt"
        );
    }
    let mut heights: Vec<f64> = e.signals.iter().map(|s| s.height).filter(|h| *h > 0.0).collect();
    heights.sort_by(|a, b| b.total_cmp(a));
    let usual = heights.get(heights.len() / 4).copied().unwrap_or(s.height);
    text!(
        "probably not of this substance: {:.0} times lower than the usual lines",
        "vermutlich nicht von dieser Substanz: {:.0}-mal niedriger als die üblichen Linien";
        (usual / s.height).max(1.0)
    )
}

/// One sentence about all signals left out.
fn about(e: &Evidence, foreign: &[(Text, Signal)], counts: &[u8]) -> Text {
    if foreign.is_empty() {
        return Text::default();
    }
    let highest = foreign.iter().map(|(_, s)| s.height).fold(0.0, f64::max);
    let lowest =
        e.signals.iter().zip(counts).filter(|(_, n)| **n > 0).map(|(s, _)| s.height).fold(f64::INFINITY, f64::min);
    let n = foreign.len();
    let gap = lowest / highest.max(1e-300);
    if gap >= 1.5 && gap.is_finite() {
        text!(
            "{} ⟨signal|signals⟩ in {} left out: at least {:.1} times weaker than all others",
            "{} ⟨Signal|Signale⟩ im {} weggelassen: mindestens {:.1}-mal schwächer als alle anderen"; n, e.carbon, gap
        )
    } else {
        let list: Vec<String> = foreign.iter().take(8).map(|(_, s)| format!("{:.2}", s.ppm)).collect();
        let more = if n > 8 { ", …" } else { "" };
        text!(
            "{} ⟨signal|signals⟩ in {} left out, worst fit: {}{}",
            "{} ⟨Signal|Signale⟩ im {} weggelassen, am schlechtesten passend: {}{}"; n, e.carbon, list.join(", "), more
        )
    }
}

fn name_of(hydrogens: u8) -> &'static str {
    match hydrogens {
        0 => "C",
        1 => "CH",
        2 => "CH2",
        _ => "CH3",
    }
}

/// What was seen, in the order in which a person would look.
/// Which way a line points in the picture, and which carbons do so here. `up` is the direction as it was read, after turning the
/// spectrum over where the shifts ask for it; people see the spectrum as it is.
fn direction(name: &str, up: bool, turned: bool, like: (&str, &str)) -> Text {
    let (en, de) = if up != turned { ("up", "oben") } else { ("down", "unten") };
    Text::new(format!("points {en} in {name}, like {}", like.0), format!("zeigt im {name} nach {de}, wie {}", like.1))
}

const CH_CH3: (&str, &str) = ("CH and CH3", "CH und CH3");
const CH2: (&str, &str) = ("CH2", "CH2");
const C_CH2: (&str, &str) = ("CH2 and C without hydrogen", "CH2 und C ohne Wasserstoff");

fn reasons(e: &Evidence, w: &Weighed, i: usize, count: u8, hydrogens: &[u8]) -> Text {
    let s = &e.signals[i];
    let mut parts = Vec::new();
    if s.unseen {
        parts.push(text!(
            "no line of its own in {}: under the solvent or too weak; its place is that of the cross-peak",
            "keine eigene Linie im {}: unter dem Lösungsmittel oder zu schwach; die Lage ist die des Kreuzsignals"; e.carbon
        ));
    }
    if let (Some(v), Some(name)) = (s.dept135, &e.dept135) {
        parts.push(if v == 0.0 {
            text!("missing in {}", "fehlt im {}"; name)
        } else if v.abs() < 0.15 {
            text!("very weak in {}", "sehr schwach im {}"; name)
        } else {
            direction(name, v > 0.0, w.turned.dept, if v > 0.0 { CH_CH3 } else { CH2 })
        });
    }
    if let Some(v) = s.apt {
        parts.push(direction(&e.carbon, v > 0.0, w.turned.apt, if v > 0.0 { C_CH2 } else { CH_CH3 }));
    }
    if let (Some(v), Some(name)) = (s.dept90, &e.dept90) {
        parts.push(if v.abs() > 0.4 {
            text!("seen in {}", "sichtbar im {}"; name)
        } else {
            text!("missing in {}", "fehlt im {}"; name)
        });
    }
    if let Some(name) = &e.hsqc {
        match s.cross.first() {
            _ if !s.in_hsqc => {
                parts.push(text!("outside the range of {}", "außerhalb des Bereichs von {}"; name));
            }
            None if !s.shared.is_empty() => parts.push(text!(
                "the cross-peak at {:.2} in {} may be of this or of the neighbouring carbon",
                "das Kreuzsignal bei {:.2} im {} kann zu diesem oder zum benachbarten Kohlenstoff gehören";
                s.shared[0].at[1], name
            )),
            None => parts.push(text!("no cross-peak in {}", "kein Kreuzsignal im {}"; name)),
            Some(c) => {
                let at = c.at[1];
                if let Some(doubt) = &c.doubt {
                    parts.push(Text::new(
                        format!("cross-peak at {at:.2} in {name} not counted: {}", doubt.en),
                        format!("Kreuzsignal bei {at:.2} im {name} nicht gewertet: {}", doubt.de),
                    ));
                } else {
                    parts.push(text!("cross-peak at {:.2} in {}", "Kreuzsignal bei {:.2} im {}"; at, name));
                    if e.edited {
                        parts.push(if c.height > 0.0 {
                            text!("with the sign of CH and CH3", "mit dem Vorzeichen von CH und CH3")
                        } else {
                            text!("with the sign of CH2", "mit dem Vorzeichen von CH2")
                        });
                    }
                    if c.rival {
                        parts.push(text!(
                            "a neighbouring carbon is as close",
                            "ein benachbarter Kohlenstoff liegt ebenso nah"
                        ));
                    }
                }
            }
        }
    }
    if hydrogens.iter().any(|h| *h > 0) {
        for stretch in e.stretches.iter().filter(|t| t.members.iter().any(|m| m.signal == i && m.main)) {
            let n = stretch.area * w.scale;
            let others = stretch.members.len() - 1;
            parts.push(if others == 0 {
                text!("integral {:.1} H", "Integral {:.1} H"; n)
            } else {
                text!("integral {:.1} H shared by {} carbon signals", "Integral {:.1} H, auf {} Kohlenstoffsignale verteilt"; n, others + 1)
            });
        }
    }
    if count > 1 {
        parts.push(text!(
            "height and integral speak for {} equivalent carbons",
            "Höhe und Integral sprechen für {} gleichwertige Kohlenstoffe"; count
        ));
    }
    if hydrogens.len() > 1 {
        let list: Vec<&str> = hydrogens.iter().map(|h| name_of(*h)).collect();
        parts.push(Text::new(
            format!("not decided between {}", list.join(", ")),
            format!("nicht entschieden zwischen {}", list.join(", ")),
        ));
    } else if w.carbons(i, 2) > 0.1 && count == 1 {
        parts.push(text!("may stand for two equivalent carbons", "kann für zwei gleichwertige Kohlenstoffe stehen"));
    }
    join(parts)
}
