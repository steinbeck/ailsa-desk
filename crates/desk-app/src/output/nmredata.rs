//! The case as an NMReDATA record: structure, assignment, multiplets and the correlations in use.
//!
//! And back: a record taken in gives atoms, correlations and the structure as a drawing that no search has to follow.

use super::LeftOut;
use super::original::{BY, Original};
use super::signals::{BESIDE, Case, multiplets, positions, reach};
use crate::words::Remark;
use desk_core::exec::Refusal;
use desk_core::model::{
    Atom, Choice, Fragment, FragmentAtom, FragmentBond, FragmentUse, Hybrid, Id, Kind, Link, LinkKind, LinkStatus,
    Origin, Peak, Sample, Spectrum, SpectrumKind,
};
use desk_core::state::{State, Transaction};
use desk_core::text;
use desk_core::text::Text;
use spectro_io::ExperimentKind;
use spectro_io::formats::nmredata::{
    self as record, AtomRef, HeavyAtom, ListedSignal, PartnerCoupling, Record, Signal, SignalList, Structure,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

/// Labels of the protons at each atom with their shifts: `H7`, or `H9a` and `H9b` for two different ones.
/// The shift is no number if nobody knows it.
pub type Protons = HashMap<Id, Vec<(String, f64)>>;

fn plain(name: &str) -> String {
    name.replace('′', "'").replace([' ', ','], "")
}

fn kind_of(kind: LinkKind) -> (SpectrumKind, ExperimentKind) {
    match kind {
        LinkKind::OneBond => (SpectrumKind::Hsqc, ExperimentKind::Hsqc),
        LinkKind::Hmbc => (SpectrumKind::Hmbc, ExperimentKind::Hmbc),
        LinkKind::Cosy => (SpectrumKind::Cosy, ExperimentKind::Cosy),
    }
}

/// Labels as they are written, by the atoms of the project.
#[derive(Default)]
pub struct Labels {
    /// Atoms that are not hydrogen.
    pub heavy: HashMap<Id, String>,
    pub protons: Protons,
}

impl Labels {
    /// The label of the protons at an atom; of two different ones the one whose shift lies nearest.
    pub fn proton(&self, atom: &Id, near: Option<f64>) -> Option<&str> {
        let far = |s: f64| near.map_or(0.0, |v| (s - v).abs());
        let list = self.protons.get(atom)?;
        list.iter().min_by(|x, y| far(x.1).total_cmp(&far(y.1))).map(|(label, _)| label.as_str())
    }
}

/// The record of the structure spoken of, and what it cannot hold. Correlations that were held back or rejected are not part of
/// it. What the project does not know better comes from the record it was opened from.
pub fn write(case: &Case, original: Option<&Original>) -> Result<(String, LeftOut), Refusal> {
    let state = &case.state;
    let chosen = case.chosen.as_ref().ok_or_else(super::nothing)?;
    let place: HashMap<&Id, usize> =
        chosen.atoms.iter().enumerate().filter_map(|(i, a)| Some((a.id.as_ref()?, i))).collect();
    let positions = positions(case);
    let mut assignment = Vec::new();
    let mut labels = Labels::default();
    // A correlation may lead to an atom whose shift nobody knows; the format has a way to say so.
    let used = || state.all::<Link>().filter(|l| l.status == LinkStatus::Used);
    let to_heavy: BTreeSet<&Id> = used().filter(|l| l.kind != LinkKind::Cosy).flat_map(|l| &l.a).collect();
    let mut to_protons: BTreeSet<&Id> = used().flat_map(|l| &l.b).collect();
    to_protons.extend(used().filter(|l| l.kind == LinkKind::Cosy).flat_map(|l| &l.a));
    for p in &positions {
        let at: Vec<usize> = p.atoms.iter().filter_map(|a| place.get(a).copied()).collect();
        let number = plain(&p.name);
        let label = if p.element == "C" { format!("C{number}") } else { number.clone() };
        if p.shift.is_some() || p.atoms.iter().any(|a| to_heavy.contains(a)) {
            p.atoms.iter().for_each(|a| {
                labels.heavy.insert(a.clone(), label.clone());
            });
            let atoms = at.iter().map(|i| AtomRef::Atom(*i)).collect();
            assignment.push(Signal { label, shift: p.shift, atoms });
        }
        let mut shifts: Vec<Option<f64>> = p.protons.iter().map(|h| Some(h.shift)).collect();
        if shifts.is_empty() && p.atoms.iter().any(|a| to_protons.contains(a)) {
            shifts.push(None);
        }
        let several = shifts.len() > 1;
        for (k, shift) in shifts.into_iter().enumerate() {
            let end = if several { ["a", "b", "c", "d"].get(k).copied().unwrap_or("x") } else { "" };
            let label = format!("H{number}{end}");
            for a in &p.atoms {
                labels.protons.entry(a.clone()).or_default().push((label.clone(), shift.unwrap_or(f64::NAN)));
            }
            let atoms = at.iter().map(|i| AtomRef::HydrogensOf(*i)).collect();
            assignment.push(Signal { label, shift, atoms });
        }
    }
    let sample = state.sample();
    let mut missing = Missing::default();
    let mut record = Record {
        structure: Structure {
            title: chosen.key.clone(),
            atoms: chosen
                .atoms
                .iter()
                .map(|a| record::Atom {
                    element: a.element.clone(),
                    position: [a.x, a.y, 0.0],
                    charge: a.charge,
                    isotope: None,
                    unpaired: 0,
                    hydrogens: a.h,
                    label: None,
                })
                .collect(),
            bonds: chosen
                .bonds
                .iter()
                .zip(super::tables::cis_or_trans(chosen))
                .map(|(b, unknown)| record::Bond {
                    a: b.a as usize,
                    b: b.b as usize,
                    order: b.order,
                    drawn: if unknown { record::Drawn::Crossed } else { record::Drawn::Plain },
                })
                .collect(),
            ..Structure::default()
        },
        solvent: sample.solvent.clone(),
        formula: Some(sample.formula.clone()).filter(|f| !f.is_empty()),
        smiles: Some(chosen.smiles.clone()),
        assignment,
        spectra: lists(case, original, &positions, &labels, &mut missing),
        ..Record::default()
    };
    if let Some(original) = original {
        original.add_to(&mut record, &labels);
        if case.from_file {
            original.draw_in(&mut record, chosen, &labels);
        }
        missing.about = original.has_more();
        missing.loose = original.loose(&labels);
        missing.twice = original.twice();
    }
    let left_out = missing.text();
    let sdf = record.to_sdf().map_err(|e| Refusal {
        code: "output".into(),
        text: text!("The record cannot be written: {}.", "Der Datensatz lässt sich nicht schreiben: {}."; e),
    })?;
    Ok((sdf, left_out))
}

/// What is known but does not stand in the file.
#[derive(Default)]
struct Missing {
    /// Lists without the frequency the format demands.
    lists: Vec<&'static str>,
    /// Correlations held back or rejected.
    held: usize,
    /// Signals of the opened record that belong to no atom.
    loose: usize,
    /// Names the opened record uses for several signals.
    twice: usize,
    /// The opened record names people, numbers or remarks that belong to it alone.
    about: bool,
}

impl Missing {
    fn text(&self) -> LeftOut {
        let mut parts = Vec::new();
        if !self.lists.is_empty() {
            let names = self.lists.join(", ");
            parts.push(text!(
                "The lists of {} are not in it, because the frequency of the spectrometer is not known.",
                "Die Listen zu {} fehlen darin, weil die Frequenz des Spektrometers nicht bekannt ist."; names
            ));
        }
        if self.held > 0 {
            parts.push(text!(
                "{} ⟨correlation that is held back or rejected is|correlations that are held back or rejected are⟩ not in it.",
                "{} ⟨zurückgehaltene oder verworfene Korrelation fehlt|zurückgehaltene oder verworfene Korrelationen fehlen⟩ darin.";
                self.held
            ));
        }
        if self.loose > 0 {
            parts.push(text!(
                "{} ⟨signal of the opened record that belongs to no atom of the structure is|signals of the opened record that belong to no atom of the structure are⟩ not in the assignment.",
                "{} ⟨Signal des geöffneten Datensatzes, das zu keinem Atom der Struktur gehört, fehlt|Signale des geöffneten Datensatzes, die zu keinem Atom der Struktur gehören, fehlen⟩ in der Zuordnung.";
                self.loose
            ));
        }
        if self.twice > 0 {
            parts.push(text!(
                "The opened record uses {} ⟨name for several signals; it was|names for several signals each; they were⟩ told apart by the shifts.",
                "Der geöffnete Datensatz benutzt {} ⟨Bezeichnung für mehrere Signale; sie wurde|Bezeichnungen für jeweils mehrere Signale; sie wurden⟩ nach den Verschiebungen unterschieden.";
                self.twice
            ));
        }
        if self.about {
            parts.push(text!(
                "Names, numbers and remarks of the opened record were not carried over.",
                "Namen, Nummern und Anmerkungen des geöffneten Datensatzes wurden nicht übernommen."
            ));
        }
        let join = |of: fn(&Text) -> &str| parts.iter().map(of).collect::<Vec<_>>().join(" ");
        (!parts.is_empty()).then(|| Text::new(join(|t| &t.en), join(|t| &t.de)))
    }
}

/// Frequency of a nucleus in the spectra of the project.
pub fn frequency(state: &State, wanted: Option<SpectrumKind>, nucleus: &str) -> Option<f64> {
    let spectrum = state.all::<Spectrum>().find(|s| Some(s.kind) == wanted);
    let direct = spectrum.and_then(|s| s.axes.last()).and_then(|a| a.mhz);
    let axes = || state.all::<Spectrum>().flat_map(|s| &s.axes);
    direct.or_else(|| axes().filter(|a| a.nucleus.as_deref() == Some(nucleus)).find_map(|a| a.mhz))
}

/// A list with the place and the settings of the spectrum it was taken from.
fn list_for(
    state: &State,
    wanted: SpectrumKind,
    kind: ExperimentKind,
    nuclei: (Option<&str>, &str),
) -> Option<SignalList> {
    let mut list = SignalList::new(kind, nuclei.0, nuclei.1, frequency(state, Some(wanted), nuclei.1)?)?;
    let spectrum = state.all::<Spectrum>().find(|s| s.kind == wanted);
    list.pulse_sequence = spectrum.and_then(|s| s.pulse_sequence.clone());
    Some(list)
}

fn at(shift: Option<f64>, labels: Vec<String>) -> record::Position {
    record::Position { shift, until: None, ambiguous: false, labels }
}

fn lists(
    case: &Case,
    original: Option<&Original>,
    positions: &[super::signals::Position],
    labels: &Labels,
    missing: &mut Missing,
) -> Vec<SignalList> {
    let state = &case.state;
    let multiplets = multiplets(state, positions);
    let measured = multiplets.iter().any(|m| !m.ranges.is_empty());
    let (mut out, written) = original.map(|o| o.lists(case, labels, measured)).unwrap_or_default();
    missing.lists.extend(out.iter().filter(|l| l.larmor_mhz.is_none()).map(name_of));
    out.retain(|l| l.larmor_mhz.is_some());
    let has = |out: &[SignalList], kind| out.iter().any(|l| l.kind == kind && l.dimensions == 1);

    if !has(&out, ExperimentKind::Proton) && !multiplets.is_empty() {
        let mut signals = Vec::new();
        for m in multiplets.iter().filter(|m| !m.positions.is_empty() || m.protons.is_none_or(|n| n >= 0.5)) {
            let mut names: Vec<String> = positions
                .iter()
                .filter(|p| m.positions.contains(&p.name))
                .flat_map(|p| p.atoms.first().and_then(|a| labels.protons.get(a)).into_iter().flatten())
                .filter(|(_, s)| *s >= m.to - BESIDE && *s <= m.from + BESIDE)
                .map(|(l, _)| l.clone())
                .collect();
            names.dedup();
            signals.push(ListedSignal {
                at: vec![if m.is_wide() {
                    record::Position { until: Some(m.to), ..at(Some(m.from), names) }
                } else {
                    at(Some(m.shift), names)
                }],
                multiplicity: m.pattern.clone(),
                couplings: m.couplings.iter().map(|j| PartnerCoupling { value: *j, with: None }).collect(),
                nuclei: m.protons.map(f64::round).filter(|n| *n > 0.0),
                ..ListedSignal::default()
            });
        }
        match list_for(state, SpectrumKind::Proton, ExperimentKind::Proton, (None, "1H")) {
            Some(list) => out.insert(0, SignalList { signals, ..list }),
            None => missing.lists.push("¹H"),
        }
    }
    if !has(&out, ExperimentKind::Carbon) {
        let mut signals = Vec::new();
        for p in positions.iter().filter(|p| p.element == "C") {
            let label = p.atoms.first().and_then(|a| labels.heavy.get(a));
            let (Some(shift), Some(label)) = (p.shift, label) else { continue };
            signals.push(ListedSignal { at: vec![at(Some(shift), vec![label.clone()])], ..ListedSignal::default() });
        }
        match list_for(state, SpectrumKind::Carbon, ExperimentKind::Carbon, (None, "13C")) {
            _ if signals.is_empty() => {}
            Some(list) => out.push(SignalList { signals, ..list }),
            None => missing.lists.push("¹³C"),
        }
    }
    for kind in [LinkKind::OneBond, LinkKind::Hmbc, LinkKind::Cosy] {
        let (spectrum, experiment) = kind_of(kind);
        let mut signals = Vec::new();
        for link in state.all::<Link>().filter(|l| l.kind == kind && !written.contains(&l.id)) {
            if link.status != LinkStatus::Used {
                missing.held += 1;
                continue;
            }
            let peak = link.peak.as_ref().and_then(|p| state.get::<Peak>(p));
            let ends = crate::ends::ends(state, link);
            // Of two protons at one carbon the one the peak speaks of; both if there is no peak.
            let proton = |side: &[crate::ends::End]| {
                let named = |e: &crate::ends::End| {
                    let all = labels.protons.get(&e.atom).map(Vec::as_slice).unwrap_or_default();
                    if e.shifts.is_empty() {
                        // Nobody knows the shift; the signal is in the assignment all the same.
                        return all.iter().map(|(l, _)| l.clone()).collect::<Vec<_>>();
                    }
                    // A multiplet may lie a little beside the shift of the atom list.
                    e.shifts.iter().filter_map(|s| labels.proton(&e.atom, Some(*s)).map(str::to_owned)).collect()
                };
                side.iter().flat_map(named).collect::<Vec<_>>()
            };
            let a = match kind {
                LinkKind::Cosy => proton(&ends.a),
                _ => link.a.iter().filter_map(|a| labels.heavy.get(a).cloned()).collect(),
            };
            let sides = [a, proton(&ends.b)].map(|mut labels: Vec<String>| {
                labels.sort();
                labels.dedup();
                record::Position { shift: None, until: None, ambiguous: labels.len() > 1, labels }
            });
            if sides.iter().any(|s| s.labels.is_empty()) {
                continue;
            }
            let intensity = peak.map(|p| p.height).filter(|h| h.is_finite());
            signals.push(ListedSignal { at: sides.to_vec(), intensity, ..ListedSignal::default() });
        }
        if signals.is_empty() {
            continue;
        }
        let first = if kind == LinkKind::Cosy { "1H" } else { "13C" };
        let same = |l: &&mut SignalList| l.dimensions == 2 && link_of(l.kind) == Some(kind);
        if let Some(list) = out.iter_mut().find(same) {
            list.signals.extend(signals);
        } else if let Some(list) = list_for(state, spectrum, experiment, (Some(first), "1H")) {
            out.push(SignalList { signals, ..list });
        } else {
            missing.lists.push(match kind {
                LinkKind::OneBond => "HSQC",
                LinkKind::Hmbc => "HMBC",
                LinkKind::Cosy => "COSY",
            });
        }
    }
    let mut seen = BTreeSet::new();
    missing.lists.retain(|name| seen.insert(*name));
    out
}

/// The correlation a kind of spectrum is taken in as.
pub fn link_of(kind: ExperimentKind) -> Option<LinkKind> {
    match kind {
        ExperimentKind::Hsqc | ExperimentKind::Hmqc => Some(LinkKind::OneBond),
        ExperimentKind::Hmbc => Some(LinkKind::Hmbc),
        ExperimentKind::Cosy => Some(LinkKind::Cosy),
        _ => None,
    }
}

/// Chemists call them the same in both languages.
fn name_of(list: &SignalList) -> &'static str {
    use ExperimentKind::*;
    match list.kind {
        Proton => "¹H",
        Carbon => "¹³C",
        Dept45 | Dept90 | Dept135 => "DEPT",
        Apt => "APT",
        Cosy => "COSY",
        Tocsy => "TOCSY",
        Noesy => "NOESY",
        Roesy => "ROESY",
        Hsqc => "HSQC",
        Hmqc => "HMQC",
        Hmbc => "HMBC",
        HsqcTocsy => "HSQC-TOCSY",
        Inadequate => "INADEQUATE",
        _ => "NMR",
    }
}

/// Double bonds an atom takes part in, read from the drawing.
fn hybrid(atom: &HeavyAtom) -> Hybrid {
    let orders: Vec<u8> = atom.bonds.iter().map(|b| b.1).collect();
    let double = orders.iter().filter(|o| **o == 2).count();
    // In an aromatic ring oxygen, sulfur and a nitrogen with three neighbours give their lone pair and no double bond.
    let gives =
        matches!(atom.element.as_str(), "O" | "S") || (atom.element == "N" && atom.bonds.len() + atom.hydrogens == 3);
    if orders.contains(&3) || double > 1 {
        Hybrid::Sp
    } else if double == 1 || (orders.contains(&4) && !gives) {
        Hybrid::Sp2
    } else {
        Hybrid::Sp3
    }
}

/// Bonds between two heavy atoms of the record.
fn distance(atoms: &BTreeMap<usize, &HeavyAtom>, from: usize, to: usize) -> Option<u8> {
    let mut found = BTreeMap::from([(from, 0u8)]);
    let mut open = VecDeque::from([from]);
    while let Some(i) = open.pop_front() {
        let steps = *found.get(&i)?;
        if i == to {
            return Some(steps);
        }
        for (j, _) in &atoms.get(&i)?.bonds {
            if !found.contains_key(j) {
                found.insert(*j, steps.saturating_add(1));
                open.push_back(*j);
            }
        }
    }
    None
}

/// What became of a record.
pub struct Taken {
    pub created: Vec<Id>,
    pub atoms: usize,
    pub links: usize,
}

/// Takes a record into the project: atoms with shifts, correlations, formula, solvent, and the structure as a drawing.
/// The project must not have atoms yet.
pub fn take_in(tx: &mut Transaction<'_>, record: &Record) -> Result<Taken, Refusal> {
    if !tx.all::<Atom>().is_empty() {
        return Err(Refusal::invalid(text!(
            "This project already has atoms. Open the record in a new project.",
            "Dieses Projekt hat schon Atome. Bitte den Datensatz in einem neuen Projekt öffnen."
        )));
    }
    let origin = || Origin::Imported { by: BY.to_owned() };
    let basis = || text!("from the NMReDATA record", "aus dem NMReDATA-Datensatz");
    let mut heavy = record.heavy_atoms();
    // The drawing may say anything in the place of an element: a list, a variable, a remark.
    for atom in &mut heavy {
        if case_engine::formula::Formula::parse(&atom.element).is_err() {
            atom.element = "X".into();
        }
    }
    let mut created = Vec::new();
    // Carbons by falling shift, then the others, as everywhere in the app.
    let mut order: Vec<&HeavyAtom> = heavy.iter().collect();
    order.sort_by(|a, b| {
        let shift = |x: &HeavyAtom| x.shift.unwrap_or(f64::NEG_INFINITY);
        ((a.element != "C"), &a.element).cmp(&((b.element != "C"), &b.element)).then(shift(b).total_cmp(&shift(a)))
    });
    let shares = |a: &HeavyAtom| {
        let mut signals = record.assignment.iter();
        signals.any(|s| s.atoms.contains(&AtomRef::Atom(a.index)) && s.atoms.len() > 1)
    };
    let mut ids: HashMap<usize, Id> = HashMap::new();
    let mut counts: HashMap<&str, u32> = HashMap::new();
    // Signal of the record to the name of its first atom and how many share it: C5, C5', C5''.
    let mut groups: HashMap<&str, (String, usize)> = HashMap::new();
    for atom in &order {
        let id = tx.new_id(Kind::Atom);
        let mut fresh = || {
            let number = counts.entry(atom.element.as_str()).or_insert(0);
            *number += 1;
            format!("{}{number}", atom.element)
        };
        let (label, equivalent) = if shares(atom) {
            let group = groups.entry(atom.label.as_str()).or_insert_with(|| (fresh(), 0));
            group.1 += 1;
            (format!("{}{}", group.0, "'".repeat(group.1 - 1)), Some(group.0.clone()))
        } else {
            (fresh(), None)
        };
        let hydrogens = u8::try_from(atom.hydrogens).unwrap_or(u8::MAX);
        tx.put(Atom {
            id: id.clone(),
            element: atom.element.clone(),
            label,
            shift: atom.shift,
            peak: None,
            proton_shifts: atom.proton_shifts.clone(),
            hydrogens: Choice::one(hydrogens, basis(), origin()),
            hybrid: Choice::one(
                hybrid(atom),
                text!("from the structure in the record", "aus der Struktur im Datensatz"),
                origin(),
            ),
            charge: atom.charge,
            valence: None,
            equivalent,
            named: false,
            origin: origin(),
        });
        ids.insert(atom.index, id.clone());
        created.push(id);
    }
    let by_index: BTreeMap<usize, &HeavyAtom> = heavy.iter().map(|a| (a.index, a)).collect();
    for c in record.correlations() {
        let Some(kind) = link_of(c.kind) else { continue };
        let of = |list: &[usize]| list.iter().filter_map(|i| ids.get(i).cloned()).collect::<Vec<Id>>();
        let (a, b) = (of(&c.a), of(&c.b));
        if a.is_empty() || b.is_empty() || is_own(&c) {
            continue;
        }
        let more = if kind == LinkKind::Cosy { 2 } else { 1 };
        let pairs = c.a.iter().flat_map(|x| c.b.iter().map(move |y| (*x, *y)));
        let span = pairs.filter_map(|(x, y)| distance(&by_index, x, y)).min().map(|n| n.saturating_add(more));
        let id = tx.new_id(Kind::Link);
        let mut link = Link {
            id: id.clone(),
            kind,
            peak: None,
            a,
            b,
            status: LinkStatus::Used,
            reach: None,
            basis: basis(),
            measured: Text::default(),
            origin: origin(),
        };
        // The record says that it was seen, its structure that it is long: that is no condition for a search.
        if let Some(n) = span.filter(|n| *n > reach(&link)[1]) {
            link.status = LinkStatus::Held;
            link.basis = text!(
                "from the NMReDATA record; {} bonds in its structure",
                "aus dem NMReDATA-Datensatz; {} Bindungen in dessen Struktur"; n
            );
        }
        tx.put(link);
        created.push(id);
    }
    let (atoms, links) = (ids.len(), created.len() - ids.len());
    created.push(drawing(tx, &heavy, record, &ids));
    let mut sample = tx.get::<Sample>(&"sample".into()).cloned().unwrap_or_else(|| tx.base().sample());
    if sample.formula.is_empty() {
        sample.formula = formula_of(&heavy);
        sample.formula_origin = Some(origin());
    }
    // Only the name of a known solvent is taken over, never the text of the file.
    if let (None, Some(solvent)) = (&sample.solvent, record.solvent.as_deref().and_then(crate::solvents::known)) {
        sample.solvent = Some(solvent);
        sample.solvent_origin = Some(origin());
    }
    tx.put(sample);
    Ok(Taken { created, atoms, links })
}

/// The structure of the record, kept as a drawing that nothing has to satisfy.
fn drawing(tx: &mut Transaction<'_>, heavy: &[HeavyAtom], record: &Record, ids: &HashMap<usize, Id>) -> Id {
    let place: HashMap<usize, u32> = heavy.iter().zip(0u32..).map(|(a, i)| (a.index, i)).collect();
    let atoms = heavy.iter().map(|a| {
        let [x, y, _] = record.structure.atoms.get(a.index).map_or([0.0; 3], |s| s.position);
        FragmentAtom {
            element: a.element.clone(),
            hybrid: vec![hybrid(a)],
            hydrogens: vec![u8::try_from(a.hydrogens).unwrap_or(u8::MAX)],
            is: ids.get(&a.index).cloned(),
            x,
            y,
        }
    });
    let bonds = heavy.iter().flat_map(|a| a.bonds.iter().map(|(other, order)| (a.index, *other, *order)));
    let bonds = bonds.filter(|(a, b, _)| a < b).filter_map(|(a, b, order)| {
        // Aromatic bonds have no order of their own here.
        Some(FragmentBond { a: *place.get(&a)?, b: *place.get(&b)?, order: if order > 3 { 0 } else { order } })
    });
    let id = tx.new_id(Kind::Fragment);
    tx.put(Fragment {
        id: id.clone(),
        name: "NMReDATA".into(),
        mode: FragmentUse::Off,
        atoms: atoms.collect(),
        bonds: bonds.collect(),
        basis: text!(
            "structure in the record; no search has to contain it",
            "Struktur im Datensatz; keine Suche muss sie enthalten"
        ),
        origin: Origin::Imported { by: BY.to_owned() },
    });
    id
}

fn formula_of(heavy: &[HeavyAtom]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for a in heavy {
        *counts.entry(a.element.as_str()).or_default() += 1;
        *counts.entry("H").or_default() += a.hydrogens;
    }
    let text: String = counts.iter().filter(|(_, n)| **n > 0).map(|(e, n)| format!("{e}{n}")).collect();
    case_engine::formula::Formula::parse(&text).map(|f| f.to_string()).unwrap_or_default()
}

/// What the import says about a record: what was created, not what the file names.
pub fn summary(taken: &Taken) -> Text {
    text!(
        "{} ⟨atom|atoms⟩ and {} ⟨correlation|correlations⟩", "{} ⟨Atom|Atome⟩ und {} ⟨Korrelation|Korrelationen⟩";
        taken.atoms, taken.links
    )
}

/// What stands in the file and is not in the project, and what the reader had to guess.
pub fn remarks(records: &[Record]) -> Vec<Remark> {
    let Some(record) = records.first() else { return Vec::new() };
    let serious = |text| Remark { text, serious: true };
    let plain = |text| Remark { text, serious: false };
    let mut out = Vec::new();
    if records.len() > 1 {
        out.push(serious(text!(
            "The file holds {} records; only the first one was taken in.",
            "Die Datei enthält {} Datensätze; übernommen wurde nur der erste."; records.len()
        )));
    }
    let listed = |used: bool| {
        let lists = record.spectra.iter().filter(move |s| s.dimensions == 2 && link_of(s.kind).is_some() == used);
        lists.map(|s| s.signals.len()).sum::<usize>()
    };
    let assigned = record.correlations().iter().filter(|c| link_of(c.kind).is_some()).count();
    let left_out = listed(true).saturating_sub(assigned);
    if left_out > 0 {
        out.push(serious(text!(
            "{} ⟨cross-peak in the file is not assigned to atoms and was|cross-peaks in the file are not assigned to atoms and were⟩ left out.",
            "{} ⟨Kreuzsignal der Datei ist keinen Atomen zugeordnet und wurde|Kreuzsignale der Datei sind keinen Atomen zugeordnet und wurden⟩ weggelassen.";
            left_out
        )));
    }
    if listed(false) > 0 {
        out.push(plain(text!(
            "{} ⟨cross-peak of an experiment the search does not use, such as NOESY, was|cross-peaks of experiments the search does not use, such as NOESY, were⟩ left out.",
            "{} ⟨Kreuzsignal eines Experiments, das die Suche nicht nutzt, etwa NOESY, wurde|Kreuzsignale von Experimenten, die die Suche nicht nutzt, etwa NOESY, wurden⟩ weggelassen."; listed(false)
        )));
    }
    let own = record.correlations().iter().filter(|c| is_own(c) && link_of(c.kind).is_some()).count();
    if own > 0 {
        out.push(plain(text!(
            "{} ⟨correlation leads from an atom to itself; it says nothing about the structure and was|correlations lead from an atom to itself; they say nothing about the structure and were⟩ left out.",
            "{} ⟨Korrelation führt von einem Atom zu sich selbst; sie sagt nichts über die Struktur und wurde|Korrelationen führen von einem Atom zu sich selbst; sie sagen nichts über die Struktur und wurden⟩ weggelassen.";
            own
        )));
    }
    out.extend(record.remarks.iter().map(|r| crate::words::remark(r)));
    out
}

/// A correlation that connects an atom with itself, such as that of two different protons at one carbon in the COSY.
pub fn is_own(c: &record::Correlation) -> bool {
    link_of(c.kind) != Some(LinkKind::OneBond) && c.a == c.b && c.a.len() == 1
}
