//! Commands that need the numbers of a spectrum: peaks, stretches, processing, referencing.

use crate::app::App;
use crate::spectra::{Loaded, OWN, from_dsp, to_dsp};
use desk_core::command::{Command, Region};
use desk_core::desk::Receipt;
use desk_core::exec::{Done, Refusal};
use desk_core::model::{Actor, Atom, Id, Kind, Multiplet, Origin, Peak, PeakRole, Range, Spectrum, Version};
use desk_core::text;
use desk_core::text::Text;
use spectro_dsp::cross_peaks::{CrossHint, CrossOptions};
use spectro_dsp::integrals::Correction;
use spectro_dsp::peaks::{Hint, PeakOptions};
use spectro_io::Dataset;
use std::sync::Arc;

/// Signals of the usual deuterated solvents: name, 13C and 1H shifts with half the width of their pattern (ppm).
/// Shifts from Fulmer et al., Organometallics 2010, 29, 2176 (doi:10.1021/om100106e).
type Signals = &'static [(f64, f64)];
const SOLVENTS: &[(&[&str], Signals, Signals)] = &[
    (&["cdcl3", "chloroform"], &[(77.16, 0.7)], &[(7.26, 0.02)]),
    (&["cd3od", "meod", "methanol"], &[(49.0, 0.7)], &[(3.31, 0.03), (4.87, 0.15)]),
    (&["dmso"], &[(39.52, 0.8)], &[(2.50, 0.03), (3.33, 0.1)]),
    (&["c6d6", "benzene"], &[(128.06, 0.5)], &[(7.16, 0.02)]),
    (&["acetone"], &[(29.84, 0.8), (206.26, 0.3)], &[(2.05, 0.03), (2.84, 0.05)]),
    (&["cd3cn", "acetonitrile"], &[(1.32, 0.8), (118.26, 0.3)], &[(1.94, 0.03), (2.13, 0.05)]),
    (&["cd2cl2", "dichloromethane", "methylene"], &[(53.84, 0.8)], &[(5.32, 0.03)]),
    (&["pyr", "c5d5n"], &[(123.44, 0.5), (135.43, 0.5), (149.84, 0.5)], &[(7.19, 0.04), (7.55, 0.04), (8.71, 0.04)]),
    (&["d2o", "water"], &[], &[(4.79, 0.12)]),
    (&["thf"], &[(67.21, 0.7), (25.31, 0.7)], &[(3.58, 0.04), (1.72, 0.04)]),
    (&["toluene"], &[(20.43, 0.7), (137.48, 0.5), (128.87, 0.5), (127.96, 0.5), (125.13, 0.5)], &[(2.08, 0.03)]),
];

/// The solvent signal a shift may belong to.
pub fn solvent_signal(solvent: Option<&str>, nucleus: Option<&str>, ppm: f64) -> Option<(String, f64)> {
    let name = solvent?;
    let plain: String = name.to_ascii_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    let (_, carbon, proton) = SOLVENTS.iter().find(|(names, _, _)| names.iter().any(|n| plain.contains(n)))?;
    let signals = match nucleus? {
        "13C" => carbon,
        "1H" => proton,
        _ => return None,
    };
    signals.iter().find(|(at, half)| (ppm - at).abs() <= *half).map(|(at, _)| (name.to_owned(), *at))
}

fn dsp_refusal(spectrum: &Spectrum, e: &spectro_dsp::Error) -> Refusal {
    Refusal { code: "not_possible".into(), text: text!("{}: {}.", "{}: {}."; spectrum.label, e) }
}

fn hint_text(hint: &Hint) -> Text {
    match hint {
        Hint::Foot { of, .. } => text!("on the foot of the line at {:.2}", "am Fuß der Linie bei {:.2}"; of),
        Hint::Shoulder { of } => text!("shoulder of the line at {:.2}", "Schulter der Linie bei {:.2}"; of),
        Hint::CarbonSatellite { of, j_hz, .. } => text!(
            "fits a 13C satellite of the line at {:.2} (J {:.0} Hz)",
            "passt zu einem 13C-Satelliten der Linie bei {:.2} (J {:.0} Hz)";
            of, j_hz
        ),
        Hint::Edge => text!("at the edge of the spectrum", "am Rand des Spektrums"),
    }
}

pub fn cross_hint_text(hint: &CrossHint) -> Text {
    match hint {
        CrossHint::Satellite { of, j_hz } => text!(
            "one-bond satellite of the proton at {:.2} ({:.0} Hz)",
            "Einbindungs-Satellit des Protons bei {:.2} ({:.0} Hz)";
            of, j_hz
        ),
        CrossHint::Streak => text!("within a streak of noise", "in einem Rauschstreifen"),
        CrossHint::Diagonal => text!("on the diagonal", "auf der Diagonale"),
        CrossHint::Foot { beside, .. } => {
            text!("on the foot of the stronger peak at {:.1}", "am Fuß des stärkeren Signals bei {:.1}"; beside)
        }
        CrossHint::Bulge { beside } => {
            text!("bulge of the stronger peak at {:.1}", "Ausbuchtung des stärkeren Signals bei {:.1}"; beside)
        }
    }
}

/// Peaks whose fate nobody has decided may be replaced by a new search; the others stay.
fn is_replaceable(peak: &Peak) -> bool {
    !peak.origin.is_decision()
}

fn inside(at: &[f64], region: Option<&Region>) -> bool {
    region.is_none_or(|region| at.iter().zip(region).all(|(v, [a, b])| *v >= a.min(*b) && *v <= a.max(*b)))
}

pub fn pick(
    app: &Arc<App>,
    actor: &Actor,
    why: Option<String>,
    id: &Id,
    min_snr: f64,
    region: Option<&Region>,
) -> Result<Receipt, Refusal> {
    if !(min_snr.is_finite() && min_snr >= 2.0) {
        return Err(Refusal::invalid(text!(
            "Below twice the noise everything is a peak. Choose at least 2.",
            "Unter dem Doppelten des Rauschens ist alles ein Signal. Bitte mindestens 2 wählen."
        )));
    }
    let (spectrum, loaded) = app.loaded(id)?;
    if region.is_some_and(|r| r.len() != loaded.data.dimensions()) {
        return Err(Refusal::invalid(text!(
            "The region does not have as many dimensions as the spectrum.",
            "Der Bereich hat nicht so viele Dimensionen wie das Spektrum."
        )));
    }
    let state = app.state()?;
    let solvent = spectrum.solvent.clone().or_else(|| state.sample().solvent);
    let with = format!("S/N ≥ {min_snr}");
    let found: Vec<Peak> = if loaded.data.dimensions() == 1 {
        let options = PeakOptions {
            min_snr,
            range: region.and_then(|r| r.first()).map(|[a, b]| (*a, *b)),
            noise: Some(loaded.noise),
            limit: 600,
            ..PeakOptions::default()
        };
        let nucleus = loaded.data.axes.first().and_then(|a| a.nucleus.clone());
        spectro_dsp::peaks::pick(&loaded.data, &options)
            .map_err(|e| dsp_refusal(&spectrum, &e))?
            .into_iter()
            .map(|p| {
                let solvent = solvent_signal(solvent.as_deref(), nucleus.as_deref(), p.position);
                let hint = p.hints.first().map(hint_text);
                let (role, hint) = match (solvent, hint) {
                    (Some((name, at)), _) => (
                        PeakRole::Solvent,
                        Some(text!("where {} has its signal ({:.2})", "wo {} sein Signal hat ({:.2})"; name, at)),
                    ),
                    (None, Some(hint)) => (PeakRole::Unsure, Some(hint)),
                    (None, None) => (PeakRole::Signal, None),
                };
                Peak {
                    id: Id::from(""),
                    spectrum: id.clone(),
                    at: vec![p.position],
                    height: p.height,
                    snr: Some(p.snr),
                    width_hz: p.width_hz,
                    role,
                    hint,
                    origin: Origin::computed("peak search", with.clone()),
                }
            })
            .collect()
    } else {
        let options = CrossOptions { min_snr, limit: 400, ..CrossOptions::default() };
        spectro_dsp::cross_peaks::pick(&loaded.data, &options)
            .map_err(|e| dsp_refusal(&spectrum, &e))?
            .peaks
            .into_iter()
            .filter(|p| inside(&p.at, region))
            .map(|p| {
                let hint = p.hints.first().map(cross_hint_text);
                Peak {
                    id: Id::from(""),
                    spectrum: id.clone(),
                    at: p.at.to_vec(),
                    height: p.height,
                    snr: Some(p.snr),
                    width_hz: None,
                    role: if hint.is_some() { PeakRole::Unsure } else { PeakRole::Signal },
                    hint,
                    origin: Origin::computed("peak search", with.clone()),
                }
            })
            .collect()
    };
    let command = Command::PeaksPick { spectrum: id.clone(), min_snr, region: region.cloned() };
    let near = resolution_of(&loaded);
    app.change(|desk| {
        desk.record(actor, command, why, |tx| {
            let old: Vec<Peak> = tx.all::<Peak>().into_iter().filter(|p| &p.spectrum == id).cloned().collect();
            let base = tx.base();
            let mut kept = Vec::new();
            for peak in old {
                let needed = base.entities().any(|e| desk_core::refs::refers_to(e, &peak.id));
                if inside(&peak.at, region) && is_replaceable(&peak) && !needed {
                    tx.remove(&peak.id);
                } else {
                    kept.push(peak);
                }
            }
            let mut created = Vec::new();
            for mut peak in found {
                let known =
                    kept.iter().any(|k| k.at.iter().zip(&peak.at).zip(&near).all(|((a, b), n)| (a - b).abs() <= *n));
                if known {
                    continue;
                }
                peak.id = tx.new_id(Kind::Peak);
                created.push(peak.id.clone());
                tx.put(peak);
            }
            let n = created.len();
            Ok(Done::with(
                text!(
                    "{}: {} peaks above {:.0} times the noise", "{}: {} Signale über dem {:.0}-Fachen des Rauschens";
                    spectrum.label, n, min_snr
                ),
                created,
            ))
        })
    })
}

/// Distance below which two positions count as the same peak: two points of each axis.
fn resolution_of(loaded: &Loaded) -> Vec<f64> {
    loaded.data.axes.iter().map(|a| a.step.abs() * 2.5).collect()
}

/// Nearest maximum (or minimum) uphill from a position.
fn climb(data: &Dataset, at: &[f64]) -> Vec<f64> {
    let index = |axis: usize, value: f64| -> usize {
        let a = &data.axes[axis];
        a.index(value).round().clamp(0.0, a.size.saturating_sub(1) as f64) as usize
    };
    let value = |i: &[usize]| -> f64 {
        let flat = i.iter().zip(&data.axes).fold(0, |sum, (i, a)| sum * a.size + i);
        data.block.re.get(flat).copied().unwrap_or(0.0)
    };
    let mut here: Vec<usize> = at.iter().enumerate().map(|(d, v)| index(d, *v)).collect();
    let sign = value(&here).signum();
    for _ in 0..4000 {
        let mut best = (value(&here) * sign, here.clone());
        // Look a little ahead, so that single noisy points do not stop the climb.
        for d in 0..here.len() {
            for step in [1usize, 2, 3] {
                for up in [true, false] {
                    let mut next = here.clone();
                    next[d] = if up { next[d].saturating_add(step) } else { next[d].saturating_sub(step) };
                    if next[d] < data.axes[d].size && value(&next) * sign > best.0 {
                        best = (value(&next) * sign, next);
                    }
                }
            }
        }
        if best.1 == here {
            break;
        }
        here = best.1;
    }
    here.iter().zip(&data.axes).map(|(i, a)| a.value(*i as f64)).collect()
}

fn height_at(data: &Dataset, at: &[f64]) -> f64 {
    let flat = at.iter().zip(&data.axes).fold(0usize, |sum, (v, a)| {
        sum * a.size + a.index(*v).round().clamp(0.0, a.size.saturating_sub(1) as f64) as usize
    });
    data.block.re.get(flat).copied().unwrap_or(0.0)
}

fn check_position(spectrum: &Spectrum, loaded: &Loaded, at: &[f64]) -> Result<(), Refusal> {
    let fits = at.len() == loaded.data.dimensions()
        && at.iter().zip(&loaded.data.axes).all(|(v, a)| (-0.5..=a.size as f64 - 0.5).contains(&a.index(*v)));
    if fits {
        return Ok(());
    }
    Err(Refusal::invalid(text!(
        "This position lies outside {}.", "Diese Position liegt außerhalb von {}."; spectrum.label
    )))
}

fn shown(at: &[f64]) -> String {
    at.iter().map(|v| format!("{v:.2}")).collect::<Vec<_>>().join(" / ")
}

pub fn add(
    app: &Arc<App>,
    actor: &Actor,
    why: Option<String>,
    id: &Id,
    at: &[f64],
    snap: bool,
) -> Result<Receipt, Refusal> {
    let (spectrum, loaded) = app.loaded(id)?;
    check_position(&spectrum, &loaded, at)?;
    let place = if snap { climb(&loaded.data, at) } else { at.to_vec() };
    let height = height_at(&loaded.data, &place);
    let snr = loaded.noise.ratio(height);
    let near = resolution_of(&loaded);
    let command = Command::PeaksAdd { spectrum: id.clone(), at: at.to_vec(), snap };
    app.change(|desk| {
        desk.record(actor, command, why, |tx| {
            let known = tx.all::<Peak>().into_iter().find(|k| {
                &k.spectrum == id && k.at.iter().zip(&place).zip(&near).all(|((a, b), n)| (a - b).abs() <= *n)
            });
            if let Some(known) = known {
                return Err(Refusal::invalid(text!(
                    "There is already a peak at {}.", "Bei {} gibt es schon ein Signal."; shown(&known.at)
                )));
            }
            let peak = Peak {
                id: tx.new_id(Kind::Peak),
                spectrum: id.clone(),
                at: place.clone(),
                height,
                snr: Some(snr),
                width_hz: None,
                role: PeakRole::Signal,
                hint: None,
                origin: Origin::of(actor),
            };
            let created = vec![peak.id.clone()];
            tx.put(peak);
            Ok(Done::with(
                text!("Added a peak at {} in {}", "Signal bei {} in {} gesetzt"; shown(&place), spectrum.label),
                created,
            ))
        })
    })
}

pub fn move_to(app: &Arc<App>, actor: &Actor, why: Option<String>, id: &Id, at: &[f64]) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    let mut peak = state.get::<Peak>(id).cloned().ok_or_else(|| Refusal::not_found(id))?;
    let (spectrum, loaded) = app.loaded(&peak.spectrum)?;
    check_position(&spectrum, &loaded, at)?;
    let from = shown(&peak.at);
    peak.at = at.to_vec();
    peak.height = height_at(&loaded.data, at);
    peak.snr = Some(loaded.noise.ratio(peak.height));
    peak.origin = Origin::of(actor);
    app.change(|desk| {
        desk.record(actor, Command::PeaksMove { peak: id.clone(), at: at.to_vec() }, why, |tx| {
            let to = shown(&peak.at);
            tx.put(peak);
            Ok(Done::new(text!("Moved a peak from {} to {}", "Signal von {} nach {} verschoben"; from, to)))
        })
    })
}

/// Hydrogens a stretch may stand for, from the area of all stretches and the formula.
fn area(spectrum: &Spectrum, loaded: &Loaded, from: f64, to: f64) -> Result<f64, Refusal> {
    spectro_dsp::integrals::integrate(&loaded.data, from, to, Correction::None)
        .map(|i| i.area)
        .map_err(|e| dsp_refusal(spectrum, &e))
}

pub fn range_add(
    app: &Arc<App>,
    actor: &Actor,
    why: Option<String>,
    id: &Id,
    (from, to): (f64, f64),
    protons: Option<f64>,
) -> Result<Receipt, Refusal> {
    let (spectrum, loaded) = app.loaded(id)?;
    let area = area(&spectrum, &loaded, from, to)?;
    let command = Command::RangesAdd { spectrum: id.clone(), from, to, protons };
    app.change(|desk| {
        desk.record(actor, command, why, |tx| {
            let range = Range {
                id: tx.new_id(Kind::Range),
                spectrum: id.clone(),
                from: from.max(to),
                to: from.min(to),
                area,
                protons,
                multiplet: None,
                atoms: Vec::new(),
                origin: Origin::of(actor),
            };
            let created = vec![range.id.clone()];
            tx.put(range);
            Ok(Done::with(
                text!("Integrated {:.2} to {:.2} ppm", "{:.2} bis {:.2} ppm integriert"; from.max(to), from.min(to)),
                created,
            ))
        })
    })
}

/// Stretches with signals of a 1H spectrum, solvent left out, with the number of hydrogens each stands for.
pub fn stretches(
    spectrum: &Spectrum,
    loaded: &Loaded,
    solvent: Option<&str>,
    min_snr: f64,
    hydrogens: Option<u32>,
) -> Result<Vec<Range>, Refusal> {
    let options = PeakOptions { min_snr, noise: Some(loaded.noise), ..PeakOptions::default() };
    let peaks: Vec<_> = spectro_dsp::peaks::pick(&loaded.data, &options)
        .map_err(|e| dsp_refusal(spectrum, &e))?
        .into_iter()
        .filter(|p| p.height > 0.0 && solvent_signal(solvent, Some("1H"), p.position).is_none())
        .filter(|p| p.position > 0.2)
        .filter(|p| !p.hints.iter().any(|h| matches!(h, Hint::CarbonSatellite { .. } | Hint::Edge)))
        .collect();
    let found = spectro_dsp::peaks::ranges(&loaded.data, &peaks, 12.0).map_err(|e| dsp_refusal(spectrum, &e))?;
    let mut list = Vec::new();
    for (from, to) in found {
        let area = area(spectrum, loaded, from, to)?;
        if area > 0.0 {
            list.push(Range {
                id: Id::from(""),
                spectrum: spectrum.id.clone(),
                from,
                to,
                area,
                protons: None,
                multiplet: None,
                atoms: Vec::new(),
                origin: Origin::computed("integration", format!("S/N ≥ {min_snr}")),
            });
        }
    }
    if let Some(n) = hydrogens.filter(|n| *n > 0) {
        let whole: f64 = list.iter().map(|r| r.area).sum();
        for r in &mut list {
            r.protons = Some((r.area / whole * f64::from(n) * 100.0).round() / 100.0);
        }
    }
    Ok(list)
}

pub fn ranges_detect(
    app: &Arc<App>,
    actor: &Actor,
    why: Option<String>,
    id: &Id,
    min_snr: f64,
) -> Result<Receipt, Refusal> {
    let (spectrum, loaded) = app.loaded(id)?;
    let state = app.state()?;
    let sample = state.sample();
    let hydrogens = case_engine::formula::Formula::parse(&sample.formula).ok().map(|f| f.count("H"));
    let solvent = spectrum.solvent.clone().or(sample.solvent);
    let found = stretches(&spectrum, &loaded, solvent.as_deref(), min_snr, hydrogens)?;
    app.change(|desk| {
        desk.record(actor, Command::RangesDetect { spectrum: id.clone(), min_snr }, why, |tx| {
            let old: Vec<Range> = tx.all::<Range>().into_iter().filter(|r| &r.spectrum == id).cloned().collect();
            let mut kept = Vec::new();
            for range in old {
                if range.origin.is_decision() { kept.push(range) } else { tx.remove(&range.id) }
            }
            let mut created = Vec::new();
            for mut range in found {
                if kept.iter().any(|k| k.from >= range.to && k.to <= range.from) {
                    continue;
                }
                range.id = tx.new_id(Kind::Range);
                created.push(range.id.clone());
                tx.put(range);
            }
            let n = created.len();
            Ok(Done::with(text!("{}: {} integrals", "{}: {} Integrale"; spectrum.label, n), created))
        })
    })
}

#[allow(clippy::too_many_arguments)]
pub fn range_set(
    app: &Arc<App>,
    actor: &Actor,
    why: Option<String>,
    id: &Id,
    from: Option<f64>,
    to: Option<f64>,
    protons: Option<f64>,
    multiplet: Option<&Multiplet>,
    atoms: Option<&Vec<Id>>,
) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    let mut range = state.get::<Range>(id).cloned().ok_or_else(|| Refusal::not_found(id))?;
    if from.is_some() || to.is_some() {
        let (spectrum, loaded) = app.loaded(&range.spectrum)?;
        let (a, b) = (from.unwrap_or(range.from), to.unwrap_or(range.to));
        range.area = area(&spectrum, &loaded, a, b)?;
        (range.from, range.to) = (a.max(b), a.min(b));
    }
    if let Some(n) = protons {
        range.protons = (n > 0.0).then_some(n);
    }
    if let Some(m) = multiplet {
        range.multiplet = Some(m.clone());
    }
    if let Some(list) = atoms {
        if let Some(missing) = list.iter().find(|a| state.get::<Atom>(a).is_none()) {
            return Err(Refusal::not_found(missing));
        }
        range.atoms.clone_from(list);
    }
    range.origin = Origin::of(actor);
    let command = Command::RangesSet {
        range: id.clone(),
        from,
        to,
        protons,
        multiplet: multiplet.cloned(),
        atoms: atoms.cloned(),
    };
    app.change(|desk| {
        desk.record(actor, command, why, |tx| {
            let text = text!("Changed the integral at {:.2} ppm", "Integral bei {:.2} ppm geändert"; (range.from + range.to) / 2.0);
            tx.put(range);
            Ok(Done::new(text))
        })
    })
}

pub fn range_analyse(app: &Arc<App>, actor: &Actor, why: Option<String>, id: &Id) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    let mut range = state.get::<Range>(id).cloned().ok_or_else(|| Refusal::not_found(id))?;
    let (spectrum, loaded) = app.loaded(&range.spectrum)?;
    let options = spectro_dsp::multiplets::MultipletOptions { noise: Some(loaded.noise), usual_width: None };
    let m = spectro_dsp::multiplets::analyse(&loaded.data, range.from, range.to, &options)
        .map_err(|e| dsp_refusal(&spectrum, &e))?;
    let text = text!("{:.2} ppm: {} {}", "{:.2} ppm: {} {}"; m.shift, m.pattern, m
        .couplings.iter().map(|j| format!("{j:.1} Hz")).collect::<Vec<_>>().join(", "));
    range.multiplet = Some(Multiplet { shift: m.shift, pattern: m.pattern, couplings: m.couplings });
    app.change(|desk| {
        desk.record(actor, Command::RangesAnalyse { range: id.clone() }, why, |tx| {
            tx.put(range);
            Ok(Done::new(text))
        })
    })
}

/// Axes and noise of a spectrum after it was processed anew.
fn put_version(
    tx: &mut desk_core::state::Transaction<'_>,
    mut spectrum: Spectrum,
    recipe: desk_core::model::Recipe,
    made: &Dataset,
) {
    let version = Version { part: OWN.into(), raw: false, recipe: Some(recipe) };
    match spectrum.versions.iter_mut().position(|v| v.part == OWN) {
        Some(i) => {
            if let Some(slot) = spectrum.versions.get_mut(i) {
                *slot = version;
            }
            spectrum.shown = u32::try_from(i).unwrap_or(0);
        }
        None => {
            spectrum.versions.push(version);
            spectrum.shown = u32::try_from(spectrum.versions.len() - 1).unwrap_or(0);
        }
    }
    spectrum.axes = crate::spectra::axes_of(made);
    spectrum.noise = spectro_dsp::noise::overall(made).ok().map(|n| n.sigma);
    tx.put(spectrum);
}

pub fn process(
    app: &Arc<App>,
    actor: &Actor,
    why: Option<String>,
    id: &Id,
    recipe: &desk_core::model::Recipe,
) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    let spectrum = state.get::<Spectrum>(id).cloned().ok_or_else(|| Refusal::not_found(id))?;
    let raw = app.raw_version(&spectrum)?;
    let made = spectro_dsp::process(&raw, &to_dsp(recipe)).map_err(|e| dsp_refusal(&spectrum, &e))?;
    let command = Command::SpectrumProcess { spectrum: id.clone(), recipe: recipe.clone() };
    app.change(|desk| {
        desk.record(actor, command, why, |tx| {
            let text = text!("Processed {}", "{} verarbeitet"; spectrum.label);
            put_version(tx, spectrum, recipe.clone(), &made);
            Ok(Done::new(text))
        })
    })
}

pub fn auto_phase(app: &Arc<App>, actor: &Actor, why: Option<String>, id: &Id) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    let spectrum = state.get::<Spectrum>(id).cloned().ok_or_else(|| Refusal::not_found(id))?;
    let raw = app.raw_version(&spectrum)?;
    let own = spectrum.versions.iter().find(|v| v.part == OWN).and_then(|v| v.recipe.clone());
    let fail = |e: spectro_dsp::Error| dsp_refusal(&spectrum, &e);
    let mut recipe = match own {
        Some(recipe) => to_dsp(&recipe),
        None => spectro_dsp::Recipe::suggest(&raw).map_err(fail)?,
    };
    if recipe.dims.iter().all(|d| d.magnitude) {
        return Err(Refusal::invalid(text!(
            "{} is shown as magnitude, so it has no phase.", "{} wird als Betrag gezeigt und hat deshalb keine Phase."; spectrum.label
        )));
    }
    let unphased = spectro_dsp::Unphased::new(&raw, &recipe).map_err(fail)?;
    let found = spectro_dsp::autophase::find(&unphased, &recipe).map_err(fail)?;
    found.apply(&mut recipe);
    let made = spectro_dsp::process(&raw, &recipe).map_err(fail)?;
    let recipe = from_dsp(&recipe);
    app.change(|desk| {
        desk.record(actor, Command::SpectrumAutoPhase { spectrum: id.clone() }, why, |tx| {
            let text = text!("Phased {} automatically", "{} automatisch phasiert"; spectrum.label);
            put_version(tx, spectrum.clone(), recipe, &made);
            Ok(Done::new(text))
        })
    })
}

pub fn show_version(
    app: &Arc<App>,
    actor: &Actor,
    why: Option<String>,
    id: &Id,
    part: &str,
) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    let mut spectrum = state.get::<Spectrum>(id).cloned().ok_or_else(|| Refusal::not_found(id))?;
    let Some(index) = spectrum.versions.iter().position(|v| v.part == part) else {
        return Err(Refusal::invalid(text!(
            "{} has no version “{}”.", "{} hat keine Fassung „{}“."; spectrum.label, part
        )));
    };
    let data = match spectrum.versions.get(index).and_then(|v| v.recipe.as_ref()) {
        Some(recipe) => {
            let raw = app.raw_version(&spectrum)?;
            spectro_dsp::process(&raw, &to_dsp(recipe)).map_err(|e| dsp_refusal(&spectrum, &e))?
        }
        None => app.read_version(&spectrum, part)?,
    };
    spectrum.shown = u32::try_from(index).unwrap_or(0);
    spectrum.axes = crate::spectra::axes_of(&data);
    spectrum.noise = spectro_dsp::noise::overall(&data).ok().map(|n| n.sigma);
    let command = Command::SpectrumShowVersion { spectrum: id.clone(), part: part.to_owned() };
    app.change(|desk| {
        desk.record(actor, command, why, |tx| {
            let text = text!("{} now shows “{}”", "{} zeigt jetzt „{}“"; spectrum.label, part);
            tx.put(spectrum);
            Ok(Done::new(text))
        })
    })
}

pub fn reference(
    app: &Arc<App>,
    actor: &Actor,
    why: Option<String>,
    id: &Id,
    dimension: u8,
    (from, to): (f64, f64),
    linked: bool,
) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    let spectrum = state.get::<Spectrum>(id).cloned().ok_or_else(|| Refusal::not_found(id))?;
    let d = usize::from(dimension);
    let axis = spectrum.axes.get(d).cloned().filter(|a| a.unit == "ppm").ok_or_else(|| {
        Refusal::invalid(text!("{} has no such shift axis.", "{} hat keine solche Verschiebungsachse."; spectrum.label))
    })?;
    let by = to - from;
    if !by.is_finite() || by.abs() > 20.0 {
        return Err(Refusal::invalid(text!(
            "A shift of {:.1} ppm is more than a reference can explain.",
            "Eine Verschiebung um {:.1} ppm ist mehr, als eine Referenz erklären kann.";
            by
        )));
    }
    let basis = format!("{from:.3} = {to:.3} ppm");
    let command = Command::SpectrumReference { spectrum: id.clone(), dimension, from, to, linked };
    app.change(|desk| {
        desk.record(actor, command, why, |tx| {
            let all: Vec<Spectrum> = tx.all::<Spectrum>().into_iter().cloned().collect();
            let mut moved: Vec<(Id, usize)> = Vec::new();
            for mut other in all {
                let mut touched = false;
                for (i, a) in other.axes.iter().enumerate() {
                    let this = other.id == *id && i == d;
                    if (this || (linked && a.unit == "ppm" && a.nucleus == axis.nucleus))
                        && let Some(offset) = other.reference.get_mut(i)
                    {
                        *offset += by;
                        moved.push((other.id.clone(), i));
                        touched = true;
                    }
                }
                if touched {
                    other.reference_basis = Some(basis.clone());
                    tx.put(other);
                }
            }
            // What was read off the spectra moves with them.
            for mut peak in tx.all::<Peak>().into_iter().cloned().collect::<Vec<_>>() {
                let mut touched = false;
                for (_, i) in moved.iter().filter(|(s, _)| *s == peak.spectrum) {
                    if let Some(v) = peak.at.get_mut(*i) {
                        *v += by;
                        touched = true;
                    }
                }
                if touched {
                    tx.put(peak);
                }
            }
            for mut range in tx.all::<Range>().into_iter().cloned().collect::<Vec<_>>() {
                if moved.iter().any(|(s, i)| *s == range.spectrum && *i == 0) {
                    range.from += by;
                    range.to += by;
                    tx.put(range);
                }
            }
            let spectrum_of = |tx: &desk_core::state::Transaction<'_>, peak: &Option<Id>| {
                peak.as_ref().and_then(|p| tx.get::<Peak>(p)).map(|p| p.spectrum.clone())
            };
            for mut atom in tx.all::<Atom>().into_iter().cloned().collect::<Vec<_>>() {
                let own = spectrum_of(tx, &atom.peak);
                if axis.nucleus.as_deref() == Some("1H") && linked && !atom.proton_shifts.is_empty() {
                    for s in &mut atom.proton_shifts {
                        *s += by;
                    }
                } else if own.is_some_and(|s| moved.iter().any(|(m, i)| *m == s && *i == 0)) {
                    atom.shift = atom.shift.map(|s| s + by);
                } else {
                    continue;
                }
                tx.put(atom);
            }
            let names = moved.len();
            Ok(Done::new(text!(
                "Referenced {} to {:.2} ppm; {} axes moved by {:+.3} ppm",
                "{} auf {:.2} ppm referenziert; {} Achsen um {:+.3} ppm verschoben";
                spectrum.label, to, names, by
            )))
        })
    })
}
