//! From the content of a project to the problem an engine gets.

use crate::exec::atoms::in_order;
use crate::model::{
    Atom, AtomSet, Bond, Count, EngineRun, Fragment, FragmentUse, Hybrid, Id, Link, LinkKind, LinkStatus,
    NeighbourRule, Ranking, RunState, SearchOutcome,
};
use crate::state::State;
use crate::text;
use crate::text::Text;
use case_engine::formula::{self, Formula};
use case_engine::problem as engine;
use std::collections::BTreeMap;

/// The problem together with the ids of its atoms, in the order the engine numbers them.
#[derive(Debug, Clone, PartialEq)]
pub struct Posed {
    pub problem: engine::Problem,
    pub atoms: Vec<Id>,
    /// `lsd` or `surge`.
    pub engine: String,
    /// Largest number of solutions in a search started on purpose.
    pub max_solutions: u32,
    /// Input written by hand that is searched instead of the problem.
    pub by_hand: Option<String>,
    /// How many atoms of each element the list has more (or, negative, fewer) than the formula, apart from hydrogen. As long as this is
    /// not empty, every structure found would have another formula than the compound.
    pub unlike_formula: BTreeMap<String, i64>,
    /// Charge of the atoms together and that of the substance, if they differ.
    pub unlike_charge: Option<(i32, i32)>,
}

impl Posed {
    /// Equal for two states exactly if a search would do the same.
    pub fn fingerprint(&self) -> String {
        let hash = |value: Vec<u8>| crate::store::sha256_hex(&value);
        if let Some(text) = &self.by_hand {
            // Nothing else has a say. The atoms are needed to tell which one is which in the structures.
            return hash(serde_json::to_vec(&("by hand", text, &self.atoms)).unwrap_or_default());
        }
        let mut imposed = self.problem.clone();
        imposed.links.retain(|l| l.used);
        // Shifts and names do not change what is searched.
        for atom in &mut imposed.atoms {
            atom.shift = None;
            atom.label = String::new();
        }
        if let Some(charge) = self.unlike_charge {
            return hash(
                serde_json::to_vec(&(imposed, &self.atoms, &self.engine, &self.unlike_formula, charge))
                    .unwrap_or_default(),
            );
        }
        if self.unlike_formula.is_empty() {
            return hash(serde_json::to_vec(&(imposed, &self.atoms, &self.engine)).unwrap_or_default());
        }
        hash(serde_json::to_vec(&(imposed, &self.atoms, &self.engine, &self.unlike_formula)).unwrap_or_default())
    }

    /// What keeps this from being searched, for people. A text written by hand is searched whatever the formula says.
    pub fn unlike(&self) -> Option<Text> {
        if self.by_hand.is_some() || self.atoms.is_empty() {
            return None;
        }
        if self.unlike_formula.is_empty() {
            return self.unlike_charge.map(|(atoms, substance)| {
                text!(
                    "The atoms carry a charge of {} together, the substance {}. Give the charge to an atom: in cations mostly to a nitrogen, in anions to an oxygen. The charge of the substance is written behind the formula.",
                    "Die Atome tragen zusammen die Ladung {}, die Substanz {}. Gib die Ladung einem Atom, in Kationen meist einem Stickstoff, in Anionen einem Sauerstoff. Die Ladung der Substanz steht hinter der Summenformel.";
                    signed(atoms), signed(substance)
                )
            });
        }
        let list = |more: bool| {
            let part = self.unlike_formula.iter().filter(|(_, n)| (**n > 0) == more);
            part.map(|(element, n)| format!("{} {element}", n.abs())).collect::<Vec<_>>().join(", ")
        };
        let (more, fewer) = (list(true), list(false));
        let and = |en: &str| if more.is_empty() || fewer.is_empty() { String::new() } else { format!(" {en} ") };
        let word = |list: &str, word: &str| if list.is_empty() { String::new() } else { format!("{list} {word}") };
        Some(Text::new(
            format!(
                "The atoms have {}{}{} than the formula, so every structure found would be of another compound. Complete the list first; an atom whose signal was not found has no shift.",
                word(&more, "more"),
                and("and"),
                word(&fewer, "fewer")
            ),
            format!(
                "Die Atomliste hat {}{}{} als die Summenformel; jede gefundene Struktur wäre eine andere Verbindung. Bitte erst die Liste vervollständigen; ein Atom, dessen Signal fehlt, bekommt keine Verschiebung.",
                word(&more, "mehr"),
                and("und"),
                word(&fewer, "weniger")
            ),
        ))
    }
}

fn signed(charge: i32) -> String {
    if charge == 0 { "0".into() } else { format!("{charge:+}") }
}

/// Without a formula nobody has said what the charge is; then only what the atoms say counts.
fn unlike_charge(state: &State) -> Option<(i32, i32)> {
    let sample = state.sample();
    let (atoms, substance) = (state.all::<Atom>().map(|a| i32::from(a.charge)).sum(), i32::from(sample.charge));
    (!sample.formula.is_empty() && atoms != substance).then_some((atoms, substance))
}

/// Nothing without a formula: then there is nothing to compare with.
fn unlike_formula(state: &State) -> BTreeMap<String, i64> {
    let Ok(formula) = Formula::parse(&state.sample().formula) else { return BTreeMap::new() };
    let mut difference: BTreeMap<String, i64> = BTreeMap::new();
    for (element, n) in formula.elements() {
        *difference.entry(element.to_owned()).or_default() -= i64::from(n);
    }
    for atom in state.all::<Atom>() {
        *difference.entry(atom.element.clone()).or_default() += 1;
    }
    difference.retain(|element, n| element != "H" && *n != 0);
    difference
}

/// The number of bonds as engines take it, `None` for the usual one, and further ones if the question is open.
fn bonds_of(atom: &Atom) -> (Option<u8>, Vec<u8>) {
    let others = formula::other_valences(&atom.element);
    // A charge settles it: N+ has four bonds.
    if atom.charge != 0 {
        return (None, Vec::new());
    }
    match atom.valence.as_ref().map_or(&[][..], |c| &c.allowed) {
        [] => (None, Vec::new()),
        [first, rest @ ..] => (Some(*first).filter(|v| others.contains(v)), rest.to_vec()),
    }
}

/// Hybridisation as engines count it: 1 for sp, 2 for sp2, 3 for sp3.
pub fn number(h: Hybrid) -> u8 {
    match h {
        Hybrid::Sp => 1,
        Hybrid::Sp2 => 2,
        Hybrid::Sp3 => 3,
    }
}

/// How far a link may reach that is allowed to be longer than usual.
pub const LONG_RANGE_REACH: u8 = 4;

pub fn pose(state: &State) -> Posed {
    let settings = state.search();
    let atoms: Vec<&Atom> = in_order(state.all::<Atom>().collect());
    let place: BTreeMap<&Id, usize> = atoms.iter().enumerate().map(|(i, a)| (&a.id, i)).collect();
    let places = |ids: &[Id]| -> Vec<usize> { ids.iter().filter_map(|id| place.get(id).copied()).collect() };
    let mut classes: BTreeMap<&str, u32> = BTreeMap::new();
    let specs = atoms
        .iter()
        .map(|a| (a, bonds_of(a)))
        .map(|(a, bonds)| engine::AtomSpec {
            element: a.element.clone(),
            label: a.label.clone(),
            shift: a.shift,
            hydrogens: a.hydrogens.allowed.clone(),
            hybrid: a.hybrid.allowed.iter().map(|h| number(*h)).collect(),
            charge: a.charge,
            valence: bonds.0,
            or_valences: bonds.1,
            class: a.equivalent.as_deref().map(|name| {
                let next = u32::try_from(classes.len()).unwrap_or(u32::MAX);
                *classes.entry(name).or_insert(next)
            }),
        })
        .collect();
    let links = state
        .all::<Link>()
        .filter(|l| l.status != LinkStatus::Rejected)
        .map(|l| engine::LinkSpec {
            id: l.id.to_string(),
            kind: match l.kind {
                LinkKind::OneBond => engine::LinkKind::OneBond,
                LinkKind::Hmbc => engine::LinkKind::Hmbc,
                LinkKind::Cosy => engine::LinkKind::Cosy,
            },
            a: places(&l.a),
            b: places(&l.b),
            used: l.status == LinkStatus::Used,
            // Older projects wrote the usual reach down when somebody chose it. It means the same as none.
            reach: l.reach.filter(|r| *r != l.kind.usual_reach()).map(|[from, to]| (from, to)),
        })
        .collect();
    let bonds = state
        .all::<Bond>()
        .filter_map(|b| Some(engine::BondSpec { id: b.id.to_string(), a: *place.get(&b.a)?, b: *place.get(&b.b)? }))
        .collect();
    let rules = state
        .all::<NeighbourRule>()
        .map(|r| engine::RuleSpec {
            id: r.id.to_string(),
            atoms: places(&r.atoms),
            count: match r.count {
                Count::Exactly => engine::Count::Exactly,
                Count::AtLeast => engine::Count::AtLeast,
                Count::AtMost => engine::Count::AtMost,
            },
            n: r.n,
            of: match &r.of {
                AtomSet::Atoms { ids } => engine::AtomSet::Atoms(places(ids)),
                AtomSet::Element { symbol } => engine::AtomSet::Element(symbol.clone()),
                AtomSet::Hybrid { value } => engine::AtomSet::Hybrid(number(*value)),
                AtomSet::CarbonWithHydrogens { count } => engine::AtomSet::CarbonWithHydrogens(*count),
            },
        })
        .collect();
    let fragments = state
        .all::<Fragment>()
        .filter(|f| f.mode != FragmentUse::Off)
        .map(|f| engine::FragmentSpec {
            id: f.id.to_string(),
            name: f.name.clone(),
            required: f.mode == FragmentUse::Required,
            atoms: f
                .atoms
                .iter()
                .map(|a| engine::FragmentAtom {
                    element: (a.element != "*").then(|| a.element.clone()),
                    hybrid: a.hybrid.iter().map(|h| number(*h)).collect(),
                    hydrogens: a.hydrogens.clone(),
                    is: a.is.as_ref().and_then(|id| place.get(id).copied()),
                })
                .collect(),
            bonds: f.bonds.iter().map(|b| (b.a as usize, b.b as usize, b.order)).collect(),
        })
        .collect();
    let problem = engine::Problem {
        atoms: specs,
        hydrogens: Formula::parse(&state.sample().formula).ok().map(|f| f.count("H")),
        links,
        bonds,
        rules,
        fragments,
        forbidden_rings: settings.forbidden_rings,
        bredt: settings.bredt,
        long_range: settings.long_range,
        long_range_reach: LONG_RANGE_REACH,
        extra_lsd: settings.extra_lsd,
    };
    Posed {
        unlike_formula: unlike_formula(state),
        unlike_charge: unlike_charge(state),
        problem,
        atoms: atoms.iter().map(|a| a.id.clone()).collect(),
        engine: settings.engine,
        max_solutions: settings.max_solutions,
        by_hand: settings.manual_lsd,
    }
}
/// Searches of exactly the present entries that came to an end, the best last: complete ones before those cut short, then the later
/// ones. Searches that allowed more, such as further long-range couplings, are searches of another problem, whatever structures
/// they share with it.
pub fn present_runs(state: &State) -> Vec<&EngineRun> {
    let wanted = pose(state).fingerprint();
    let ended = |r: &&EngineRun| {
        let failed = matches!(r.outcome, SearchOutcome::NotRun | SearchOutcome::Failed);
        r.state == RunState::Done && !failed && r.problem == wanted
    };
    let mut runs: Vec<&EngineRun> = state.all::<EngineRun>().filter(ended).collect();
    runs.sort_by_key(|r| (r.outcome.is_complete(), &r.id));
    runs
}

/// The last ranking of a search.
pub fn ranking_of<'s>(state: &'s State, run: &Id) -> Option<&'s Ranking> {
    state.all::<Ranking>().filter(|k| k.run == *run).last()
}

/// The ranking of the search of the present entries.
pub fn present_ranking(state: &State) -> Option<&Ranking> {
    present_runs(state).into_iter().rev().find_map(|r| ranking_of(state, &r.id))
}

/// Whether the entries are still those a search was made with, apart from the long-range couplings it allowed.
pub fn same_entries(state: &State, run: &EngineRun) -> bool {
    let mut posed = pose(state);
    posed.problem.long_range = run.settings.long_range;
    posed.fingerprint() == run.problem
}
