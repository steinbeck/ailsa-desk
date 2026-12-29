//! Proposals for atoms and links, worked out from the spectra.
//!
//! [`evidence`] reads what each spectrum shows about each carbon signal, [`weigh`] weighs it, and what is written down here is only
//! what stays after that: a number of hydrogens is fixed if everything else is practically excluded, otherwise the
//! alternatives stay open. Each proposal says what it rests on. Nobody has to accept anything: a proposal is an entry like any
//! other, marked as computed.

mod conclude;
mod evidence;
mod hetero;
mod links;
mod weigh;

pub use evidence::indirect_resolution;
pub use links::links;

use crate::app::App;
use crate::measure::{self, cross_hint_text};
use case_engine::formula::Formula;
use conclude::{Carbon, Conclusion};
use desk_core::command::Command;
use desk_core::desk::Receipt;
use desk_core::exec::{Done, Refusal, next_label, remove_with_dependants};
use desk_core::model::{
    Actor, Atom, Choice, Hybrid, Id, Kind, Link, LinkKind, LinkStatus, Origin, Peak, PeakRole, Spectrum, SpectrumKind,
};
use desk_core::state::Transaction;
use desk_core::text;
use desk_core::text::Text;
use serde::Serialize;
use spectro_dsp::cross_peaks::CrossPeak;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Smallest ratio of signal to noise at which the app looks for signals in the 13C spectrum by itself.
const CARBON_SNR: f64 = 8.0;

fn first(text: Text) -> Refusal {
    Refusal { code: "first".into(), text }
}

fn with(text: Text, between: &str, more: &Text) -> Text {
    if more.is_empty() {
        return text;
    }
    Text::new(format!("{}{between}{}", text.en, more.en), format!("{}{between}{}", text.de, more.de))
}

/// Everything found out about the atoms, before anything is written down.
struct Found {
    formula: Formula,
    evidence: evidence::Evidence,
    weighed: weigh::Weighed,
    conclusion: Conclusion,
    hsqc: Option<Spectrum>,
    /// Signals an AI did not get when they were picked for this, because a person had removed them.
    left_out: Text,
}

/// The 13C spectrum the atoms are taken from; its signals are picked if nobody has done so.
fn look(app: &Arc<App>, actor: &Actor, why: Option<&String>) -> Result<Found, Refusal> {
    let mut state = app.state()?;
    let formula = Formula::parse(&state.sample().formula)
        .map_err(|_| first(text!("Enter the molecular formula first.", "Bitte zuerst die Summenformel eingeben.")))?;
    let carbon = evidence::best(app, &state, &[SpectrumKind::Carbon, SpectrumKind::Apt]).ok_or_else(|| {
        first(text!(
            "There is no 13C spectrum. Add the atoms by hand.",
            "Es gibt kein 13C-Spektrum. Bitte die Atome von Hand anlegen."
        ))
    })?;
    let mut left_out = Text::default();
    if !state.all::<Peak>().any(|p| p.spectrum == carbon.spectrum.id) {
        left_out = measure::pick(app, actor, why.cloned(), &carbon.spectrum.id, CARBON_SNR, None)?.left_out;
        state = app.state()?;
    }
    let (evidence, hsqc) = evidence::gather(app, &state, &carbon, formula.count("C"), formula.count("H"))?;
    if evidence.signals.is_empty() {
        let none = text!("No signal is marked in {}.", "In {} ist kein Signal markiert."; carbon.spectrum.label);
        return Err(first(with(none, " ", &left_out)));
    }
    // Carbons only the HSQC shows are taken in if the signals of the 13C spectrum leave a gap; otherwise they would push out weak ones.
    let judge = |evidence: &evidence::Evidence| {
        let (evidence, weighed) = weigh::weigh(evidence, &formula);
        let conclusion = conclude::conclude(&evidence, &weighed, &formula);
        (evidence, weighed, conclusion)
    };
    let mut found = judge(&evidence.with_a_line());
    if found.2.hidden > 0 && evidence.signals.iter().any(|s| s.unseen) {
        found = judge(&evidence);
    }
    let (evidence, weighed, conclusion) = found;
    Ok(Found { formula, evidence, weighed, conclusion, hsqc: hsqc.map(|s| s.spectrum), left_out })
}

/// What the proposal of atoms rests on, for diagnosis and for whoever wants to know exactly.
#[derive(Debug, Clone, Serialize)]
pub struct Insight {
    pub evidence: evidence::Evidence,
    /// Weight of each reading of each signal; the readings are listed in `readings`.
    pub weights: weigh::Weighed,
    /// Carbons and hydrogens on each.
    pub readings: Vec<(u8, u8)>,
}

pub fn insight(app: &Arc<App>) -> Result<Insight, Refusal> {
    let found = look(app, &Actor::Human, None)?;
    Ok(Insight { evidence: found.evidence, weights: found.weighed, readings: weigh::READINGS.to_vec() })
}

/// Signals of the 13C spectrum that probably do not belong to the substance.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct Outside {
    pub spectrum: Id,
    pub peaks: Vec<Id>,
    pub shifts: Vec<f64>,
    pub text: Text,
}

/// Proposes which signals to set aside; none if all seem to belong to the substance.
pub fn outside(app: &Arc<App>) -> Result<Option<Outside>, Refusal> {
    let found = look(app, &Actor::Human, None)?;
    let foreign = &found.conclusion.foreign;
    let Some((_, first)) = foreign.first() else { return Ok(None) };
    Ok(Some(Outside {
        spectrum: first.peak.spectrum.clone(),
        peaks: foreign.iter().map(|(_, s)| s.peak.id.clone()).collect(),
        shifts: foreign.iter().map(|(_, s)| s.ppm).collect(),
        text: found.conclusion.about_foreign.clone(),
    }))
}

pub fn atoms(app: &Arc<App>, actor: &Actor, why: Option<String>) -> Result<Receipt, Refusal> {
    let Found { formula, evidence, conclusion, hsqc, left_out, .. } = look(app, actor, why.as_ref())?;
    let Conclusion { carbons, foreign, hidden, about_foreign } = conclusion;
    app.change(|desk| {
        desk.record(actor, Command::AtomsPropose {}, why, |tx| {
            let mut created = Vec::new();
            clear_computed(tx, hsqc.as_ref());
            for (id, why) in &evidence.of_solvent {
                if let Some(mut peak) = tx.get::<Peak>(id).cloned() {
                    peak.role = PeakRole::Solvent;
                    peak.hint = Some(why.clone());
                    tx.put(peak);
                }
            }
            for (reason, signal) in &foreign {
                // A role somebody has given stays; the signal is only left out here, and the peak says why.
                if let Some(mut peak) = tx.get::<Peak>(&signal.peak.id).filter(|p| !p.origin.is_decision()).cloned() {
                    peak.hint = Some(reason.clone());
                    tx.put(peak);
                }
            }
            let mut carriers = 0u32;
            let mut all_decided = hidden == 0;
            let mut present = Vec::new();
            for c in &carbons {
                let ids = put_carbon(tx, c);
                for id in &ids {
                    match tx.get::<Atom>(id).and_then(|a| a.hydrogens.decided()) {
                        Some(h) => carriers += u32::from(h),
                        None => all_decided = false,
                    }
                }
                if let Some(hsqc) = &hsqc {
                    for cross in &c.protons {
                        put_one_bond(tx, hsqc, &ids, cross);
                    }
                }
                present.extend(ids.iter().cloned());
                created.extend(ids);
            }
            let left = formula.count("H").saturating_sub(carriers);
            let gone: Vec<Id> = leftovers(tx, &present);
            if !gone.is_empty() {
                let base = tx.base();
                remove_with_dependants(tx, base, &gone);
            }
            put_hidden(tx, hidden, left, &mut created);
            put_others(tx, &formula, all_decided.then_some(left), &mut created);
            let n = created.len();
            let mut text = text!("Proposed {} ⟨atom|atoms⟩", "{} ⟨Atom|Atome⟩ vorgeschlagen"; n);
            if hidden > 0 {
                let more = text!(
                    "; {} ⟨carbon without a signal of its own|carbons without a signal of their own⟩: equivalent, hidden or too weak",
                    "; {} ⟨Kohlenstoff|Kohlenstoffe⟩ ohne eigenes Signal: gleichwertig, verdeckt oder zu schwach"; hidden
                );
                text = Text::new(text.en + &more.en, text.de + &more.de);
            }
            if !about_foreign.is_empty() {
                text = Text::new(text.en + "; " + &about_foreign.en, text.de + "; " + &about_foreign.de);
            }
            Ok(Done::with(with(text, "; ", &left_out), created))
        })
    })
}

/// Carbons proposed earlier that nothing speaks for any more: computed, untouched and not needed by a decision.
fn leftovers(tx: &Transaction<'_>, present: &[Id]) -> Vec<Id> {
    let needed: Vec<Id> = tx
        .all::<Link>()
        .into_iter()
        .filter(|l| l.origin.is_decision())
        .flat_map(|l| l.a.iter().chain(&l.b).cloned())
        .collect();
    tx.all::<Atom>()
        .into_iter()
        .filter(|a| a.element == "C" && !present.contains(&a.id) && !needed.contains(&a.id))
        .filter(|a| !(a.origin.is_decision() || a.hydrogens.origin.is_decision() || a.hybrid.origin.is_decision()))
        .map(|a| a.id.clone())
        .collect()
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

/// Writes down one signal: one atom, or several equivalent ones.
fn put_carbon(tx: &mut Transaction<'_>, c: &Carbon) -> Vec<Id> {
    let origin = Origin::computed("proposal", "13C, DEPT, HSQC, 1H");
    let hydrogens = Choice { allowed: c.hydrogens.clone(), basis: c.basis.clone(), origin: origin.clone() };
    let hybrid = Choice { allowed: c.hybrid.clone(), basis: c.why_hybrid.clone(), origin: origin.clone() };
    let protons: Vec<f64> = c.shifts.iter().map(|p| (p * 1000.0).round() / 1000.0).collect();
    // Two different carbons at the same place take one proton shift each.
    let protons_of = |k: usize| {
        if c.apart { protons.get(k).or(protons.first()).copied().into_iter().collect() } else { protons.clone() }
    };
    let mut known: Vec<Atom> = tx
        .all::<Atom>()
        .into_iter()
        .filter(|a| {
            let near = if c.peak.is_some() { 0.015 } else { 0.1 };
            (c.peak.is_some() && a.peak == c.peak)
                || (a.element == "C" && a.shift.is_some_and(|s| (s - c.ppm).abs() < near))
        })
        .cloned()
        .collect();
    let decided =
        |a: &Atom| a.origin.is_decision() || a.hydrogens.origin.is_decision() || a.hybrid.origin.is_decision();
    let touched = known.iter().any(decided);
    let wanted = usize::from(c.count);
    if !touched && known.len() > wanted {
        // too many from an earlier proposal; `leftovers` clears the rest away
        known.truncate(wanted);
    }
    for (k, atom) in known.iter_mut().enumerate() {
        // Decisions stay; only what was computed is computed again.
        if !atom.hydrogens.origin.is_decision() {
            atom.hydrogens = hydrogens.clone();
        }
        if !atom.hybrid.origin.is_decision() {
            atom.hybrid = hybrid.clone();
        }
        if !atom.origin.is_decision() || atom.proton_shifts.is_empty() {
            atom.proton_shifts = protons_of(k);
        }
        atom.peak.clone_from(&c.peak);
    }
    // How many atoms a signal stands for is a decision as well, once somebody has touched one of them.
    while known.is_empty() || (!touched && known.len() < wanted) {
        let copy = known.len();
        let label = known.first().map_or_else(|| next_label(tx, "C"), |a| a.label.clone());
        let atom = Atom {
            id: tx.new_id(Kind::Atom),
            element: "C".into(),
            label: format!("{label}{}", "'".repeat(copy)),
            shift: Some((c.ppm * 100.0).round() / 100.0),
            peak: c.peak.clone(),
            proton_shifts: protons_of(copy),
            hydrogens: hydrogens.clone(),
            hybrid: hybrid.clone(),
            charge: 0,
            valence: None,
            equivalent: None,
            named: false,
            origin: origin.clone(),
        };
        // the next label counts what is already there
        tx.put(atom.clone());
        known.push(atom);
    }
    if !touched {
        let name = known.first().map(|a| a.label.trim_end_matches('\'').to_owned());
        for (k, atom) in known.iter_mut().enumerate() {
            atom.equivalent = name.clone().filter(|_| wanted > 1 && !c.apart);
            // a number from the literature stays
            if !atom.named {
                atom.label = format!("{}{}", name.as_deref().unwrap_or("C"), "'".repeat(k));
            }
        }
    }
    let ids = known.iter().map(|a| a.id.clone()).collect();
    known.into_iter().for_each(|a| tx.put(a));
    ids
}

/// Carbons of the formula that no signal stands for. Nothing is known about them, and that is what is written down.
fn put_hidden(tx: &mut Transaction<'_>, count: u32, left: u32, created: &mut Vec<Id>) {
    let most = u8::try_from(left.min(3)).unwrap_or(3);
    for _ in 0..count {
        let origin = Origin::computed("proposal", "formula");
        let id = tx.new_id(Kind::Atom);
        let label = next_label(tx, "C");
        let unseen = text!(
            "the formula contains it, but it has no signal of its own: equivalent to another, hidden or too weak",
            "die Formel enthält ihn, er hat aber kein eigenes Signal: gleichwertig mit einem anderen, verdeckt oder zu schwach"
        );
        tx.put(Atom {
            id: id.clone(),
            element: "C".into(),
            label,
            shift: None,
            peak: None,
            proton_shifts: Vec::new(),
            hydrogens: Choice { allowed: (0..=most).collect(), basis: unseen.clone(), origin: origin.clone() },
            hybrid: Choice { allowed: vec![Hybrid::Sp2, Hybrid::Sp3], basis: unseen, origin: origin.clone() },
            charge: 0,
            valence: None,
            equivalent: None,
            named: false,
            origin,
        });
        created.push(id);
    }
}

fn put_peak(tx: &mut Transaction<'_>, spectrum: &Spectrum, cross: &CrossPeak, role: PeakRole) -> Id {
    let homonuclear = matches!(spectrum.kind, SpectrumKind::Cosy);
    let apart = if homonuclear { 0.012 } else { 0.25 };
    let near = tx.all::<Peak>().into_iter().find(|p| {
        p.spectrum == spectrum.id
            && p.at.first().is_some_and(|a| (a - cross.at[0]).abs() < apart)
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

fn put_one_bond(tx: &mut Transaction<'_>, hsqc: &Spectrum, atoms: &[Id], cross: &CrossPeak) {
    let peak = put_peak(tx, hsqc, cross, PeakRole::Signal);
    let id = tx.new_id(Kind::Link);
    tx.put(Link {
        id,
        kind: LinkKind::OneBond,
        peak: Some(peak),
        a: atoms.to_vec(),
        b: atoms.to_vec(),
        status: LinkStatus::Used,
        reach: None,
        basis: text!("nearest carbon in {}", "nächster Kohlenstoff im {}"; hsqc.label),
        measured: Text::default(),
        origin: Origin::computed("proposal", ""),
    });
}

/// Atoms other than carbon, as the formula counts them. `left`: hydrogens not on carbon, if all of those are known.
fn put_others(tx: &mut Transaction<'_>, formula: &Formula, left: Option<u32>, created: &mut Vec<Id>) {
    let charge = tx.base().sample().charge;
    // Charges that add up stay where they are: somebody may have moved them.
    let settled = tx.all::<Atom>().iter().map(|a| i32::from(a.charge)).sum::<i32>() == i32::from(charge);
    let have: BTreeMap<String, u32> = tx.all::<Atom>().into_iter().fold(BTreeMap::new(), |mut map, a| {
        *map.entry(a.element.clone()).or_default() += 1;
        map
    });
    for (element, n) in formula.elements().filter(|(e, _)| *e != "C" && *e != "H") {
        let most: u8 = match element {
            "O" | "S" => 1,
            "N" => 2,
            _ => 0,
        };
        let (valence, hybrid) = hetero::bonds(element, formula);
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
            if atom.valence.as_ref().is_none_or(|v| !v.origin.is_decision()) && !atom.hybrid.origin.is_decision() {
                atom.valence.clone_from(&valence);
                atom.hybrid.allowed.clone_from(&hybrid);
            }
            let had = std::mem::take(&mut atom.charge);
            for _ in 0..if settled { had.unsigned_abs() } else { 0 } {
                hetero::add_charge(&mut atom, had.signum());
            }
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
                valence: valence.clone(),
                equivalent: None,
                named: false,
                origin,
            });
            created.push(id);
        }
    }
    hetero::put_charge(tx, charge);
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_core::state::State;

    #[test]
    fn equivalent_atoms_keep_the_numbers_somebody_gave_them() {
        let state = State::default();
        let mut tx = Transaction::new(&state);
        let ring = Carbon {
            peak: Some(tx.new_id(Kind::Peak)),
            ppm: 129.9,
            count: 2,
            hydrogens: vec![1],
            basis: Text::default(),
            hybrid: vec![Hybrid::Sp2],
            why_hybrid: Text::default(),
            apart: false,
            shifts: vec![7.08],
            protons: Vec::new(),
        };
        let labels = |tx: &Transaction<'_>, ids: &[Id]| -> Vec<(String, Option<String>)> {
            ids.iter().filter_map(|id| tx.get::<Atom>(id)).map(|a| (a.label.clone(), a.equivalent.clone())).collect()
        };
        let pair = put_carbon(&mut tx, &ring);
        let class = Some("C1".to_owned());
        assert_eq!(labels(&tx, &pair), [("C1".into(), class.clone()), ("C1'".into(), class)]);
        for (id, label) in pair.iter().zip(["C2", "C6"]) {
            if let Some(mut atom) = tx.get::<Atom>(id).cloned() {
                atom.label = label.into();
                atom.named = true;
                tx.put(atom);
            }
        }
        assert_eq!(put_carbon(&mut tx, &ring), pair);
        let class = Some("C2".to_owned());
        assert_eq!(labels(&tx, &pair), [("C2".into(), class.clone()), ("C6".into(), class)]);
    }
}
