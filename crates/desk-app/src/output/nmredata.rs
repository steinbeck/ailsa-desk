//! The case as an NMReDATA record: structure, assignment, multiplets and the correlations in use.
//!
//! And back: a record taken in gives atoms, correlations and the structure as a drawing that no search has to follow.

use super::signals::{Case, multiplets, positions, reach};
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
use std::collections::{BTreeMap, HashMap, VecDeque};

const BY: &str = "NMReDATA";

/// Labels of the protons at each atom with their shifts: `H7`, or `H9a` and `H9b` for two different ones.
type Protons = HashMap<Id, Vec<(String, f64)>>;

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

/// The record of the structure spoken of. Correlations held back or rejected are not part of it.
pub fn write(case: &Case) -> Result<String, Refusal> {
    let state = &case.state;
    let chosen = case.chosen.as_ref().ok_or_else(super::nothing)?;
    let place: HashMap<&Id, usize> =
        chosen.atoms.iter().enumerate().filter_map(|(i, a)| Some((a.id.as_ref()?, i))).collect();
    let positions = positions(case);
    let mut assignment = Vec::new();
    let mut protons = Protons::new();
    let mut names: HashMap<Id, String> = HashMap::new();
    for p in &positions {
        let at: Vec<usize> = p.atoms.iter().filter_map(|a| place.get(a).copied()).collect();
        let number = plain(&p.name);
        let label = if p.element == "C" { format!("C{number}") } else { number.clone() };
        p.atoms.iter().for_each(|a| {
            names.insert(a.clone(), label.clone());
        });
        if let Some(shift) = p.shift {
            assignment.push(Signal {
                label,
                shift: Some(shift),
                atoms: at.iter().map(|i| AtomRef::Atom(*i)).collect(),
            });
        }
        let several = p.protons.len() > 1;
        for (k, h) in p.protons.iter().enumerate() {
            let end = if several { ["a", "b", "c", "d"].get(k).copied().unwrap_or("x") } else { "" };
            let label = format!("H{number}{end}");
            for a in &p.atoms {
                protons.entry(a.clone()).or_default().push((label.clone(), h.shift));
            }
            let atoms = at.iter().map(|i| AtomRef::HydrogensOf(*i)).collect();
            assignment.push(Signal { label, shift: Some(h.shift), atoms });
        }
    }
    let sample = state.sample();
    let record = Record {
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
        spectra: lists(state, &multiplets(state, &positions), &positions, &protons, &names),
        ..Record::default()
    };
    record.to_sdf().map_err(|e| Refusal {
        code: "output".into(),
        text: text!("The record cannot be written: {}.", "Der Datensatz lässt sich nicht schreiben: {}."; e),
    })
}

/// A list with the place and the settings of the spectrum it was taken from.
fn list_for(
    state: &State,
    wanted: SpectrumKind,
    kind: ExperimentKind,
    nuclei: (Option<&str>, &str),
) -> Option<SignalList> {
    let spectrum = state.all::<Spectrum>().find(|s| s.kind == wanted);
    let direct = spectrum.and_then(|s| s.axes.last()).and_then(|a| a.mhz);
    let any = || {
        let axes = state.all::<Spectrum>().flat_map(|s| &s.axes);
        axes.filter(|a| a.nucleus.as_deref() == Some(nuclei.1)).find_map(|a| a.mhz)
    };
    let mut list = SignalList::new(kind, nuclei.0, nuclei.1, direct.or_else(any)?)?;
    list.pulse_sequence = spectrum.and_then(|s| s.pulse_sequence.clone());
    Some(list)
}

fn at(shift: Option<f64>, labels: Vec<String>) -> record::Position {
    record::Position { shift, until: None, ambiguous: false, labels }
}

fn lists(
    state: &State,
    multiplets: &[super::signals::Multiplet],
    positions: &[super::signals::Position],
    protons: &Protons,
    names: &HashMap<Id, String>,
) -> Vec<SignalList> {
    let mut out = Vec::new();
    if let Some(mut list) = list_for(state, SpectrumKind::Proton, ExperimentKind::Proton, (None, "1H")) {
        for m in multiplets.iter().filter(|m| m.protons.is_none_or(|n| n >= 0.5)) {
            let low = m.to.min(m.from) - 0.005;
            let mut labels: Vec<String> = positions
                .iter()
                .filter(|p| m.positions.contains(&p.name))
                .flat_map(|p| p.atoms.first().and_then(|a| protons.get(a)).into_iter().flatten())
                .filter(|(_, s)| *s >= low && *s <= m.from + 0.005)
                .map(|(l, _)| l.clone())
                .collect();
            labels.dedup();
            list.signals.push(ListedSignal {
                at: vec![at(Some(m.shift), labels)],
                multiplicity: m.pattern.clone(),
                couplings: m.couplings.iter().map(|j| PartnerCoupling { value: *j, with: None }).collect(),
                nuclei: m.protons.map(f64::round),
                ..ListedSignal::default()
            });
        }
        out.push(list);
    }
    if let Some(mut list) = list_for(state, SpectrumKind::Carbon, ExperimentKind::Carbon, (None, "13C")) {
        for p in positions.iter().filter(|p| p.element == "C") {
            let (Some(shift), Some(label)) = (p.shift, p.atoms.first().and_then(|a| names.get(a))) else { continue };
            list.signals
                .push(ListedSignal { at: vec![at(Some(shift), vec![label.clone()])], ..ListedSignal::default() });
        }
        out.push(list);
    }
    for kind in [LinkKind::OneBond, LinkKind::Hmbc, LinkKind::Cosy] {
        let (spectrum, experiment) = kind_of(kind);
        let first = if kind == LinkKind::Cosy { "1H" } else { "13C" };
        let Some(mut list) = list_for(state, spectrum, experiment, (Some(first), "1H")) else { continue };
        for link in state.all::<Link>().filter(|l| l.kind == kind && l.status == LinkStatus::Used) {
            let peak = link.peak.as_ref().and_then(|p| state.get::<Peak>(p));
            let ends = crate::ends::ends(state, link);
            // Of two protons at one carbon the one the peak speaks of; both if there is no peak.
            let proton = |side: &[crate::ends::End]| {
                let named = |e: &crate::ends::End| {
                    let all = protons.get(&e.atom).map(Vec::as_slice).unwrap_or_default();
                    // A multiplet may lie a little beside the shift of the atom list.
                    let nearest = |to: f64| all.iter().min_by(|x, y| (x.1 - to).abs().total_cmp(&(y.1 - to).abs()));
                    e.shifts.iter().filter_map(|s| nearest(*s)).map(|(l, _)| l.clone()).collect::<Vec<_>>()
                };
                side.iter().flat_map(named).collect::<Vec<_>>()
            };
            let a = match kind {
                LinkKind::Cosy => proton(&ends.a),
                _ => link.a.iter().filter_map(|a| names.get(a).cloned()).collect(),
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
            list.signals.push(ListedSignal { at: sides.to_vec(), intensity, ..ListedSignal::default() });
        }
        if !list.signals.is_empty() {
            out.push(list);
        }
    }
    out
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

/// Takes a record into the project: atoms with shifts, correlations, formula, solvent, and the structure as a drawing.
/// Returns what was created. The project must not have atoms yet.
pub fn take_in(tx: &mut Transaction<'_>, record: &Record) -> Result<Vec<Id>, Refusal> {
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
        let kind = match c.kind {
            ExperimentKind::Hsqc | ExperimentKind::Hmqc => LinkKind::OneBond,
            ExperimentKind::Hmbc => LinkKind::Hmbc,
            ExperimentKind::Cosy => LinkKind::Cosy,
            _ => continue,
        };
        let of = |list: &[usize]| list.iter().filter_map(|i| ids.get(i).cloned()).collect::<Vec<Id>>();
        let (a, b) = (of(&c.a), of(&c.b));
        if a.is_empty() || b.is_empty() || (kind != LinkKind::OneBond && a == b && a.len() == 1) {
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
    Ok(created)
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

/// What the import says about a record.
pub fn summary(record: &Record) -> Text {
    let (atoms, links) = (record.heavy_atoms().len(), record.correlations().len());
    text!("{} atoms and {} correlations", "{} Atome und {} Korrelationen"; atoms, links)
}
