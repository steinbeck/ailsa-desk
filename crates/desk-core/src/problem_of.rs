//! From the content of a project to the problem an engine gets.

use crate::exec::atoms::in_order;
use crate::model::{
    Atom, AtomSet, Bond, Count, Fragment, FragmentUse, Hybrid, Id, Link, LinkKind, LinkStatus, NeighbourRule,
};
use crate::state::State;
use case_engine::formula::Formula;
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
        hash(serde_json::to_vec(&(imposed, &self.atoms, &self.engine)).unwrap_or_default())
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
        .map(|a| engine::AtomSpec {
            element: a.element.clone(),
            label: a.label.clone(),
            shift: a.shift,
            hydrogens: a.hydrogens.allowed.clone(),
            hybrid: a.hybrid.allowed.iter().map(|h| number(*h)).collect(),
            charge: a.charge,
            valence: a.valence,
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
        problem,
        atoms: atoms.iter().map(|a| a.id.clone()).collect(),
        engine: settings.engine,
        max_solutions: settings.max_solutions,
        by_hand: settings.manual_lsd,
    }
}
