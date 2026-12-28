//! What the spectra show about each carbon signal. Reading only: nothing is concluded here.

use crate::app::App;
use crate::measure;
use crate::spectra::Loaded;
use desk_core::exec::Refusal;
use desk_core::model::{Id, Peak, PeakRole, Range, Spectrum, SpectrumKind};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use serde::Serialize;
use spectro_dsp::cross_peaks::{CrossHint, CrossOptions, CrossPeak};
use std::sync::Arc;

/// A spectrum together with its numbers.
pub struct Seen {
    pub spectrum: Spectrum,
    pub loaded: Arc<Loaded>,
}

/// A cross-peak of the HSQC that lies on a carbon signal.
#[derive(Debug, Clone, Serialize)]
pub struct Cross {
    #[serde(skip)]
    pub peak: CrossPeak,
    /// 13C and 1H shift, corrected by the offsets of the axes.
    pub at: [f64; 2],
    /// Height with sign, relative to the usual strongest cross-peak of a carbon.
    pub height: f64,
    /// Why it may be no correlation of this carbon.
    pub doubt: Option<Text>,
    /// Another carbon signal within reach.
    pub rival: bool,
}

/// What is known about one signal of the 13C spectrum.
#[derive(Debug, Clone, Serialize)]
pub struct Signal {
    #[serde(skip)]
    pub peak: Peak,
    pub ppm: f64,
    /// Height in the 13C spectrum, positive for a signal the right way up.
    pub height: f64,
    /// Height with sign relative to the usual line; 0: nothing there; none: not measured, or the shift lies outside.
    pub dept135: Option<f64>,
    pub dept90: Option<f64>,
    /// As above, for an APT used as 13C spectrum.
    pub apt: Option<f64>,
    /// An HSQC was measured and covers this shift.
    pub in_hsqc: bool,
    pub cross: Vec<Cross>,
    /// Cross-peaks given to a neighbour although this signal is within reach: they may be of this one.
    pub shared: Vec<Cross>,
    /// No line in the 13C spectrum, only a cross-peak in the HSQC: under the solvent or too weak.
    pub unseen: bool,
}

/// A stretch of the 1H spectrum and the carbons whose protons lie in it.
#[derive(Debug, Clone, Serialize)]
pub struct Stretch {
    pub from: f64,
    pub to: f64,
    /// Area in hydrogens, scaled so that all stretches together hold those of the formula. The scale is only a first guess.
    pub area: f64,
    pub members: Vec<Member>,
}

/// A carbon signal with protons in a stretch.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Member {
    pub signal: usize,
    /// How many of its proton shifts lie here, and how many it has in all (1 or 2).
    pub shifts: u8,
    pub of: u8,
    /// The strongest one is among them.
    pub main: bool,
    /// The cross-peak may as well be that of a neighbour.
    pub maybe: bool,
}

/// Everything the proposal of atoms rests on.
#[derive(Debug, Clone, Serialize)]
pub struct Evidence {
    pub signals: Vec<Signal>,
    pub stretches: Vec<Stretch>,
    /// The sign of the HSQC tells CH2 from CH and CH3.
    pub edited: bool,
    /// The pulse sequence says so; otherwise it is guessed from signs, and side lobes may look alike.
    pub edited_for_sure: bool,
    /// Ratio of signal to noise of the usual cross-peak in the HSQC: how surprising it is to miss one.
    pub hsqc_snr: f64,
    /// How far apart two carbons must be for their cross-peaks in the HSQC to be separate.
    pub hsqc_blur: f64,
    /// Added to proton shifts of the HSQC to find them in the 1H spectrum.
    pub in_one: f64,
    /// Names of the spectra as shown to people.
    pub carbon: String,
    pub dept135: Option<String>,
    pub dept90: Option<String>,
    pub hsqc: Option<String>,
    /// Added to the shifts of the spectrum to match the 13C and 1H spectra.
    pub offsets: Vec<(String, f64)>,
    /// How far the solvent lies from its usual place in the 13C spectrum. The shifts are not changed, but what is usual at a shift is
    /// looked up at the corrected one.
    pub axis_error: f64,
    /// Lines called signals that are those of the solvent, with the reason: it was named after the search for signals.
    #[serde(skip)]
    pub of_solvent: Vec<(Id, Text)>,
}

fn contrast(loaded: &Loaded) -> f64 {
    let most = loaded.data.block.re.iter().copied().filter(|v| v.is_finite()).fold(0.0f64, |m, v| m.max(v.abs()));
    loaded.noise.ratio(most).max(1.0).log10()
}

/// Whether an axis can be that of the nucleus: spectrometers leave test data and projections beside the spectra.
fn is_plausible(loaded: &Loaded) -> bool {
    loaded.data.axes.iter().all(|a| {
        let (one, other) = (a.value(0.0), a.value(a.size.saturating_sub(1) as f64));
        let (low, high) = (one.min(other), one.max(other));
        match a.nucleus.as_deref() {
            Some("13C") => high - low > 30.0 && high < 400.0 && low > -100.0,
            Some("1H") => high - low > 2.0 && high < 40.0 && low > -25.0,
            _ => high > low,
        }
    })
}

/// The best spectrum of the first kind there is.
///
/// A spectrum processed at the spectrometer has a shift axis somebody looked at; raw data alone may lack the reference. After that
/// the ratio of signal to noise counts. A spectrum in which somebody has already judged peaks comes first.
pub fn best(app: &App, state: &State, kinds: &[SpectrumKind]) -> Option<Seen> {
    for kind in kinds {
        let rated = state.all::<Spectrum>().filter(|s| s.kind == *kind).filter_map(|s| {
            let (spectrum, loaded) = app.loaded(&s.id).ok()?;
            if !is_plausible(&loaded) {
                return None;
            }
            let judged = state.all::<Peak>().any(|p| p.spectrum == s.id && p.origin.is_decision());
            let processed = spectrum.versions.iter().any(|v| !v.raw && v.recipe.is_none());
            let halved = matches!(kind, SpectrumKind::Hsqc | SpectrumKind::Hmqc) && is_dispersive(&loaded);
            let score =
                contrast(&loaded) + if processed && !halved { 2.0 } else { 0.0 } + if judged { 100.0 } else { 0.0 }
                    - if halved { 2.0 } else { 0.0 };
            Some((score, Seen { spectrum, loaded }))
        });
        // of equals the first
        let found = rated.reduce(|a, b| if b.0 > a.0 { b } else { a });
        if let Some((_, seen)) = found {
            return Some(seen);
        }
    }
    None
}

/// Displacement of an axis on which many lines agree: what has to be added to `other` to match `own`.
///
/// The unchanged axis is given the benefit of the doubt; a displacement must explain clearly more lines.
pub fn offset(own: &[f64], other: &[f64], width: f64, reach: f64) -> f64 {
    let hits = |shift: f64| -> Vec<f64> {
        other
            .iter()
            .filter_map(|o| {
                own.iter()
                    .map(|c| c - (o + shift))
                    .filter(|d| d.abs() <= width)
                    .min_by(|a, b| a.abs().total_cmp(&b.abs()))
            })
            .collect()
    };
    let refined = |shift: f64| -> (usize, f64) {
        let mut rest = hits(shift);
        rest.sort_by(f64::total_cmp);
        (rest.len(), shift + rest.get(rest.len() / 2).copied().unwrap_or(0.0))
    };
    let (still, small) = refined(0.0);
    let mut best = (0, 0.0);
    for c in own {
        for o in other {
            if (c - o).abs() <= reach {
                let (n, shift) = refined(c - o);
                if n > best.0 {
                    best = (n, shift);
                }
            }
        }
    }
    let enough = still + (other.len() * 3 / 10).max(3);
    if best.0 >= enough && best.0 * 10 >= other.len() * 6 {
        best.1
    } else if still >= 4 {
        small
    } else {
        0.0
    }
}

/// Largest value within a distance of a position, with sign, as a multiple of the noise.
fn value_near(loaded: &Loaded, ppm: f64, tolerance: f64) -> Option<f64> {
    let axis = loaded.data.axes.first()?;
    let (a, b) = (axis.index(ppm - tolerance), axis.index(ppm + tolerance));
    let last = axis.size.checked_sub(1)?;
    if a.max(b) < 0.0 || a.min(b) > last as f64 {
        return None;
    }
    let from = a.min(b).floor().max(0.0) as usize;
    let to = (a.max(b).ceil().max(0.0) as usize).min(last);
    let values = loaded.data.block.re.get(from..=to)?;
    let most = values.iter().copied().fold(0.0f64, |m, v| if v.abs() > m.abs() { v } else { m });
    Some(loaded.noise.ratio(most) * most.signum())
}

fn median(values: impl Iterator<Item = f64>) -> Option<f64> {
    let mut v: Vec<f64> = values.filter(|v| v.is_finite()).collect();
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

/// What to add to proton shifts read off a 2D spectrum to find the same signals in the 1H spectrum. The two are often referenced
/// differently by a few hundredths of a ppm. Looks for the shift at which most signals sit on a maximum, however high.
pub fn proton_offset(loaded: &Loaded, shifts: &[f64]) -> f64 {
    let Some(axis) = loaded.data.axes.first() else { return 0.0 };
    let mhz = axis.reference_mhz.unwrap_or(400.0);
    let step = axis.step.abs();
    let values = &loaded.data.block.re;
    if shifts.len() < 4 || !(step.is_finite() && step > 0.0) || values.is_empty() {
        return 0.0;
    }
    let (reach, near) = (0.08, 0.05);
    let floor = 10.0 * loaded.noise.sigma.max(0.0);
    // Broadened to 6 Hz: the middle of a doublet lies between its lines.
    let half = ((6.0 / mhz / step).round() as usize).clamp(1, 400);
    let window = ((reach + near) / step).ceil() as usize + half;
    let grid: Vec<f64> = (-40..=40).map(|k| f64::from(k) * reach / 40.0).collect();
    let mut score = vec![0.0; grid.len()];
    for ppm in shifts {
        let middle = axis.index(*ppm).round();
        if middle < 0.0 || middle >= values.len() as f64 {
            continue;
        }
        let (from, to) = ((middle as usize).saturating_sub(window), (middle as usize + window).min(values.len() - 1));
        let sums: Vec<f64> = std::iter::once(0.0)
            .chain(values[from..=to].iter().scan(0.0, |s, v| {
                *s += (v - loaded.noise.offset).max(0.0);
                Some(*s)
            }))
            .collect();
        let smooth = |i: f64| -> f64 {
            let k = (i.round() as isize - from as isize).clamp(0, (to - from) as isize) as usize;
            let (a, b) = (k.saturating_sub(half), (k + half + 1).min(sums.len() - 1));
            (sums[b] - sums[a]) / (b - a).max(1) as f64
        };
        let steps = (near / step).round() as i64;
        for (value, shift) in score.iter_mut().zip(&grid) {
            let at = axis.index(ppm + shift);
            let own = smooth(at);
            let stride = (steps / 25).max(1);
            let highest = (-steps..=steps).step_by(stride as usize).map(|d| smooth(at + d as f64)).fold(own, f64::max);
            *value += if highest > floor { own / highest } else { 0.0 };
        }
    }
    let still = score[grid.len() / 2];
    let best = score.iter().zip(&grid).max_by(|a, b| a.0.total_cmp(b.0)).map_or((0.0, 0.0), |(s, g)| (*s, *g));
    if best.0 > still + (0.06 * shifts.len() as f64).max(0.4) { best.1 } else { 0.0 }
}

/// Heights of a DEPT at the shifts of the carbon signals, relative to the usual line.
fn read_dept(seen: &Seen, signals: &[Signal], offsets: &mut Vec<(String, f64)>) -> Vec<Option<f64>> {
    let options =
        spectro_dsp::peaks::PeakOptions { min_snr: 8.0, noise: Some(seen.loaded.noise), ..Default::default() };
    let lines: Vec<f64> =
        spectro_dsp::peaks::pick(&seen.loaded.data, &options).unwrap_or_default().iter().map(|p| p.position).collect();
    let own: Vec<f64> = signals.iter().map(|s| s.ppm).collect();
    let shift = offset(&own, &lines, 0.12, 6.0);
    offsets.push((seen.spectrum.label.clone(), shift));
    let read: Vec<Option<f64>> = signals
        .iter()
        .map(|s| {
            // a close neighbour must not answer for this carbon
            let nearest = own.iter().filter(|o| **o != s.ppm).map(|o| (o - s.ppm).abs()).fold(f64::INFINITY, f64::min);
            value_near(&seen.loaded, s.ppm - shift, (nearest / 2.0).clamp(0.02, 0.1))
        })
        .collect();
    let usual = median(read.iter().flatten().map(|v| v.abs()).filter(|v| *v >= 8.0)).unwrap_or(1.0);
    read.into_iter().map(|v| v.map(|v| if v.abs() < 6.0 { 0.0 } else { v / usual })).collect()
}

/// Joins stretches so close that they are halves of one multiplet: large couplings are 15 to 18 Hz.
fn whole_multiplets(mut ranges: Vec<Range>, gap: f64) -> Vec<Range> {
    ranges.sort_by(|a, b| b.from.total_cmp(&a.from));
    let mut joined: Vec<Range> = Vec::new();
    for r in ranges {
        match joined.last_mut() {
            Some(last) if last.to - r.from < gap => {
                last.to = last.to.min(r.to);
                last.area += r.area;
                last.protons = last.protons.zip(r.protons).map(|(a, b)| a + b);
            }
            _ => joined.push(r),
        }
    }
    joined
}

pub fn holds(range: &Range, ppm: f64) -> bool {
    ppm <= range.from + 0.012 && ppm >= range.to - 0.012
}

/// Resolution really measured in the indirect dimension, in ppm.
pub fn indirect_resolution(app: &App, spectrum: &Spectrum) -> Option<f64> {
    let raw = app.raw_version(spectrum).ok()?;
    spectro_dsp::resolution::measured(&raw).ok()?.first()?.ppm
}

/// Whether the indirect dimension is phased by 90 degrees off: each signal has a positive and a negative half beside the true place.
fn is_dispersive(loaded: &Loaded) -> bool {
    let options = CrossOptions { min_snr: 15.0, limit: 60, ..CrossOptions::default() };
    let Ok(found) = spectro_dsp::cross_peaks::pick(&loaded.data, &options) else { return false };
    let peaks: Vec<&CrossPeak> = found.peaks.iter().filter(|p| p.hints.is_empty()).collect();
    let strongest: Vec<&&CrossPeak> = peaks.iter().take(12).collect();
    let halved = strongest
        .iter()
        .filter(|p| {
            peaks.iter().any(|q| {
                let near = (q.at[1] - p.at[1]).abs() < 0.03 && (q.at[0] - p.at[0]).abs() < 1.5;
                near && q.height * p.height < 0.0 && q.height.abs() > 0.5 * p.height.abs()
            })
        })
        .count();
    strongest.len() >= 4 && 2 * halved > strongest.len()
}

/// What an HSQC says besides the cross-peaks of each signal.
#[derive(Default)]
struct HsqcRead {
    edited: bool,
    snr: f64,
    blur: f64,
    in_one: f64,
    /// Clear cross-peaks where the 13C spectrum has no line.
    orphans: Vec<Cross>,
}

/// The rest of the undeuterated solvent has a cross-peak as well.
fn is_solvent(solvent: Option<&str>, at: [f64; 2], axis_error: f64) -> bool {
    let known = |nucleus: &str, ppm: f64| crate::solvents::solvent_signal(solvent, Some(nucleus), ppm).is_some();
    let near = |nucleus: &str, ppm: f64, step: f64| (-5..=5).any(|k| known(nucleus, ppm + step * f64::from(k)));
    near("13C", at[0] - axis_error, 0.1) && near("1H", at[1], 0.02)
}

/// Cross-peaks at one 13C shift belong to one carbon: a signal the 13C spectrum does not show.
fn unseen(orphans: &[Cross], template: &Signal) -> Vec<Signal> {
    let mut places: Vec<(f64, f64)> = Vec::new();
    let mut sorted: Vec<&Cross> = orphans.iter().collect();
    sorted.sort_by(|a, b| b.height.abs().total_cmp(&a.height.abs()));
    for c in sorted {
        // side lobes in the indirect dimension lie beside the strongest
        if !places.iter().any(|p| (p.0 - c.at[0]).abs() < 1.0) {
            places.push((c.at[0], c.height));
        }
    }
    places.truncate(4);
    let signal = |(ppm, _): (f64, f64)| Signal {
        ppm,
        height: 0.0,
        dept135: None,
        dept90: None,
        apt: None,
        in_hsqc: true,
        cross: Vec::new(),
        shared: Vec::new(),
        unseen: true,
        peak: template.peak.clone(),
    };
    places.into_iter().map(signal).collect()
}

/// Reads the one-bond correlations and lays them on the carbon signals.
#[allow(clippy::too_many_arguments)]
fn read_hsqc(
    app: &App,
    seen: &Seen,
    signals: &mut [Signal],
    ranges: &[Range],
    proton: Option<&Seen>,
    offsets: &mut Vec<(String, f64)>,
    carbons: usize,
    solvent: Option<&str>,
    axis_error: f64,
) -> Result<HsqcRead, Refusal> {
    let options = CrossOptions { min_snr: 7.0, limit: 300, ..CrossOptions::default() };
    let peaks = spectro_dsp::cross_peaks::pick(&seen.loaded.data, &options)
        .map_err(|e| Refusal {
            code: "not_possible".into(),
            text: text!("{}: {}.", "{}: {}."; seen.spectrum.label, e),
        })?
        .peaks;
    let [f1, f2] = seen.loaded.data.axes.as_slice() else { return Ok(HsqcRead::default()) };
    let blur = indirect_resolution(app, &seen.spectrum).unwrap_or(f1.step.abs() * 3.0);
    // Some spectrometers split every signal in the indirect dimension by half a one-bond coupling, 0.4 ppm to each side.
    let reach = (0.6 * blur).clamp(0.5, 1.2);
    let own: Vec<f64> = signals.iter().map(|s| s.ppm).collect();
    let highest = peaks.iter().map(|p| p.height.abs()).fold(0.0, f64::max);
    let clear: Vec<f64> =
        peaks.iter().filter(|p| p.hints.is_empty() && p.height.abs() > 0.05 * highest).map(|p| p.at[0]).collect();
    let shift = offset(&own, &clear, reach, 6.0);
    offsets.push((seen.spectrum.label.clone(), shift));
    let ends = |a: &spectro_io::Axis| {
        let (one, other) = (a.value(0.0), a.value(a.size.saturating_sub(1) as f64));
        (one.min(other), one.max(other))
    };
    let (low1, high1) = ends(f1);
    let (low2, high2) = ends(f2);
    for s in signals.iter_mut() {
        s.in_hsqc = s.ppm - shift > low1 + reach && s.ppm - shift < high1 - reach;
    }
    let strongest: Vec<f64> = peaks
        .iter()
        .filter(|p| p.height.abs() > 0.1 * highest && !p.hints.iter().any(|h| matches!(h, CrossHint::Streak)))
        .map(|p| p.at[1])
        .collect();
    let in_one = proton.map_or(0.0, |p| proton_offset(&p.loaded, &strongest));
    // An area that counts as a signal is a good part of what one proton usually has.
    let least = 0.08
        * median(
            ranges
                .iter()
                .filter(|r| peaks.iter().any(|p| p.height.abs() > 0.1 * highest && holds(r, p.at[1] + in_one)))
                .map(|r| r.area),
        )
        .unwrap_or(0.0);
    // The middle of a multiplet may lie in a gap between two stretches.
    let margin = 12.0 / f2.reference_mhz.unwrap_or(400.0);
    let mut orphans: Vec<Cross> = Vec::new();
    for cross in &peaks {
        let streak = cross.hints.iter().any(|h| matches!(h, CrossHint::Streak));
        let at = [cross.at[0] + shift, cross.at[1]];
        let size = cross.height.abs();
        // Compared with everything else in the same column and row: t1 noise, side lobes and feet are weak beside their source.
        let beside = |same: &dyn Fn(&CrossPeak) -> bool| {
            peaks.iter().filter(|q| !std::ptr::eq(*q, cross) && same(q)).map(|q| q.height.abs()).fold(0.0, f64::max)
        };
        let column = beside(&|q| (q.at[1] - cross.at[1]).abs() <= 0.025);
        let row = beside(&|q| (q.at[0] - cross.at[0]).abs() <= reach && (q.at[1] - cross.at[1]).abs() <= 0.4);
        let edge = 0.015 * (high2 - low2);
        let doubt = if cross.at[1] < low2 + edge || cross.at[1] > high2 - edge {
            Some(text!("at the edge of the spectrum", "am Rand des Spektrums"))
        } else if streak {
            Some(text!("within a streak of noise", "in einem Rauschstreifen"))
        } else if !ranges.is_empty()
            && crate::solvents::solvent_signal(solvent, Some("1H"), at[1]).is_none()
            && !ranges
                .iter()
                .any(|r| r.area > least && (at[1] + in_one < r.from + margin && at[1] + in_one > r.to - margin))
        {
            Some(text!("no signal there in the 1H spectrum", "im 1H-Spektrum liegt dort kein Signal"))
        } else if size < 0.12 * column {
            Some(text!(
                "much weaker than another peak in the same proton column",
                "viel schwächer als ein anderes Signal in derselben Protonenspalte"
            ))
        } else if size < 0.08 * row {
            Some(text!("much weaker than another peak beside it", "viel schwächer als ein anderes Signal daneben"))
        } else {
            None
        };
        let mut near: Vec<(f64, usize)> =
            own.iter().enumerate().map(|(i, c)| ((c - at[0]).abs(), i)).filter(|(d, _)| *d <= reach).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        // A carbon the DEPT shows to carry hydrogen comes before a nearer one that carries none.
        let carries = |i: usize| signals[i].dept135.is_none_or(|v| v != 0.0);
        let nearest = near.iter().find(|(_, i)| carries(*i)).or(near.first()).copied();
        // Beside a much higher line, too close to be told apart, a small one is a shoulder.
        let chosen = nearest.map(|(d, i)| {
            let higher = |k: usize| {
                (own[k] - own[i]).abs() < 0.2 && carries(k) && signals[k].height > 2.5 * signals[i].height.max(0.0)
            };
            near.iter().copied().find(|(_, k)| higher(*k)).unwrap_or((d, i))
        });
        let made = |rival| Cross { peak: cross.clone(), at, height: cross.height, doubt: doubt.clone(), rival };
        // beside a stronger one with the same proton: a side lobe in the indirect dimension
        let lobe = peaks.iter().any(|q| {
            let away = (q.at[0] - cross.at[0]).abs();
            (q.at[1] - cross.at[1]).abs() < 0.03 && away > 0.0 && away < 3.0 && q.height.abs() > 1.5 * size
        });
        let Some((distance, i)) = chosen else {
            if doubt.is_none() && !lobe && !is_solvent(solvent, at, axis_error) {
                orphans.push(made(false));
            }
            continue;
        };
        let rival = near.iter().any(|(d, k)| *k != i && carries(*k) && *d < 2.0 * distance + 0.15 * reach);
        let close = |d: f64| d < 2.0 * distance + 0.35 * reach;
        let others: Vec<usize> =
            near.iter().filter(|n| close(n.0)).map(|n| n.1).filter(|k| *k != i && carries(*k)).collect();
        for k in others {
            signals[k].shared.push(made(true));
        }
        signals[i].cross.push(made(rival));
    }
    // What is usual is measured at the strongest carbon signals, as many as the formula has: the others may be impurities.
    let mut by_height: Vec<&Signal> = signals.iter().collect();
    by_height.sort_by(|a, b| b.height.total_cmp(&a.height));
    let usual = median(by_height.iter().take(carbons).filter_map(|s| {
        let clear = s.cross.iter().filter(|c| c.doubt.is_none()).map(|c| c.height.abs());
        clear.reduce(f64::max)
    }))
    .or_else(|| median(signals.iter().flat_map(|s| &s.cross).map(|c| c.height.abs())))
    .unwrap_or(1.0);
    orphans.iter_mut().for_each(|c| c.height /= usual);
    orphans.retain(|c| c.height.abs() > 0.5);
    for s in signals.iter_mut() {
        for c in s.cross.iter_mut().chain(&mut s.shared) {
            c.height /= usual;
        }
        s.shared.retain(|c| c.doubt.is_none() && c.height.abs() > 0.2);
        s.shared.sort_by(|a, b| b.height.abs().total_cmp(&a.height.abs()));
        // The highest first, but one with a doubt has to be much higher to come before one without.
        let rank = |c: &Cross| c.height.abs() * if c.doubt.is_some() { 0.1 } else { 1.0 };
        s.cross.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
        // the same proton twice: split in the indirect dimension, or a negative lobe beside the line
        let mut kept: Vec<Cross> = Vec::new();
        for c in s.cross.drain(..) {
            let twice = |k: &Cross| (k.at[0] - c.at[0]).abs() > 0.3 || k.height * c.height < 0.0;
            if !kept.iter().any(|k| (k.at[1] - c.at[1]).abs() < 0.025 && twice(k)) {
                kept.push(c);
            }
        }
        s.cross = kept;
        // the lines of one multiplet were merged; what is much weaker than the strongest is no second proton
        let most = s.cross.first().map_or(0.0, |c| c.height.abs());
        s.cross.retain(|c| c.height.abs() >= 0.12 * most);
    }
    let strong = |up: bool| {
        signals
            .iter()
            .filter_map(|s| s.cross.first())
            .any(|c| c.doubt.is_none() && (c.height > 0.0) == up && c.height.abs() > 0.2)
    };
    let snr = seen.loaded.noise.ratio(usual + seen.loaded.noise.offset);
    Ok(HsqcRead {
        edited: seen.spectrum.edited != Some(false) && strong(true) && strong(false),
        snr,
        blur,
        in_one,
        orphans,
    })
}

impl Evidence {
    /// Without the carbons the 13C spectrum does not show.
    pub fn with_a_line(&self) -> Self {
        let mut place = 0;
        let new: Vec<Option<usize>> = self
            .signals
            .iter()
            .map(|s| {
                let own = (!s.unseen).then_some(place);
                place += usize::from(!s.unseen);
                own
            })
            .collect();
        let mut kept = self.clone();
        kept.signals.retain(|s| !s.unseen);
        for stretch in &mut kept.stretches {
            stretch.members.retain_mut(|m| new[m.signal].map(|k| m.signal = k).is_some());
        }
        kept
    }
}

/// Collects what the spectra say about the signals marked in the 13C spectrum.
pub fn gather(
    app: &Arc<App>,
    state: &State,
    carbon: &Seen,
    carbons: u32,
    hydrogens: u32,
) -> Result<(Evidence, Option<Seen>), Refusal> {
    let is_apt = carbon.spectrum.kind == SpectrumKind::Apt;
    let lines: Vec<(f64, f64)> = state
        .all::<Peak>()
        .filter(|p| p.spectrum == carbon.spectrum.id)
        .filter_map(|p| Some((*p.at.first()?, p.height.abs())))
        .collect();
    let mhz = carbon.loaded.data.axes.first().and_then(|a| a.reference_mhz).unwrap_or(0.0);
    let sample = state.sample();
    let known = crate::solvents::of(&sample, carbon.spectrum.solvent.as_deref(), Some((&lines, mhz)));
    // The solvent may have been named after the search for signals. What a person said of a line stays.
    let late = |p: &&Peak| {
        let mark = p.at.first().and_then(|ppm| known.mark(Some("13C"), *ppm));
        mark.filter(|_| !p.origin.is_decision()).map(|(_, why)| (p.id.clone(), why))
    };
    let of_solvent: Vec<(Id, Text)> = state
        .all::<Peak>()
        .filter(|p| p.spectrum == carbon.spectrum.id && p.role == PeakRole::Signal)
        .filter_map(|p| late(&p))
        .collect();
    let mut signals: Vec<Signal> = state
        .all::<Peak>()
        .filter(|p| p.spectrum == carbon.spectrum.id && p.role == PeakRole::Signal)
        .filter(|p| !of_solvent.iter().any(|(id, _)| *id == p.id))
        .filter_map(|p| {
            let ppm = *p.at.first()?;
            Some(Signal {
                peak: p.clone(),
                ppm,
                height: if is_apt { p.height.abs() } else { p.height },
                dept135: None,
                dept90: None,
                apt: is_apt.then_some(p.height.signum()),
                in_hsqc: false,
                cross: Vec::new(),
                shared: Vec::new(),
                unseen: false,
            })
        })
        .collect();
    signals.sort_by(|a, b| b.ppm.total_cmp(&a.ppm));
    let axis_error = known.multiplets.first().map_or(0.0, |m| m.middle - m.usual);
    let solvent = known.name;
    let one = best(app, state, &[SpectrumKind::Proton]);
    let proton_solvent =
        one.as_ref().and_then(|p| crate::solvents::of(&sample, p.spectrum.solvent.as_deref(), None).name);
    let ranges = match &one {
        Some(proton) => {
            let found =
                measure::stretches(&proton.spectrum, &proton.loaded, proton_solvent.as_deref(), 12.0, Some(hydrogens))?;
            let mhz = proton.loaded.data.axes.first().and_then(|a| a.reference_mhz).unwrap_or(400.0);
            whole_multiplets(found, 8.0 / mhz)
        }
        None => Vec::new(),
    };
    let hsqc = best(app, state, &[SpectrumKind::Hsqc, SpectrumKind::Hmqc]);
    // Which carbons carry hydrogen decides between neighbours in the HSQC, so the DEPT comes first; again at the end for new ones.
    if let Some(dept) = best(app, state, &[SpectrumKind::Dept135]) {
        let read = read_dept(&dept, &signals, &mut Vec::new());
        signals.iter_mut().zip(read).for_each(|(s, v)| s.dept135 = v);
    }
    let mut offsets = Vec::new();
    let mut read = HsqcRead::default();
    if let Some(seen) = &hsqc {
        let mut lay = |signals: &mut [Signal]| {
            let mut own = Vec::new();
            let (carbons, solvent) = (carbons as usize, solvent.as_deref());
            let read = read_hsqc(app, seen, signals, &ranges, one.as_ref(), &mut own, carbons, solvent, axis_error)?;
            offsets = own;
            Ok::<_, Refusal>(read)
        };
        read = lay(&mut signals)?;
        if let (false, Some(first)) = (read.orphans.is_empty(), signals.first()) {
            // Once more with the carbons only this spectrum shows, so that all cross-peaks are shared out among all.
            let more = unseen(&read.orphans, first);
            signals.extend(more);
            signals.sort_by(|a, b| b.ppm.total_cmp(&a.ppm));
            for s in &mut signals {
                s.cross.clear();
                s.shared.clear();
            }
            read = lay(&mut signals)?;
        }
    }
    let HsqcRead { edited, snr: hsqc_snr, blur: hsqc_blur, in_one, .. } = read;
    let mut names = (None, None);
    if let Some(dept) = best(app, state, &[SpectrumKind::Dept135]) {
        let read = read_dept(&dept, &signals, &mut offsets);
        signals.iter_mut().zip(read).for_each(|(s, v)| s.dept135 = v);
        names.0 = Some(dept.spectrum.label);
    }
    if let Some(dept) = best(app, state, &[SpectrumKind::Dept90]) {
        let read = read_dept(&dept, &signals, &mut offsets);
        signals.iter_mut().zip(read).for_each(|(s, v)| s.dept90 = v);
        names.1 = Some(dept.spectrum.label);
    }
    // A carbon with hydrogen that hides under the solvent in the 13C spectrum shows in the DEPT, where the solvent does not.
    signals.retain(|s| !s.unseen || s.dept135.is_none_or(|v| v.abs() > 0.1));
    // Neighbouring stretches may overlap by their margins; a shift belongs to the one with the larger area.
    let home = |ppm: f64| {
        ranges
            .iter()
            .enumerate()
            .filter(|(_, r)| holds(r, ppm))
            .max_by(|a, b| a.1.area.total_cmp(&b.1.area))
            .map(|r| r.0)
    };
    let stretches = ranges
        .iter()
        .enumerate()
        .filter_map(|(k, r)| {
            let members: Vec<Member> = signals
                .iter()
                .enumerate()
                .filter_map(|(i, s)| {
                    // at most two shifts belong to one carbon
                    let own: Vec<&Cross> = s.cross.iter().filter(|c| c.doubt.is_none()).take(2).collect();
                    let maybe = own.is_empty();
                    let list = if maybe { s.shared.iter().take(1).collect() } else { own };
                    let here: Vec<bool> = list.iter().map(|c| home(c.at[1] + in_one) == Some(k)).collect();
                    let n = here.iter().filter(|h| **h).count();
                    let count = |n: usize| u8::try_from(n).unwrap_or(2);
                    let main = here.first() == Some(&true);
                    (n > 0).then(|| Member { signal: i, shifts: count(n), of: count(here.len()), main, maybe })
                })
                .collect();
            // Beside the line of the solvent an integral holds too much, or too little where that was left out.
            let spoilt = (0..=20).any(|k| {
                let ppm = r.to - 0.01 + (r.from - r.to + 0.02) * f64::from(k) / 20.0;
                crate::solvents::solvent_signal(proton_solvent.as_deref(), Some("1H"), ppm).is_some()
            });
            (!spoilt).then_some(())?;
            Some(Stretch { from: r.from, to: r.to, area: r.protons?, members })
        })
        .collect();
    let evidence = Evidence {
        signals,
        stretches,
        edited,
        edited_for_sure: hsqc.as_ref().is_some_and(|s| s.spectrum.edited == Some(true)),
        hsqc_snr,
        hsqc_blur,
        in_one,
        carbon: carbon.spectrum.label.clone(),
        dept135: names.0,
        dept90: names.1,
        hsqc: hsqc.as_ref().map(|s| s.spectrum.label.clone()),
        offsets,
        axis_error,
        of_solvent,
    };
    Ok((evidence, hsqc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_axis_moves_only_if_many_lines_ask_for_it() {
        let own = [170.1, 143.2, 131.0, 128.4, 77.5, 55.2, 31.0, 20.4];
        let moved: Vec<f64> = own[1..7].iter().map(|c| c - 2.7).collect();
        assert!((offset(&own, &moved, 0.12, 6.0) - 2.7).abs() < 0.01);
        // a small common error is corrected, a single coincidence changes nothing
        let slightly: Vec<f64> = own[1..7].iter().map(|c| c + 0.06).collect();
        assert!((offset(&own, &slightly, 0.12, 6.0) + 0.06).abs() < 0.01);
        assert_eq!(offset(&own, &[60.0, 90.0, 104.0], 0.12, 6.0), 0.0);
        assert_eq!(offset(&own, &[], 0.12, 6.0), 0.0);
    }
}
