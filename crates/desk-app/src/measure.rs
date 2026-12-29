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
use spectro_dsp::integrals::{foot, integrate};
use spectro_dsp::multiplets::{Doubt, MultipletOptions, Reading, Remark};
use spectro_dsp::noise::Noise;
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

/// Lower than this a peak is not told from the noise.
const IN_THE_NOISE: f64 = 3.0;

/// What the measurement says against a peak somebody put at a place of their choice.
fn only_noise(loaded: &Loaded, snr: f64) -> Option<Text> {
    let hidden = marks::is_nmr(&loaded.data) && loaded.noise.sigma > 0.0 && snr < IN_THE_NOISE;
    hidden.then(|| text!("in the noise (S/N {:.1})", "im Rauschen (S/N {:.1})"; snr))
}

/// Top of the signal somebody points at. Refused where nothing stands out from the noise.
fn top_near(spectrum: &Spectrum, loaded: &Loaded, at: &[f64], reach: Option<&[f64]>) -> Result<Vec<f64>, Refusal> {
    if let (false, [one]) = (marks::is_nmr(&loaded.data), at) {
        return Ok(vec![marks::nearest(&loaded.data, *one)]);
    }
    // about what a pixel or two of the whole spectrum cover
    let usual = || loaded.data.axes.iter().map(|a| a.step.abs() * (a.size as f64 / 500.0).max(12.0)).collect();
    let reach: Vec<f64> = reach.map_or_else(usual, <[f64]>::to_vec);
    if reach.len() != at.len() || reach.iter().any(|r| !(r.is_finite() && *r >= 0.0)) {
        return Err(Refusal::invalid(text!(
            "The reach needs one distance in ppm for each dimension of the spectrum.",
            "Die Reichweite braucht für jede Dimension des Spektrums einen Abstand in ppm."
        )));
    }
    let found =
        spectro_dsp::summit::nearest(&loaded.data, at, &reach, loaded.noise).map_err(|e| dsp_refusal(spectrum, &e))?;
    if found.stands_out {
        return Ok(found.at);
    }
    Err(Refusal::invalid(text!(
        "Nothing at {} stands out from the noise (S/N {:.1}). Shift + click sets a signal all the same.",
        "Bei {} hebt sich nichts vom Rauschen ab (S/N {:.1}). Umschalt + Klick setzt trotzdem ein Signal.";
        shown(at, spectrum), found.snr
    )))
}

pub fn add(
    app: &Arc<App>,
    actor: &Actor,
    why: Option<String>,
    id: &Id,
    at: &[f64],
    snap: bool,
    reach: Option<&[f64]>,
) -> Result<Receipt, Refusal> {
    let (spectrum, loaded) = app.loaded(id)?;
    check_position(&spectrum, &loaded, at)?;
    let place = if snap { top_near(&spectrum, &loaded, at, reach)? } else { at.to_vec() };
    let height = height_at(&loaded.data, &place);
    let snr = loaded.noise.ratio(height);
    let hint = only_noise(&loaded, snr);
    let near = resolution_of(&loaded);
    let command = Command::PeaksAdd { spectrum: id.clone(), at: at.to_vec(), snap, reach: reach.map(<[f64]>::to_vec) };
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
            let said = match &hint {
                Some(hint) => Text::new(
                    format!("Added a peak at {} in {}, {}", shown(&place, &spectrum), spectrum.label, hint.en),
                    format!("Signal bei {} in {} gesetzt, {}", shown(&place, &spectrum), spectrum.label, hint.de),
                ),
                None => text!(
                    "Added a peak at {} in {}", "Signal bei {} in {} gesetzt"; shown(&place, &spectrum), spectrum.label
                ),
            };
            let peak = Peak {
                id: tx.new_id(Kind::Peak),
                spectrum: id.clone(),
                at: place.clone(),
                height,
                snr: Some(snr),
                width_hz: None,
                role: PeakRole::Signal,
                hint,
                origin: Origin::of(actor),
            };
            let created = vec![peak.id.clone()];
            tx.put(peak);
            Ok(Done::with(said, created))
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
    let snr = loaded.noise.ratio(peak.height);
    peak.snr = Some(snr);
    // what was said against the old place does not hold for the new one
    peak.hint = only_noise(&loaded, snr);
    peak.origin = Origin::of(actor);
    app.change(|desk| {
        desk.record(actor, Command::PeaksMove { peak: id.clone(), at: at.to_vec() }, why, |tx| {
            let to = shown(&peak.at, &spectrum);
            tx.put(peak);
            Ok(Done::new(text!("Moved a peak from {} to {}", "Signal von {} nach {} verschoben"; from, to)))
        })
    })
}

/// Area of a stretch in units of the data times ppm, and the line below the signal that was taken off, if there was a need.
fn area(
    spectrum: &Spectrum,
    data: &Dataset,
    noise: Noise,
    from: f64,
    to: f64,
) -> Result<(f64, Option<[f64; 2]>), Refusal> {
    let fail = |e: spectro_dsp::Error| dsp_refusal(spectrum, &e);
    let line = foot(data, from, to, noise).map_err(fail)?;
    let measured = integrate(data, from, to, line.unwrap_or_default()).map_err(fail)?;
    Ok((measured.area, line.map(|_| [measured.offset, measured.offset + measured.slope])))
}

/// The stretch of an integral that a new one would cover once more: at least half of the shorter one.
fn covered<'a>(ranges: &[&'a Range], spectrum: &Id, from: f64, to: f64) -> Option<&'a Range> {
    let common = |r: &Range| r.from.min(from) - r.to.max(to);
    let mine = ranges.iter().filter(|r| r.spectrum == *spectrum && common(r) >= 0.5 * (r.from - r.to).min(from - to));
    mine.copied().max_by(|a, b| common(a).total_cmp(&common(b)))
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
    let command = Command::RangesAdd { spectrum: id.clone(), from, to, protons };
    let (mut from, mut to) = (from.max(to), from.min(to));
    let state = app.state()?;
    let ranges: Vec<&Range> = state.all::<Range>().filter(|r| r.spectrum == *id).collect();
    if let Some(known) = covered(&ranges, id, from, to) {
        return Err(Refusal::invalid(text!(
            "{} to {} ppm is integrated already, as {} to {}. Change the limits of that integral instead, or its protons count twice.",
            "{} bis {} ppm ist schon integriert, als {} bis {}. Ändere die Grenzen dieses Integrals, sonst zählen seine Protonen doppelt.";
            ppm(from), ppm(to), ppm(known.from), ppm(known.to)
        )));
    }
    // What two stretches share would be counted twice as well.
    let asked = (from, to);
    for r in &ranges {
        if r.to < from && r.from > from {
            from = r.to;
        }
        if r.from > to && r.to < to {
            to = r.from;
        }
    }
    let shortened = (from, to) != asked;
    let (area, line) = area(&spectrum, &loaded.data, loaded.noise, from, to)?;
    app.change(|desk| {
        desk.record(actor, command, why, |tx| {
            // Without a number the scale of the integrals already there applies.
            let protons = protons.or_else(|| Some(scale_of(tx.all::<Range>(), id)? * area)).map(rounded);
            let range = Range {
                id: tx.new_id(Kind::Range),
                spectrum: id.clone(),
                from,
                to,
                area,
                line,
                protons: protons.filter(|n| *n > 0.0),
                multiplet: None,
                atoms: Vec::new(),
                origin: Origin::of(actor),
            };
            let created = vec![range.id.clone()];
            tx.put(range);
            let said = if shortened {
                text!(
                    "Integrated {} to {} ppm, up to the integral beside it",
                    "{} bis {} ppm integriert, bis an das Integral daneben"; ppm(from), ppm(to)
                )
            } else {
                text!("Integrated {} to {} ppm", "{} bis {} ppm integriert"; ppm(from), ppm(to))
            };
            Ok(Done::with(said, created))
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
        let (area, line) = area(spectrum, &loaded.data, loaded.noise, from, to)?;
        if area > 0.0 {
            list.push(Range {
                id: Id::from(""),
                spectrum: spectrum.id.clone(),
                from,
                to,
                area,
                line,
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
        let (area, line) = area(&spectrum, &loaded.data, loaded.noise, a, b)?;
        // the scale stays, so the number of protons goes with the area
        if range.area > 0.0 {
            range.protons = range.protons.map(|n| rounded(n * area / range.area)).filter(|n| *n > 0.0);
        }
        (range.area, range.line) = (area, line);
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

fn pattern_name(r: &Reading) -> String {
    let couplings: Vec<String> = r.couplings.iter().map(|j| format!("{j:.1}")).collect();
    if couplings.is_empty() { r.pattern.clone() } else { format!("{} ({} Hz)", r.pattern, couplings.join(", ")) }
}

/// Why a multiplet has no name.
fn doubt_text(doubt: &Doubt) -> Text {
    match doubt {
        Doubt::Nothing => text!("no line stands out from the noise", "keine Linie hebt sich vom Rauschen ab"),
        Doubt::TooManyLines { count } => text!(
            "{} lines, too many for a first-order pattern", "{} Linien, zu viele für ein Muster erster Ordnung"; count
        ),
        Doubt::Cut { at } => text!(
            "the stretch ends in the middle of a line, at {:.3} ppm; move this limit",
            "der Bereich endet mitten in einer Linie, bei {:.3} ppm; verschiebe diese Grenze"; at
        ),
        Doubt::Continues { at } => text!(
            "a line beside the stretch, at {:.3} ppm, seems to belong to it; move this limit",
            "eine Linie neben dem Bereich, bei {:.3} ppm, scheint dazuzugehören; verschiebe diese Grenze"; at
        ),
        Doubt::NoPattern => {
            text!("no first-order pattern fits the lines", "kein Muster erster Ordnung passt zu den Linien")
        }
        Doubt::Remainder { best, part } => text!(
            "the best pattern, {}, leaves {:.0} % of the curve unexplained",
            "das beste Muster, {}, lässt {:.0} % der Kurve unerklärt"; pattern_name(best), 100.0 * part
        ),
        Doubt::Faint { best } => text!(
            "{} would fit, but too many of its lines are lost in the noise",
            "{} würde passen, aber zu viele seiner Linien gehen im Rauschen unter"; pattern_name(best)
        ),
        Doubt::Rivals { first, second } => text!(
            "{} and {} fit equally well", "{} und {} passen gleich gut"; pattern_name(first), pattern_name(second)
        ),
        Doubt::Stray { best, at } => text!(
            "{} fits, but not the line at {:.3} ppm", "{} passt, aber nicht die Linie bei {:.3} ppm"; pattern_name(best), at
        ),
        Doubt::ManyNeighbours { count } => text!(
            "about {} equal neighbours, more than there are names for",
            "etwa {} gleiche Nachbarn, mehr, als es Namen gibt"; count
        ),
    }
}

/// What a named pattern lacks.
fn remark_text(remark: &Remark) -> Text {
    match remark {
        Remark::Outside { lines } => {
            let at = lines.iter().map(|l| format!("{l:.3}")).collect::<Vec<_>>().join(", ");
            if lines.len() == 1 {
                text!(
                    "a line at {} ppm lies outside the stretch and is not in the integral",
                    "eine Linie bei {} ppm liegt außerhalb des Bereichs und fehlt im Integral"; at
                )
            } else {
                text!(
                    "lines at {} ppm lie outside the stretch and are not in the integral",
                    "Linien bei {} ppm liegen außerhalb des Bereichs und fehlen im Integral"; at
                )
            }
        }
        Remark::Unseen { count, of } => text!(
            "{} ⟨line is|lines are⟩ too weak to be seen, of {} in all; the heights of the others tell their number",
            "{} ⟨Linie ist|Linien sind⟩ zu schwach, um sie zu sehen, von insgesamt {}; die Höhen der anderen verraten ihre Zahl";
            count, of
        ),
    }
}

pub fn range_analyse(app: &Arc<App>, actor: &Actor, why: Option<String>, id: &Id) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    let mut range = state.get::<Range>(id).cloned().ok_or_else(|| Refusal::not_found(id))?;
    let (spectrum, loaded) = app.loaded(&range.spectrum)?;
    let options = MultipletOptions { noise: Some(loaded.noise), usual_width: None };
    let m = spectro_dsp::multiplets::analyse(&loaded.data, range.from, range.to, &options)
        .map_err(|e| dsp_refusal(&spectrum, &e))?;
    let notes: Vec<Text> = m.doubt.iter().map(doubt_text).chain(m.remarks.iter().map(remark_text)).collect();
    let join = |of: fn(&Text) -> &str| notes.iter().map(of).collect::<Vec<_>>().join("; ");
    let note = (!notes.is_empty()).then(|| Text::new(join(|t| &t.en), join(|t| &t.de)));
    let couplings = m.couplings.iter().map(|j| format!("{j:.1} Hz")).collect::<Vec<_>>().join(", ");
    let distance = m.spacing.map(|d| text!("lines {:.1} Hz apart", "Linienabstand {:.1} Hz"; d));
    let say = |of: fn(&Text) -> &str| {
        let parts = [Some(couplings.as_str()), distance.as_ref().map(of), note.as_ref().map(of)];
        let parts: Vec<&str> = parts.into_iter().flatten().filter(|p| !p.is_empty()).collect();
        let more = if parts.is_empty() { String::new() } else { format!(", {}", parts.join("; ")) };
        format!("{} ppm: {}{more}", ppm(m.shift), m.pattern)
    };
    let text = Text::new(say(|t| &t.en), say(|t| &t.de));
    range.multiplet =
        Some(Multiplet { shift: m.shift, pattern: m.pattern, couplings: m.couplings, spacing: m.spacing, note });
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
        if let Ok((area, line)) = area(spectrum, &data, noise, range.from, range.to) {
            (range.area, range.line) = (area, line);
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
