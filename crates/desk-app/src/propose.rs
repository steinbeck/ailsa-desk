//! Proposals for atoms and links, worked out from the spectra.
//!
//! Everything here is counting and comparing. Each proposal says what it rests on, and what the spectra do not exclude
//! stays open. Nobody has to accept anything: a proposal is an entry like any other, marked as computed.

use crate::app::App;
use crate::measure::{self, cross_hint_text};
use crate::spectra::Loaded;
use case_engine::formula::Formula;
use desk_core::command::Command;
use desk_core::desk::Receipt;
use desk_core::exec::{Done, Refusal, next_label};
use desk_core::model::{
    Actor, Atom, Choice, Hybrid, Id, Kind, Link, LinkKind, LinkStatus, Origin, Peak, PeakRole, Spectrum, SpectrumKind,
};
use desk_core::state::{State, Transaction};
use desk_core::text;
use desk_core::text::Text;
use spectro_dsp::cross_peaks::{CrossHint, CrossOptions, CrossPeak, Guide, Known};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A correlation weaker than this part of the strongest one of the same proton is held back at first: it may well span
/// four bonds. The strength of a correlation depends on the coupling, not on the distance, so this is a hint to look,
/// not a rule of chemistry.
const WEAK: f64 = 0.4;

fn of_kind(state: &State, kinds: &[SpectrumKind]) -> Option<Spectrum> {
    kinds.iter().find_map(|k| state.all::<Spectrum>().find(|s| s.kind == *k)).cloned()
}

fn first(text: Text) -> Refusal {
    Refusal { code: "first".into(), text }
}

/// Largest value within a distance of a position in a 1D spectrum, with sign, as a multiple of the noise.
fn line_near(loaded: &Loaded, ppm: f64, tolerance: f64) -> Option<f64> {
    let axis = loaded.data.axes.first()?;
    let (a, b) = (axis.index(ppm - tolerance), axis.index(ppm + tolerance));
    let from = a.min(b).floor().max(0.0) as usize;
    let to = (a.max(b).ceil().max(0.0) as usize).min(axis.size.checked_sub(1)?);
    let values = loaded.data.block.re.get(from..=to)?;
    let most = values.iter().copied().fold(0.0f64, |m, v| if v.abs() > m.abs() { v } else { m });
    let ratio = loaded.noise.ratio(most);
    (ratio >= 6.0).then_some(ratio * most.signum())
}

/// What the spectra say about one carbon.
struct Evidence {
    peak: Peak,
    hydrogens: Vec<u8>,
    basis: Text,
    protons: Vec<CrossPeak>,
}

fn join(a: &Text, b: &Text) -> Text {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b.clone(),
        (_, true) => a.clone(),
        _ => Text::new(format!("{}; {}", a.en, b.en), format!("{}; {}", a.de, b.de)),
    }
}

fn keep(list: &mut Vec<u8>, allowed: &[u8]) -> bool {
    let left: Vec<u8> = list.iter().copied().filter(|h| allowed.contains(h)).collect();
    // Contradicting evidence changes nothing; the reader of the basis sees both.
    let fits = !left.is_empty();
    if fits {
        *list = left;
    }
    fits
}

fn hybrid_of(ppm: f64, hydrogens: &[u8]) -> (Vec<Hybrid>, Text) {
    let shown = format!("{ppm:.1} ppm");
    if hydrogens == [3] {
        (vec![Hybrid::Sp3], text!("a methyl group", "eine Methylgruppe"))
    } else if ppm >= 114.0 {
        (vec![Hybrid::Sp2], text!("{} is typical of sp2 carbon", "{} ist typisch für sp2-Kohlenstoff"; shown))
    } else if ppm > 88.0 {
        (
            vec![Hybrid::Sp2, Hybrid::Sp3],
            text!(
                "at {} an sp2 carbon is possible as well as an sp3 carbon with two oxygens",
                "bei {} kommt sp2-Kohlenstoff ebenso infrage wie sp3-Kohlenstoff mit zwei Sauerstoffen"; shown
            ),
        )
    } else if ppm > 64.0 && !hydrogens.contains(&2) {
        (
            vec![Hybrid::Sp3],
            text!("{} is typical of sp3 carbon next to O; an alkyne would lie here too",
                  "{} ist typisch für sp3-Kohlenstoff neben O; auch ein Alkin läge hier"; shown),
        )
    } else {
        (vec![Hybrid::Sp3], text!("{} is typical of sp3 carbon", "{} ist typisch für sp3-Kohlenstoff"; shown))
    }
}

/// Resolution really measured in the indirect dimension, in ppm.
pub fn indirect_resolution(app: &App, spectrum: &Spectrum) -> Option<f64> {
    let raw = app.raw_version(spectrum).ok()?;
    spectro_dsp::resolution::measured(&raw).ok()?.first()?.ppm
}

pub fn atoms(app: &Arc<App>, actor: &Actor, why: Option<String>) -> Result<Receipt, Refusal> {
    let mut state = app.state()?;
    let formula = Formula::parse(&state.sample().formula)
        .map_err(|_| first(text!("Enter the molecular formula first.", "Bitte zuerst die Summenformel eingeben.")))?;
    let carbon = of_kind(&state, &[SpectrumKind::Carbon, SpectrumKind::Apt]).ok_or_else(|| {
        first(text!(
            "There is no 13C spectrum. Add the atoms by hand.",
            "Es gibt kein 13C-Spektrum. Bitte die Atome von Hand anlegen."
        ))
    })?;
    if !state.all::<Peak>().any(|p| p.spectrum == carbon.id) {
        measure::pick(app, actor, why.clone(), &carbon.id, 8.0, None)?;
        state = app.state()?;
    }
    let mut signals: Vec<Peak> =
        state.all::<Peak>().filter(|p| p.spectrum == carbon.id && p.role == PeakRole::Signal).cloned().collect();
    signals.sort_by(|a, b| b.at.first().unwrap_or(&0.0).total_cmp(a.at.first().unwrap_or(&0.0)));
    let wanted = formula.count("C") as usize;
    if signals.is_empty() {
        return Err(first(text!(
            "No signal is marked in {}.", "In {} ist kein Signal markiert."; carbon.label
        )));
    }
    if signals.len() > wanted {
        let mut weak: Vec<&Peak> = signals.iter().collect();
        weak.sort_by(|a, b| a.height.abs().total_cmp(&b.height.abs()));
        let names: Vec<String> =
            weak.iter().take(signals.len() - wanted).map(|p| format!("{:.2}", p.at.first().unwrap_or(&0.0))).collect();
        return Err(first(text!(
            "{} has {} signals, the formula {} carbons. The weakest are {}. Mark what does not belong to the substance as impurity or artefact.",
            "{} hat {} Signale, die Formel {} Kohlenstoffe. Die schwächsten sind {}. Bitte markieren, was nicht zur Substanz gehört (Verunreinigung oder Artefakt).";
            carbon.label, signals.len(), wanted, names.join(", ")
        )));
    }
    let mut found: Vec<Evidence> = signals
        .into_iter()
        .map(|peak| Evidence { peak, hydrogens: vec![0, 1, 2, 3], basis: Text::default(), protons: Vec::new() })
        .collect();
    let hsqc = of_kind(&state, &[SpectrumKind::Hsqc, SpectrumKind::Hmqc]);
    read_dept(app, &state, &carbon, &mut found)?;
    let mut blur = 0.0;
    if let Some(hsqc) = &hsqc {
        blur = read_hsqc(app, hsqc, &mut found)?;
    }
    for e in &mut found {
        let ppm = e.peak.at.first().copied().unwrap_or(0.0);
        if ppm >= 114.0 && e.hydrogens.contains(&3) && e.hydrogens.len() > 1 {
            // An sp2 carbon has a double bond and at least one more neighbour besides.
            keep(&mut e.hydrogens, &[0, 1, 2]);
        }
    }
    read_integrals(app, &state, &formula, blur, &mut found)?;
    balance(&formula, &mut found);

    let missing = wanted - found.len();
    app.change(|desk| {
        desk.record(actor, Command::AtomsPropose {}, why, |tx| {
            let mut created = Vec::new();
            clear_computed(tx, hsqc.as_ref());
            let mut carriers = 0u32;
            let mut all_decided = missing == 0;
            for e in found {
                let id = put_carbon(tx, &e);
                let atom = tx.get::<Atom>(&id).cloned();
                match atom.as_ref().and_then(|a| a.hydrogens.decided()) {
                    Some(h) => carriers += u32::from(h),
                    None => all_decided = false,
                }
                if let Some(hsqc) = &hsqc {
                    for cross in &e.protons {
                        put_one_bond(tx, hsqc, &id, cross);
                    }
                }
                created.push(id);
            }
            let left = formula.count("H").saturating_sub(carriers);
            put_others(tx, &formula, all_decided.then_some(left), &mut created);
            let n = created.len();
            let mut text = text!("Proposed {} atoms", "{} Atome vorgeschlagen"; n);
            if missing > 0 {
                let more = text!(
                    "; {} carbon(s) without a signal of their own: equivalent, hidden or too weak",
                    "; {} Kohlenstoff(e) ohne eigenes Signal: gleichwertig, verdeckt oder zu schwach"; missing
                );
                text = Text::new(text.en + &more.en, text.de + &more.de);
            }
            Ok(Done::with(text, created))
        })
    })
}

fn read_dept(app: &Arc<App>, state: &State, carbon: &Spectrum, found: &mut [Evidence]) -> Result<(), Refusal> {
    // CH and CH3 point one way, CH2 the other; APT adds the quaternary carbons on the side of CH2.
    if let Some(dept) = of_kind(state, &[SpectrumKind::Dept135]) {
        let (_, loaded) = app.loaded(&dept.id)?;
        for e in found.iter_mut() {
            let ppm = e.peak.at.first().copied().unwrap_or(0.0);
            let (allowed, basis): (&[u8], Text) = match line_near(&loaded, ppm, 0.12) {
                Some(r) if r > 0.0 => (&[1, 3], text!("positive in {}", "positiv im {}"; dept.label)),
                Some(_) => (&[2], text!("negative in {}", "negativ im {}"; dept.label)),
                None => (&[0], text!("missing in {}", "fehlt im {}"; dept.label)),
            };
            keep(&mut e.hydrogens, allowed);
            e.basis = join(&e.basis, &basis);
        }
    } else if carbon.kind == SpectrumKind::Apt {
        for e in found.iter_mut() {
            let (allowed, basis): (&[u8], Text) = if e.peak.height > 0.0 {
                (&[0, 2], text!("positive in {}", "positiv im {}"; carbon.label))
            } else {
                (&[1, 3], text!("negative in {}", "negativ im {}"; carbon.label))
            };
            keep(&mut e.hydrogens, allowed);
            e.basis = join(&e.basis, &basis);
        }
    }
    if let Some(dept) = of_kind(state, &[SpectrumKind::Dept90]) {
        let (_, loaded) = app.loaded(&dept.id)?;
        for e in found.iter_mut() {
            let ppm = e.peak.at.first().copied().unwrap_or(0.0);
            if line_near(&loaded, ppm, 0.12).is_some() {
                keep(&mut e.hydrogens, &[1]);
                e.basis = join(&e.basis, &text!("seen in {}", "sichtbar im {}"; dept.label));
            } else if keep(&mut e.hydrogens, &[0, 2, 3]) {
                e.basis = join(&e.basis, &text!("missing in {}", "fehlt im {}"; dept.label));
            }
        }
    }
    Ok(())
}

/// Reads the one-bond correlations. Returns how far apart two carbons must be for their cross-peaks to be separate.
fn read_hsqc(app: &Arc<App>, hsqc: &Spectrum, found: &mut [Evidence]) -> Result<f64, Refusal> {
    let (_, loaded) = app.loaded(&hsqc.id)?;
    let options = CrossOptions { min_snr: 8.0, limit: 300, ..CrossOptions::default() };
    let peaks = spectro_dsp::cross_peaks::pick(&loaded.data, &options)
        .map_err(|e| Refusal { code: "not_possible".into(), text: text!("{}: {}.", "{}: {}."; hsqc.label, e) })?
        .peaks;
    let step = loaded.data.axes.first().map_or(0.5, |a| a.step.abs());
    let blur = indirect_resolution(app, hsqc).unwrap_or(step * 3.0);
    let tolerance = blur.clamp(0.3, 1.6) * 0.6;
    for cross in peaks {
        if cross.hints.iter().any(|h| matches!(h, CrossHint::Streak | CrossHint::Foot { .. } | CrossHint::Bulge { .. }))
        {
            continue;
        }
        // Among carbons that can carry hydrogen the nearest one.
        let nearest = found
            .iter_mut()
            .filter(|e| e.hydrogens.iter().any(|h| *h > 0))
            .map(|e| ((e.peak.at.first().copied().unwrap_or(0.0) - cross.at[0]).abs(), e))
            .filter(|(d, _)| *d <= tolerance)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, e)) = nearest {
            e.protons.push(cross);
        }
    }
    // Sign of an edited HSQC: CH3 and sp2 CH point the way of CH.
    let edited = hsqc.edited == Some(true)
        && found.iter().flat_map(|e| &e.protons).any(|p| p.height < 0.0)
        && found.iter().flat_map(|e| &e.protons).any(|p| p.height > 0.0);
    for e in found.iter_mut() {
        e.protons.sort_by(|a, b| b.height.abs().total_cmp(&a.height.abs()));
        let most = e.protons.first().map_or(0.0, |p| p.height.abs());
        e.protons.retain(|p| p.height.abs() >= 0.12 * most);
        let Some(strongest) = e.protons.first() else {
            if keep(&mut e.hydrogens, &[0]) {
                e.basis = join(&e.basis, &text!("no cross-peak in {}", "kein Kreuzsignal im {}"; hsqc.label));
            }
            continue;
        };
        let at = strongest.at[1];
        keep(&mut e.hydrogens, &[1, 2, 3]);
        e.basis = join(&e.basis, &text!("cross-peak at {:.2} in {}", "Kreuzsignal bei {:.2} im {}"; at, hsqc.label));
        if edited {
            let (allowed, basis): (&[u8], Text) = if strongest.height > 0.0 {
                (&[1, 3], text!("with the sign of CH and CH3", "mit dem Vorzeichen von CH und CH3"))
            } else {
                (&[2], text!("with the sign of CH2", "mit dem Vorzeichen von CH2"))
            };
            keep(&mut e.hydrogens, allowed);
            e.basis = join(&e.basis, &basis);
        }
        let most_shifts = if e.hydrogens == [2] || e.hydrogens.len() > 2 { 2 } else { 1 };
        e.protons.truncate(most_shifts);
        e.protons.sort_by(|a, b| b.at[1].total_cmp(&a.at[1]));
    }
    Ok(blur)
}

/// Finds protons whose cross-peak is hidden under that of a neighbouring carbon.
///
/// If a stretch of the 1H spectrum holds more hydrogens than were assigned to it, and just one CH2 nearby still lacks its
/// second proton, that proton lies here.
fn find_hidden(ranges: &[desk_core::model::Range], blur: f64, found: &mut [Evidence]) {
    for range in ranges {
        let Some(n) = range.protons else { continue };
        let holds = |s: f64| s <= range.from + 0.012 && s >= range.to - 0.012;
        let mut assigned = 0.0;
        let mut open = false;
        let mut here: Option<CrossPeak> = None;
        for e in found.iter() {
            let inside: Vec<&CrossPeak> = e.protons.iter().filter(|p| holds(p.at[1])).collect();
            if inside.is_empty() {
                continue;
            }
            match e.hydrogens.as_slice() {
                [2] if e.protons.len() == 2 => assigned += inside.len() as f64,
                [h] => assigned += f64::from(*h),
                _ => open = true,
            }
            here = inside.first().map(|p| (*p).clone());
        }
        let (false, Some(peak)) = (open, here) else { continue };
        if !(0.6..=1.45).contains(&(n - assigned)) {
            continue;
        }
        let mut lacking = found.iter_mut().filter(|e| {
            let ppm = e.peak.at.first().copied().unwrap_or(0.0);
            e.hydrogens == [2]
                && e.protons.len() == 1
                && !e.protons.iter().any(|p| holds(p.at[1]))
                && (ppm - peak.at[0]).abs() <= blur
        });
        if let (Some(e), None) = (lacking.next(), lacking.next()) {
            let shift = peak.at[1];
            e.protons.push(peak);
            e.protons.sort_by(|a, b| b.at[1].total_cmp(&a.at[1]));
            e.basis = join(
                &e.basis,
                &text!(
                    "second proton at {:.2}: the integral there is {:.1} H and the cross-peaks of neighbouring carbons overlap",
                    "zweites Proton bei {:.2}: Das Integral dort beträgt {:.1} H, und die Kreuzsignale benachbarter Kohlenstoffe überlagern sich";
                    shift, n
                ),
            );
        }
    }
}

/// CH or CH3 from the integrals.
///
/// A stretch of the 1H spectrum may hold the protons of several carbons. Of all ways to share its hydrogens among them
/// only those count that agree with its area; what is the same in all of them is taken over.
fn read_integrals(
    app: &Arc<App>,
    state: &State,
    formula: &Formula,
    blur: f64,
    found: &mut [Evidence],
) -> Result<(), Refusal> {
    let Some(proton) = of_kind(state, &[SpectrumKind::Proton]) else { return Ok(()) };
    let (spectrum, loaded) = app.loaded(&proton.id)?;
    let solvent = spectrum.solvent.clone().or_else(|| state.sample().solvent);
    let ranges = measure::stretches(&spectrum, &loaded, solvent.as_deref(), 12.0, Some(formula.count("H")))?;
    if blur > 0.0 {
        find_hidden(&ranges, blur, found);
    }
    for range in ranges {
        let Some(n) = range.protons else { continue };
        // Carbon and how many hydrogens it may put into this stretch.
        let mut here: Vec<(usize, Vec<u8>)> = Vec::new();
        for (i, e) in found.iter().enumerate() {
            let shifts: Vec<f64> = e.protons.iter().map(|p| p.at[1]).collect();
            let inside = shifts.iter().filter(|s| **s <= range.from + 0.012 && **s >= range.to - 0.012).count();
            if inside == 0 {
                continue;
            }
            // The two protons of a CH2 may lie in different stretches.
            let share = |h: u8| if h == 2 && shifts.len() == 2 { u8::try_from(inside).unwrap_or(2) } else { h };
            here.push((i, e.hydrogens.iter().map(|h| share(*h)).collect()));
        }
        if here.is_empty() || here.len() > 6 {
            continue;
        }
        let mut ways: Vec<Vec<usize>> = vec![Vec::new()];
        for (_, options) in &here {
            ways = ways
                .into_iter()
                .flat_map(|w| (0..options.len()).map(move |k| w.iter().copied().chain([k]).collect()))
                .collect();
        }
        let slack = (0.16 * n).max(0.45);
        ways.retain(|w| {
            let sum: f64 = w.iter().zip(&here).map(|(k, (_, o))| f64::from(o.get(*k).copied().unwrap_or(0))).sum();
            (sum - n).abs() <= slack
        });
        let Some(first) = ways.first().cloned() else { continue };
        for (place, (i, _)) in here.iter().enumerate() {
            let same = first.get(place).filter(|k| ways.iter().all(|w| w.get(place) == Some(k))).copied();
            if let (Some(k), Some(e)) = (same, found.get_mut(*i))
                && e.hydrogens.len() > 1
                && let Some(h) = e.hydrogens.get(k).copied()
            {
                e.hydrogens = vec![h];
                let basis = if here.len() == 1 {
                    text!("integral {:.1} H", "Integral {:.1} H"; n)
                } else {
                    text!(
                        "integral {:.1} H shared by {} carbons", "Integral {:.1} H, auf {} Kohlenstoffe verteilt"; n, here.len()
                    )
                };
                e.basis = join(&e.basis, &basis);
            }
        }
    }
    Ok(())
}

/// If only one way of answering the open questions gives the hydrogens of the formula, that is the answer.
fn balance(formula: &Formula, found: &mut [Evidence]) {
    let least: u32 = found.iter().map(|e| u32::from(e.hydrogens.iter().copied().min().unwrap_or(0))).sum();
    if formula.count("C") as usize != found.len() || least < formula.count("H") {
        return;
    }
    for e in found.iter_mut().filter(|e| e.hydrogens.len() > 1) {
        let smallest = e.hydrogens.iter().copied().min().unwrap_or(0);
        e.hydrogens = vec![smallest];
        e.basis = join(
            &e.basis,
            &text!("no more hydrogen left in the formula", "die Formel hat keinen Wasserstoff mehr übrig"),
        );
    }
}

/// Removes earlier proposals that nobody has touched since, together with what was read off for them.
fn clear_computed(tx: &mut Transaction<'_>, hsqc: Option<&Spectrum>) {
    let gone: Vec<Link> = tx
        .all::<Link>()
        .into_iter()
        .filter(|l| l.kind == LinkKind::OneBond && !l.origin.is_decision())
        .cloned()
        .collect();
    for link in gone {
        tx.remove(&link.id);
        if let Some(peak) = link.peak.filter(|p| {
            tx.get::<Peak>(p).is_some_and(|p| !p.origin.is_decision() && hsqc.is_some_and(|h| h.id == p.spectrum))
        }) {
            tx.remove(&peak);
        }
    }
}

fn put_carbon(tx: &mut Transaction<'_>, e: &Evidence) -> Id {
    let ppm = e.peak.at.first().copied().unwrap_or(0.0);
    let origin = Origin::computed("proposal", "13C, DEPT, HSQC, 1H");
    let (hybrid, why_hybrid) = hybrid_of(ppm, &e.hydrogens);
    let hydrogens = Choice { allowed: e.hydrogens.clone(), basis: e.basis.clone(), origin: origin.clone() };
    let hybrid = Choice { allowed: hybrid, basis: why_hybrid, origin: origin.clone() };
    let protons: Vec<f64> = e.protons.iter().map(|p| (p.at[1] * 1000.0).round() / 1000.0).collect();
    let known: Vec<Atom> = tx
        .all::<Atom>()
        .into_iter()
        .filter(|a| {
            a.peak.as_ref() == Some(&e.peak.id)
                || (a.element == "C" && a.shift.is_some_and(|s| (s - ppm).abs() < 0.015))
        })
        .cloned()
        .collect();
    if let Some(first) = known.first().map(|a| a.id.clone()) {
        // Decisions stay; only what was computed is computed again.
        for mut atom in known {
            if !atom.hydrogens.origin.is_decision() {
                atom.hydrogens = hydrogens.clone();
            }
            if !atom.hybrid.origin.is_decision() {
                atom.hybrid = hybrid.clone();
            }
            if !atom.origin.is_decision() || atom.proton_shifts.is_empty() {
                atom.proton_shifts.clone_from(&protons);
            }
            atom.peak = Some(e.peak.id.clone());
            tx.put(atom);
        }
        return first;
    }
    let atom = Atom {
        id: tx.new_id(Kind::Atom),
        element: "C".into(),
        label: next_label(tx, "C"),
        shift: Some((ppm * 100.0).round() / 100.0),
        peak: Some(e.peak.id.clone()),
        proton_shifts: protons,
        hydrogens,
        hybrid,
        charge: 0,
        valence: None,
        equivalent: None,
        named: false,
        origin,
    };
    let id = atom.id.clone();
    tx.put(atom);
    id
}

fn put_peak(tx: &mut Transaction<'_>, spectrum: &Spectrum, cross: &CrossPeak, role: PeakRole) -> Id {
    let near = tx.all::<Peak>().into_iter().find(|p| {
        p.spectrum == spectrum.id
            && p.at.first().is_some_and(|a| (a - cross.at[0]).abs() < 0.25)
            && p.at.get(1).is_some_and(|b| (b - cross.at[1]).abs() < 0.012)
    });
    if let Some(known) = near {
        return known.id.clone();
    }
    let id = tx.new_id(Kind::Peak);
    tx.put(Peak {
        id: id.clone(),
        spectrum: spectrum.id.clone(),
        at: cross.at.to_vec(),
        height: cross.height,
        snr: Some(cross.snr),
        width_hz: None,
        role,
        hint: cross.hints.first().map(cross_hint_text),
        origin: Origin::computed("proposal", ""),
    });
    id
}

fn put_one_bond(tx: &mut Transaction<'_>, hsqc: &Spectrum, atom: &Id, cross: &CrossPeak) {
    let peak = put_peak(tx, hsqc, cross, PeakRole::Signal);
    let id = tx.new_id(Kind::Link);
    tx.put(Link {
        id,
        kind: LinkKind::OneBond,
        peak: Some(peak),
        a: vec![atom.clone()],
        b: vec![atom.clone()],
        status: LinkStatus::Used,
        reach: None,
        basis: text!("nearest carbon in {}", "nächster Kohlenstoff im {}"; hsqc.label),
        origin: Origin::computed("proposal", ""),
    });
}

/// Atoms other than carbon, as the formula counts them. `left`: hydrogens not on carbon, if all of those are known.
fn put_others(tx: &mut Transaction<'_>, formula: &Formula, left: Option<u32>, created: &mut Vec<Id>) {
    let have: BTreeMap<String, u32> = tx.all::<Atom>().into_iter().fold(BTreeMap::new(), |mut map, a| {
        *map.entry(a.element.clone()).or_default() += 1;
        map
    });
    for (element, n) in formula.elements().filter(|(e, _)| *e != "C" && *e != "H") {
        let (most, hybrid, valence): (u8, Vec<Hybrid>, Option<u8>) = match element {
            "O" | "S" => (1, vec![Hybrid::Sp2, Hybrid::Sp3], None),
            "N" => (2, vec![Hybrid::Sp2, Hybrid::Sp3], None),
            "P" => (0, vec![Hybrid::Sp2], Some(5)),
            "B" | "Si" => (0, vec![Hybrid::Sp3], None),
            _ => (0, vec![Hybrid::Sp3], None),
        };
        let (hydrogens, basis): (Vec<u8>, Text) = match left {
            Some(0) => (
                vec![0],
                text!(
                    "all hydrogens of the formula are on carbon",
                    "alle Wasserstoffe der Formel sitzen an Kohlenstoff"
                ),
            ),
            Some(n) => (
                (0..=most.min(u8::try_from(n).unwrap_or(u8::MAX))).collect(),
                text!("{} hydrogen(s) of the formula are not on carbon", "{} Wasserstoff(e) der Formel sitzen nicht an Kohlenstoff"; n),
            ),
            None => ((0..=most).collect(), text!("not known yet", "noch nicht bekannt")),
        };
        // Proposals from before follow the new balance; decisions stay.
        let old: Vec<Atom> = tx
            .all::<Atom>()
            .into_iter()
            .filter(|a| a.element == element && !a.hydrogens.origin.is_decision())
            .cloned()
            .collect();
        for mut atom in old {
            atom.hydrogens =
                Choice { allowed: hydrogens.clone(), basis: basis.clone(), origin: atom.hydrogens.origin.clone() };
            tx.put(atom);
        }
        for _ in have.get(element).copied().unwrap_or(0)..n {
            let origin = Origin::computed("proposal", "formula");
            let id = tx.new_id(Kind::Atom);
            let label = next_label(tx, element);
            tx.put(Atom {
                id: id.clone(),
                element: element.to_owned(),
                label,
                shift: None,
                peak: None,
                proton_shifts: Vec::new(),
                hydrogens: Choice { allowed: hydrogens.clone(), basis: basis.clone(), origin: origin.clone() },
                hybrid: Choice {
                    allowed: hybrid.clone(),
                    basis: text!(
                        "the formula contains it; the spectra do not show it",
                        "die Formel enthält es, die Spektren zeigen es nicht"
                    ),
                    origin: origin.clone(),
                },
                charge: 0,
                valence,
                equivalent: None,
                named: false,
                origin,
            });
            created.push(id);
        }
    }
}

/// One proton signal: the atoms it may belong to and where it lies.
struct Proton {
    atom: Id,
    ppm: f64,
}

pub fn links(
    app: &Arc<App>,
    actor: &Actor,
    why: Option<String>,
    id: &Id,
    tolerance_indirect: f64,
    tolerance_proton: f64,
) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    let (spectrum, loaded) = app.loaded(id)?;
    let given = |t: f64| (t.is_finite() && t > 0.0).then_some(t);
    let protons: Vec<Proton> = state
        .all::<Atom>()
        .flat_map(|a| a.proton_shifts.iter().map(|s| Proton { atom: a.id.clone(), ppm: *s }))
        .collect();
    if protons.is_empty() {
        return Err(first(text!(
            "No atom has a proton shift yet. Propose the atoms first, with an HSQC spectrum.",
            "Noch hat kein Atom eine Protonenverschiebung. Bitte zuerst die Atome vorschlagen lassen, mit einem HSQC-Spektrum."
        )));
    }
    let proposals = match spectrum.kind {
        SpectrumKind::Hmbc => {
            hmbc(&state, &spectrum, &loaded, &protons, given(tolerance_indirect), given(tolerance_proton))?
        }
        SpectrumKind::Cosy => {
            let indirect = given(tolerance_indirect)
                .or_else(|| indirect_resolution(app, &spectrum).map(|r| (r * 0.6).clamp(0.02, 0.09)));
            // Lines of a multiplet lie up to half its width from the shift read off the HSQC.
            let mhz = loaded.data.axes.get(1).and_then(|a| a.reference_mhz).unwrap_or(400.0);
            let direct = given(tolerance_proton).unwrap_or((11.0 / mhz).max(0.018));
            cosy(&spectrum, &loaded, &protons, indirect.unwrap_or(0.05), direct)?
        }
        _ => {
            return Err(Refusal::invalid(text!(
                "Correlations can be proposed from HMBC and COSY spectra. {} is neither.",
                "Korrelationen lassen sich aus HMBC- und COSY-Spektren vorschlagen. {} ist keines von beiden.";
                spectrum.label
            )));
        }
    };
    let command = Command::LinksPropose { spectrum: id.clone(), tolerance_indirect, tolerance_proton };
    app.change(|desk| {
        desk.record(actor, command, why, |tx| {
            // Earlier proposals from this spectrum that nobody has judged give way.
            let old: Vec<Link> = tx.all::<Link>().into_iter().cloned().collect();
            let mut judged: Vec<Link> = Vec::new();
            for link in old {
                let from_here =
                    link.peak.as_ref().and_then(|p| tx.get::<Peak>(p)).is_some_and(|p| p.spectrum == spectrum.id);
                if from_here && !link.origin.is_decision() {
                    let peak = link.peak.clone();
                    tx.remove(&link.id);
                    if let Some(peak) = peak.filter(|p| tx.get::<Peak>(p).is_some_and(|p| !p.origin.is_decision())) {
                        tx.remove(&peak);
                    }
                } else {
                    judged.push(link);
                }
            }
            let mut created = Vec::new();
            let mut used = 0;
            for p in proposals {
                let same = |l: &Link| {
                    l.kind == p.kind
                        && ((l.a == p.a && l.b == p.b) || (p.kind == LinkKind::Cosy && l.a == p.b && l.b == p.a))
                };
                if judged.iter().any(same) {
                    continue;
                }
                let role = if p.status == LinkStatus::Rejected { PeakRole::Artefact } else { PeakRole::Signal };
                let peak = put_peak(tx, &spectrum, &p.peak, role);
                let id = tx.new_id(Kind::Link);
                used += usize::from(p.status == LinkStatus::Used);
                tx.put(Link {
                    id: id.clone(),
                    kind: p.kind,
                    peak: Some(peak),
                    a: p.a,
                    b: p.b,
                    status: p.status,
                    reach: None,
                    basis: p.basis,
                    origin: Origin::computed("proposal", spectrum.label.clone()),
                });
                created.push(id);
            }
            let (n, held) = (created.len(), created.len() - used);
            Ok(Done::with(
                text!(
                    "{}: {} correlations proposed, {} of them not used at first", "{}: {} Korrelationen vorgeschlagen, {} davon zunächst nicht verwendet";
                    spectrum.label, n, held
                ),
                created,
            ))
        })
    })
}

struct Proposed {
    kind: LinkKind,
    a: Vec<Id>,
    b: Vec<Id>,
    status: LinkStatus,
    basis: Text,
    peak: CrossPeak,
}

fn sorted(mut ids: Vec<Id>) -> Vec<Id> {
    ids.sort();
    ids.dedup();
    ids
}

fn hmbc(
    state: &State,
    spectrum: &Spectrum,
    loaded: &Loaded,
    protons: &[Proton],
    tolerance_indirect: Option<f64>,
    tolerance_proton: Option<f64>,
) -> Result<Vec<Proposed>, Refusal> {
    let carbons: Vec<(&Id, f64)> =
        state.all::<Atom>().filter(|a| a.element == "C").filter_map(|a| Some((&a.id, a.shift?))).collect();
    let mhz = loaded.data.axes.get(1).and_then(|a| a.reference_mhz).unwrap_or(400.0);
    let guide = Guide {
        f1: carbons.iter().map(|(_, s)| Known { ppm: *s, half_width: 0.0, tolerance: tolerance_indirect }).collect(),
        f2: protons.iter().map(|p| Known { ppm: p.ppm, half_width: 9.0 / mhz, tolerance: tolerance_proton }).collect(),
        one_bond: carbons
            .iter()
            .enumerate()
            .flat_map(|(i, (id, _))| {
                protons.iter().enumerate().filter(move |(_, p)| p.atom == **id).map(move |(j, _)| (i, j))
            })
            .collect(),
    };
    let options = CrossOptions { min_snr: 10.0, ..CrossOptions::default() };
    let found = spectro_dsp::cross_peaks::guided(&loaded.data, &guide, &options)
        .map_err(|e| Refusal { code: "not_possible".into(), text: text!("{}: {}.", "{}: {}."; spectrum.label, e) })?;
    // Strongest correlation of each proton signal, artefacts aside.
    let mut strongest: BTreeMap<usize, f64> = BTreeMap::new();
    for p in found.proposals.iter().filter(|p| p.peak.hints.is_empty()) {
        let most = strongest.entry(p.f2).or_default();
        *most = most.max(p.peak.snr);
    }
    let mut list: Vec<Proposed> = Vec::new();
    for p in found.proposals {
        let crossings: Vec<(usize, usize)> =
            std::iter::once((p.f1, p.f2)).chain(p.alternatives.iter().copied()).collect();
        // Not the carbon that carries the proton itself.
        let real: Vec<(&Id, &Id)> = crossings
            .iter()
            .filter_map(|(i, j)| Some((carbons.get(*i)?.0, &protons.get(*j)?.atom)))
            .filter(|(c, h)| c != h)
            .collect();
        if real.is_empty() {
            continue;
        }
        let a = sorted(real.iter().map(|(c, _)| (*c).clone()).collect());
        let b = sorted(real.iter().map(|(_, h)| (*h).clone()).collect());
        let share = p.peak.snr / strongest.get(&p.f2).copied().unwrap_or(p.peak.snr).max(1e-9);
        let snr = p.peak.snr;
        let (status, basis) = match p.peak.hints.first() {
            Some(hint @ CrossHint::Satellite { .. }) => (LinkStatus::Rejected, cross_hint_text(hint)),
            Some(hint) => (LinkStatus::Held, cross_hint_text(hint)),
            None if share < WEAK => (
                LinkStatus::Held,
                text!(
                    "{:.0} × noise, {:.0} % of the strongest correlation of this proton: may span four bonds",
                    "{:.0} × Rauschen, {:.0} % der stärksten Korrelation dieses Protons: kann über vier Bindungen gehen";
                    snr, share * 100.0
                ),
            ),
            None => (LinkStatus::Used, text!("{:.0} × noise", "{:.0} × Rauschen"; snr)),
        };
        // Two lines of the same pair (a CH2 with two shifts) are one statement; the stronger one speaks.
        if let Some(known) = list.iter_mut().find(|k| k.a == a && k.b == b) {
            if status == LinkStatus::Used && known.status != LinkStatus::Used {
                *known = Proposed { kind: LinkKind::Hmbc, a, b, status, basis, peak: p.peak };
            }
            continue;
        }
        list.push(Proposed { kind: LinkKind::Hmbc, a, b, status, basis, peak: p.peak });
    }
    Ok(list)
}

fn cosy(
    spectrum: &Spectrum,
    loaded: &Loaded,
    protons: &[Proton],
    tolerance_indirect: f64,
    tolerance_direct: f64,
) -> Result<Vec<Proposed>, Refusal> {
    let options = CrossOptions { min_snr: 10.0, limit: 600, ..CrossOptions::default() };
    let peaks = spectro_dsp::cross_peaks::pick(&loaded.data, &options)
        .map_err(|e| Refusal { code: "not_possible".into(), text: text!("{}: {}.", "{}: {}."; spectrum.label, e) })?
        .peaks;
    let near = |ppm: f64, tolerance: f64| -> Vec<Id> {
        sorted(protons.iter().filter(|p| (p.ppm - ppm).abs() <= tolerance).map(|p| p.atom.clone()).collect())
    };
    let peaks: Vec<CrossPeak> = peaks
        .into_iter()
        .filter(|p| (p.at[0] - p.at[1]).abs() >= 0.12)
        .filter(|p| p.hints.iter().all(|h| matches!(h, CrossHint::Foot { .. })))
        .collect();
    // Both sides of the diagonal say the same. Together they are more precise than either: each proton is read in the
    // direct dimension, where the resolution is better.
    let mut pairs: BTreeMap<(Vec<Id>, Vec<Id>), (CrossPeak, bool)> = BTreeMap::new();
    for peak in &peaks {
        let mirror = peaks
            .iter()
            .filter(|q| (q.at[0] > q.at[1]) != (peak.at[0] > peak.at[1]))
            .map(|q| ((q.at[1] - peak.at[0]).abs().max((q.at[0] - peak.at[1]).abs()), q))
            .filter(|(d, _)| *d <= tolerance_indirect)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, q)| q);
        let a = match mirror {
            Some(q) => near(q.at[1], tolerance_direct),
            None => near(peak.at[0], tolerance_indirect),
        };
        let b = near(peak.at[1], tolerance_direct);
        // Two protons of the same carbon say nothing about neighbours, and if that is one of the readings, nothing is sure.
        if a.is_empty() || b.is_empty() || a.iter().any(|i| b.contains(i)) {
            continue;
        }
        let key = if a <= b { (a, b) } else { (b, a) };
        let entry = pairs.entry(key).or_insert_with(|| (peak.clone(), false));
        entry.1 |= mirror.is_some();
        if peak.snr > entry.0.snr {
            entry.0 = peak.clone();
        }
    }
    let strongest = pairs.values().map(|(p, _)| p.snr).fold(0.0, f64::max);
    Ok(pairs
        .into_iter()
        .map(|((a, b), (peak, both))| {
            let snr = peak.snr;
            let weak = snr < 0.12 * strongest;
            let (status, basis) = if both && !weak {
                (LinkStatus::Used, text!("{:.0} × noise, on both sides of the diagonal", "{:.0} × Rauschen, auf beiden Seiten der Diagonale"; snr))
            } else if both {
                (LinkStatus::Held, text!(
                    "{:.0} × noise, much weaker than others: may be a coupling over four bonds",
                    "{:.0} × Rauschen, viel schwächer als andere: kann eine Kopplung über vier Bindungen sein"; snr
                ))
            } else {
                (LinkStatus::Held, text!(
                    "{:.0} × noise, only on one side of the diagonal", "{:.0} × Rauschen, nur auf einer Seite der Diagonale"; snr
                ))
            };
            Proposed { kind: LinkKind::Cosy, a, b, status, basis, peak }
        })
        .collect())
}
