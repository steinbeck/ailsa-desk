//! Commands that need the numbers of a spectrum: peaks, stretches, processing, referencing.

use crate::app::App;
use crate::solvents::{self, solvent_signal};
use crate::spectra::{Loaded, OWN, from_dsp, to_dsp};
use crate::{marks, place};
use desk_core::command::{Command, Region};
use desk_core::desk::Receipt;
use desk_core::exec::{Done, Refusal};
use desk_core::model::{Actor, Atom, Id, Kind, Multiplet, Origin, Peak, PeakRole, Range, Spectrum, Version};
use desk_core::text;
use desk_core::text::{Text, ppm};
use spectro_dsp::cross_peaks::{CrossHint, CrossOptions};
use spectro_dsp::integrals::Correction;
use spectro_dsp::peaks::{Hint, PeakOptions};
use spectro_io::Dataset;
use std::sync::Arc;

fn dsp_refusal(spectrum: &Spectrum, e: &spectro_dsp::Error) -> Refusal {
    let why = crate::words::said(&e.to_string());
    let text = desk_core::text::Text::new(
        format!("{}: {}.", spectrum.label, why.en),
        format!("{}: {}.", spectrum.label, why.de),
    );
    Refusal { code: "not_possible".into(), text }
}

fn hint_text(hint: &Hint) -> Text {
    match hint {
        Hint::Foot { of, .. } => text!("on the foot of the line at {}", "am Fuß der Linie bei {}"; ppm(*of)),
        Hint::Shoulder { of } => text!("shoulder of the line at {}", "Schulter der Linie bei {}"; ppm(*of)),
        Hint::CarbonSatellite { of, j_hz, .. } => text!(
            "fits a 13C satellite of the line at {} (J {:.0} Hz)",
            "passt zu einem 13C-Satelliten der Linie bei {} (J {:.0} Hz)";
            ppm(*of), j_hz
        ),
        Hint::Edge => text!("at the edge of the spectrum", "am Rand des Spektrums"),
    }
}

pub fn cross_hint_text(hint: &CrossHint) -> Text {
    match hint {
        CrossHint::Satellite { of, j_hz } => text!(
            "one-bond satellite of the proton at {} ({:.0} Hz)",
            "Einbindungs-Satellit des Protons bei {} ({:.0} Hz)";
            ppm(*of), j_hz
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

/// Peaks above a multiple of the noise with what speaks against each of them. Nothing is recorded; the ids are empty.
pub fn find(
    app: &App,
    id: &Id,
    min_snr: f64,
    region: Option<&Region>,
) -> Result<(Spectrum, Arc<Loaded>, Vec<Peak>), Refusal> {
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
    let solvent = solvents::solvent_of(&spectrum, &state);
    let with = format!("S/N ≥ {min_snr}");
    let found: Vec<Peak> = if !marks::is_nmr(&loaded.data) {
        let range = region.and_then(|r| r.first()).map(|[a, b]| (*a, *b));
        marks::find(&loaded.data, loaded.noise, min_snr, range, 600)
            .map_err(|e| dsp_refusal(&spectrum, &e))?
            .into_iter()
            .map(|m| Peak {
                id: Id::from(""),
                spectrum: id.clone(),
                at: vec![m.at],
                height: m.height,
                snr: Some(m.snr),
                width_hz: None,
                role: PeakRole::Signal,
                hint: None,
                origin: Origin::computed("peak search", with.clone()),
            })
            .collect()
    } else if loaded.data.dimensions() == 1 {
        let options = PeakOptions {
            min_snr,
            range: region.and_then(|r| r.first()).map(|[a, b]| (*a, *b)),
            noise: Some(loaded.noise),
            limit: 600,
            ..PeakOptions::default()
        };
        let nucleus = loaded.data.axes.first().and_then(|a| a.nucleus.clone());
        let lines = spectro_dsp::peaks::pick(&loaded.data, &options).map_err(|e| dsp_refusal(&spectrum, &e))?;
        let multiplets = if nucleus.as_deref() == Some("13C") {
            let mhz = loaded.data.axes.first().and_then(|a| a.reference_mhz).unwrap_or(0.0);
            let places: Vec<(f64, f64)> = lines.iter().map(|p| (p.position, p.height)).collect();
            solvents::multiplets(solvent.as_deref(), &places, mhz)
        } else {
            Vec::new()
        };
        lines
            .into_iter()
            .map(|p| {
                let by_pattern = multiplets.iter().find(|m| (m.middle - p.position).abs() <= m.half_width);
                let solvent = match by_pattern {
                    Some(m) => Some((m.of.to_owned(), m.usual)),
                    // where the pattern was found elsewhere, its usual place is free for the substance
                    None => solvent_signal(solvent.as_deref(), nucleus.as_deref(), p.position)
                        .filter(|(_, at)| !multiplets.iter().any(|m| m.usual == *at)),
                };
                let hint = p.hints.first().map(hint_text);
                let (role, hint) = match (solvent, hint) {
                    (Some((name, at)), _) => (
                        PeakRole::Solvent,
                        Some(text!("where {} has its signal ({})", "wo {} sein Signal hat ({})"; name, ppm(at))),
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
    Ok((spectrum, loaded, found))
}

pub fn pick(
    app: &Arc<App>,
    actor: &Actor,
    why: Option<String>,
    id: &Id,
    min_snr: f64,
    region: Option<&Region>,
) -> Result<Receipt, Refusal> {
    let (spectrum, loaded, found) = find(app, id, min_snr, region)?;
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
                    "{}: {} ⟨peak|peaks⟩ above {:.0} times the noise", "{}: {} ⟨Signal|Signale⟩ über dem {:.0}-Fachen des Rauschens";
                    spectrum.label, n, min_snr
                ),
                created,
            ))
        })
    })
}

/// Distance below which two positions count as the same peak: two points of each axis.
fn resolution_of(loaded: &Loaded) -> Vec<f64> {
    if loaded.data.x.is_some() {
        // Peaks of a mass spectrum differ by far less than the mean distance of its points.
        return loaded.data.axes.iter().map(|a| a.step.abs() * a.size as f64 * 1e-6).collect();
    }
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
    // The top lies between the points: a parabola through the three highest finds it.
    (0..here.len())
        .map(|d| {
            let side = |up: bool| {
                let mut next = here.clone();
                next[d] = if up { next[d] + 1 } else { next[d].checked_sub(1)? };
                (next[d] < data.axes[d].size).then(|| value(&next) * sign)
            };
            let middle = value(&here) * sign;
            let shift = match (side(false), side(true)) {
                (Some(a), Some(c)) if a - 2.0 * middle + c < 0.0 => 0.5 * (a - c) / (a - 2.0 * middle + c),
                _ => 0.0,
            };
            data.axes[d].value(here[d] as f64 + shift.clamp(-0.5, 0.5))
        })
        .collect()
}

fn height_at(data: &Dataset, at: &[f64]) -> f64 {
    let flat = at.iter().zip(&data.axes).enumerate().fold(0usize, |sum, (d, (v, a))| {
        sum * a.size + place::index(data, d, *v).round().clamp(0.0, a.size.saturating_sub(1) as f64) as usize
    });
    data.block.re.get(flat).copied().unwrap_or(0.0)
}

fn check_position(spectrum: &Spectrum, loaded: &Loaded, at: &[f64]) -> Result<(), Refusal> {
    let fits = at.len() == loaded.data.dimensions()
        && at
            .iter()
            .zip(&loaded.data.axes)
            .enumerate()
            .all(|(d, (v, a))| (-0.5..=a.size as f64 - 0.5).contains(&place::index(&loaded.data, d, *v)));
    if fits {
        return Ok(());
    }
    Err(Refusal::invalid(text!(
        "This position lies outside {}.", "Diese Position liegt außerhalb von {}."; spectrum.label
    )))
}

/// As many digits as the instrument means: four for m/z, none for wavenumbers.
fn shown(at: &[f64], spectrum: &Spectrum) -> String {
    let digits = match spectrum.axes.first().map(|a| a.unit.as_str()) {
        Some("m/z") => 4,
        Some("1/cm") => 0,
        _ => 2,
    };
    at.iter().map(|v| format!("{v:.digits$}")).collect::<Vec<_>>().join(" / ")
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
    let place = match (snap, at) {
        (true, [one]) if !marks::is_nmr(&loaded.data) => vec![marks::nearest(&loaded.data, *one)],
        (true, _) => climb(&loaded.data, at),
        (false, _) => at.to_vec(),
    };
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
                    "There is already a peak at {}.", "Bei {} gibt es schon ein Signal."; shown(&known.at, &spectrum)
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
                text!("Added a peak at {} in {}", "Signal bei {} in {} gesetzt"; shown(&place, &spectrum), spectrum.label),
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
    let from = shown(&peak.at, &spectrum);
    peak.at = at.to_vec();
    peak.height = height_at(&loaded.data, at);
    peak.snr = Some(loaded.noise.ratio(peak.height));
    peak.origin = Origin::of(actor);
    app.change(|desk| {
        desk.record(actor, Command::PeaksMove { peak: id.clone(), at: at.to_vec() }, why, |tx| {
            let to = shown(&peak.at, &spectrum);
            tx.put(peak);
            Ok(Done::new(text!("Moved a peak from {} to {}", "Signal von {} nach {} verschoben"; from, to)))
        })
    })
}

/// Area of a stretch in units of the data times ppm.
fn area(spectrum: &Spectrum, data: &Dataset, from: f64, to: f64) -> Result<f64, Refusal> {
    spectro_dsp::integrals::integrate(data, from, to, Correction::None)
        .map(|i| i.area)
        .map_err(|e| dsp_refusal(spectrum, &e))
}

/// Protons per area, from the integrals of a spectrum that have a number.
fn scale_of(ranges: Vec<&Range>, spectrum: &Id) -> Option<f64> {
    let known = ranges.into_iter().filter(|r| r.spectrum == *spectrum && r.area > 0.0);
    let (protons, area) =
        known.filter_map(|r| Some((r.protons?, r.area))).fold((0.0, 0.0), |(p, a), (q, b)| (p + q, a + b));
    (area > 0.0 && protons > 0.0).then_some(protons / area)
}

fn rounded(protons: f64) -> f64 {
    (protons * 100.0).round() / 100.0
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
    let area = area(&spectrum, &loaded.data, from, to)?;
    let command = Command::RangesAdd { spectrum: id.clone(), from, to, protons };
    app.change(|desk| {
        desk.record(actor, command, why, |tx| {
            // Without a number the scale of the integrals already there applies.
            let protons = protons.or_else(|| Some(scale_of(tx.all::<Range>(), id)? * area)).map(rounded);
            let range = Range {
                id: tx.new_id(Kind::Range),
                spectrum: id.clone(),
                from: from.max(to),
                to: from.min(to),
                area,
                protons: protons.filter(|n| *n > 0.0),
                multiplet: None,
                atoms: Vec::new(),
                origin: Origin::of(actor),
            };
            let created = vec![range.id.clone()];
            tx.put(range);
            Ok(Done::with(
                text!("Integrated {} to {} ppm", "{} bis {} ppm integriert"; ppm(from.max(to)), ppm(from.min(to))),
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
        let area = area(spectrum, &loaded.data, from, to)?;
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
            r.protons = Some(rounded(r.area / whole * f64::from(n)));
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
    let solvent = solvents::solvent_of(&spectrum, &state);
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
            Ok(Done::with(
                text!("{}: {} ⟨integral|integrals⟩", "{}: {} ⟨Integral|Integrale⟩"; spectrum.label, n),
                created,
            ))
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
        range.area = area(&spectrum, &loaded.data, a, b)?;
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
            let text = text!("Changed the integral at {} ppm", "Integral bei {} ppm geändert"; ppm((range.from + range.to) / 2.0));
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
    let text = text!("{} ppm: {} {}", "{} ppm: {} {}"; ppm(m.shift), m.pattern, m
        .couplings.iter().map(|j| format!("{j:.1} Hz")).collect::<Vec<_>>().join(", "));
    range.multiplet = Some(Multiplet { shift: m.shift, pattern: m.pattern, couplings: m.couplings });
    app.change(|desk| {
        desk.record(actor, Command::RangesAnalyse { range: id.clone() }, why, |tx| {
            tx.put(range);
            Ok(Done::new(text))
        })
    })
}

/// Heights and areas are in units of the data. Another version of the same measurement has other units, so everything read
/// off the spectrum is measured again at its place; what people said about it stays.
fn measure_again(tx: &mut desk_core::state::Transaction<'_>, spectrum: &Spectrum, data: &Dataset) {
    let mut data = data.clone();
    for (axis, offset) in data.axes.iter_mut().zip(&spectrum.reference) {
        axis.first += offset;
    }
    let noise = marks::noise(&data);
    for mut peak in tx.all::<Peak>().into_iter().filter(|p| p.spectrum == spectrum.id).cloned().collect::<Vec<_>>() {
        if peak.at.len() == data.dimensions() {
            peak.height = height_at(&data, &peak.at);
            peak.snr = Some(noise.ratio(peak.height));
            tx.put(peak);
        }
    }
    for mut range in tx.all::<Range>().into_iter().filter(|r| r.spectrum == spectrum.id).cloned().collect::<Vec<_>>() {
        if let Ok(area) = area(spectrum, &data, range.from, range.to) {
            range.area = area;
            tx.put(range);
        }
    }
}

/// Axes and noise of a spectrum after it was processed anew.
fn put_version(
    tx: &mut desk_core::state::Transaction<'_>,
    mut spectrum: Spectrum,
    recipe: desk_core::model::Recipe,
    doubt: Option<Text>,
    made: &Dataset,
) {
    let version = Version { part: OWN.into(), raw: false, recipe: Some(recipe), doubt };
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
    measure_again(tx, &spectrum, made);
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
            // whoever chose these settings has seen what they do
            put_version(tx, spectrum, recipe.clone(), None, &made);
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
    let phased = crate::phase::phase(&unphased, &mut recipe, &|| app.vendor_of(&spectrum));
    if let Some(e) = phased.failure {
        return Err(fail(e));
    }
    let made = spectro_dsp::process(&raw, &recipe).map_err(fail)?;
    let recipe = from_dsp(&recipe);
    app.change(|desk| {
        desk.record(actor, Command::SpectrumAutoPhase { spectrum: id.clone() }, why, |tx| {
            let mut text = text!("Phased {} automatically", "{} automatisch phasiert"; spectrum.label);
            if let Some(more) = phased.doubt.as_ref().or(phased.note.as_ref()) {
                text = Text::new(format!("{}: {}", text.en, more.en), format!("{}: {}", text.de, more.de));
            }
            put_version(tx, spectrum.clone(), recipe, phased.doubt.clone(), &made);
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
    let mut index = spectrum.versions.iter().position(|v| v.part == part);
    if index.is_none() && crate::spectra::is_of_run(part) && app.read_version(&spectrum, part).is_ok() {
        // One entry is enough for the single spectra of a run, however many are looked at.
        let entry = Version { part: part.to_owned(), raw: false, recipe: None, doubt: None };
        index = spectrum.versions.iter().position(|v| crate::spectra::is_of_run(&v.part));
        match index.and_then(|i| spectrum.versions.get_mut(i)) {
            Some(slot) => *slot = entry,
            None => {
                spectrum.versions.push(entry);
                index = Some(spectrum.versions.len() - 1);
            }
        }
    }
    let Some(index) = index else {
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
    spectrum.noise = Some(marks::noise(&data).sigma).filter(|s| *s > 0.0);
    let command = Command::SpectrumShowVersion { spectrum: id.clone(), part: part.to_owned() };
    app.change(|desk| {
        desk.record(actor, command, why, |tx| {
            let text = text!("{} now shows “{}”", "{} zeigt jetzt „{}“"; spectrum.label, part);
            measure_again(tx, &spectrum, &data);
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
                "Referenced {} to {} ppm; {} axes moved by {:+.3} ppm",
                "{} auf {} ppm referenziert; {} Achsen um {:+.3} ppm verschoben";
                spectrum.label, ppm(to), names, by
            )))
        })
    })
}
