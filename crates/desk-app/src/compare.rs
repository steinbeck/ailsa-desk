//! What separates the structures on the screen, what all candidates share, and which measurement would divide them.
//!
//! The counting is done by `case_engine::insight`; this module puts names to it.

use crate::app::App;
use crate::candidates::{Candidate, CandidateBond, drawn};
use crate::insight::name_of_link;
use crate::search::LiveState;
use case_engine::check::span;
use case_engine::graph::{Distances, Node, Structure};
use case_engine::insight::{common, compare, next_evidence};
use case_engine::problem as engine;
use desk_core::exec::Refusal;
use desk_core::model::{Id, Link, LinkKind, LinkStatus};
use desk_core::problem_of::{Posed, pose};
use desk_core::state::State;
use desk_core::text;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

/// Assignments of a candidate that are looked through for one that suits a correlation better.
const ASSIGNMENTS: usize = 400;
/// Measurements named at most.
const NEXT: usize = 12;
/// Atoms named at most whose neighbours are open.
const OPEN: usize = 12;

/// A structure as it is drawn: part of a [`Candidate`].
#[derive(Debug, Clone, Deserialize)]
pub struct Shown {
    pub atoms: Vec<ShownAtom>,
    pub bonds: Vec<CandidateBond>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ShownAtom {
    pub id: Option<Id>,
    pub element: String,
    pub h: u8,
    pub charge: i8,
}

impl From<&Candidate> for Shown {
    fn from(c: &Candidate) -> Self {
        let atom = |a: &crate::candidates::CandidateAtom| ShownAtom {
            id: a.id.clone(),
            element: a.element.clone(),
            h: a.h,
            charge: a.charge,
        };
        Self { atoms: c.atoms.iter().map(atom).collect(), bonds: c.bonds.clone() }
    }
}

/// A correlation in one of the structures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Cell {
    /// Bonds between the nuclei as drawn; none if no proton is there.
    pub bonds: Option<u8>,
    /// As far as such a correlation reaches.
    pub within: bool,
    /// Bonds in another assignment of the signals to the same structure that is within reach, if it is not as drawn.
    pub otherwise: Option<u8>,
}

impl Cell {
    fn possible(&self) -> bool {
        self.within || self.otherwise.is_some()
    }
}

/// A correlation that is not the same in all structures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct LinkRow {
    pub id: Id,
    pub kind: LinkKind,
    pub status: LinkStatus,
    pub text: String,
    /// Allowed numbers of bonds, from and to.
    pub reach: [u8; 2],
    /// One for each structure.
    pub cells: Vec<Cell>,
    /// Some of the structures can explain it and others cannot, however the signals are assigned.
    pub separates: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Compared {
    /// Those that separate the structures first.
    pub links: Vec<LinkRow>,
    /// Correlations with the same number of bonds in all of them.
    pub alike: u32,
    /// For each structure its bonds that not all others have, by the positions of the atoms.
    pub different: Vec<Vec<[u32; 2]>>,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The structure as the engine knows it; none if it was drawn for other atoms than those of now.
fn as_structure(posed: &Posed, shown: &Shown) -> Option<Structure> {
    let same = shown.atoms.len() == posed.atoms.len()
        && shown.atoms.iter().zip(&posed.atoms).all(|(a, id)| a.id.as_ref() == Some(id));
    same.then(|| {
        let node = |a: &ShownAtom| Node { element: a.element.clone(), hydrogens: a.h, charge: a.charge };
        let bonds = shown.bonds.iter().map(|b| (b.a as usize, b.b as usize, b.order));
        Structure::new(shown.atoms.iter().map(node).collect(), bonds, true)
    })
}

/// Lays structures side by side, correlation by correlation and bond by bond.
pub fn side_by_side(app: &App, state: &State, shown: &[Shown]) -> Result<Compared, Refusal> {
    let posed = pose(state);
    let structures: Vec<Structure> = shown.iter().filter_map(|s| as_structure(&posed, s)).collect();
    if structures.len() < shown.len() {
        return Err(Refusal::invalid(text!(
            "These structures do not belong to the present atoms.",
            "Diese Strukturen gehören nicht zu den jetzigen Atomen."
        )));
    }
    let links: Vec<engine::LinkSpec> =
        posed.problem.links.iter().filter(|l| l.kind != engine::LinkKind::OneBond).cloned().collect();
    let candidates: Vec<case_engine::search::Candidate> = structures
        .iter()
        .map(|s| case_engine::search::Candidate { identity: s.identity(), assignments: vec![s.clone()] })
        .collect();
    let found = compare(&posed.problem, &links, &candidates.iter().collect::<Vec<_>>());

    // The same structures with every assignment the search found for them.
    let stored = app.live.now().filter(|(live, _)| live.problem == posed.fingerprint()).map(|(_, stored)| stored);
    let others: Vec<Vec<(&Structure, Distances)>> = candidates
        .iter()
        .map(|c| {
            let known = stored.as_ref().and_then(|s| s.candidates.iter().find(|k| k.identity == c.identity));
            let all = known.map_or(&[][..], |k| &k.assignments);
            all.iter().filter(|s| s.assigned).take(ASSIGNMENTS).map(|s| (s, s.distances())).collect()
        })
        .collect();
    let alike = found.links.iter().filter(|r| !r.differs).count();
    let mut rows: Vec<LinkRow> = found
        .links
        .iter()
        .filter(|r| r.differs)
        .filter_map(|row| {
            let id = Id::from(row.id.as_str());
            let link = state.get::<Link>(&id)?;
            let spec = links.iter().find(|l| l.id == row.id)?;
            let (least, most) = spec.effective_reach();
            let better = |i: usize| {
                let all = others[i].iter().filter_map(|(s, d)| span(spec, s, d));
                all.filter(|b| (least..=most).contains(b)).min()
            };
            let cells: Vec<Cell> = row
                .bonds
                .iter()
                .zip(&row.within)
                .enumerate()
                .map(|(i, (bonds, within))| Cell {
                    bonds: *bonds,
                    within: *within,
                    otherwise: if *within { None } else { better(i) },
                })
                .collect();
            let possible = cells.iter().filter(|c| c.possible()).count();
            Some(LinkRow {
                id,
                kind: link.kind,
                status: link.status,
                text: name_of_link(state, link),
                reach: [least, most],
                separates: possible > 0 && possible < cells.len(),
                cells,
            })
        })
        .collect();
    rows.sort_by_key(|r| !r.separates);

    let same = posed.problem.interchangeable();
    let name = |a: usize, b: usize| (same[a].min(same[b]), same[a].max(same[b]));
    let only_some: BTreeSet<(usize, usize)> = found.bonds.iter().map(|b| (b.a, b.b)).collect();
    let different = structures
        .iter()
        .map(|s| {
            let own = s.bonds.iter().filter(|(a, b, _)| only_some.contains(&name(*a, *b)));
            own.map(|(a, b, _)| [count(*a), count(*b)]).collect()
        })
        .collect();
    Ok(Compared { links: rows, alike: count(alike), different })
}

/// A bond of the structure drawn and how many of the candidates have it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct SharedBond {
    pub a: u32,
    pub b: u32,
    /// In every candidate, however the signals are assigned.
    pub everywhere: bool,
    /// Candidates that have it in at least one assignment.
    pub candidates: u32,
}

/// An atom whose neighbours are not the same everywhere.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct OpenAtom {
    pub id: Id,
    /// Different sets of neighbours.
    pub surroundings: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct RingSize {
    pub size: u8,
    /// Candidates with at least one ring of this size among their smallest rings.
    pub candidates: u32,
}

/// A correlation that some candidates allow and others do not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Next {
    pub kind: LinkKind,
    /// The carbon, or for COSY the atom with the first proton.
    pub a: Id,
    /// The atom with the proton.
    pub b: Id,
    /// Candidates that drop out if it is seen and is an ordinary coupling.
    pub against: u32,
    /// Candidates in which it is possible in some assignments only.
    pub depends: u32,
    /// Correlations of the project between these two that are held back.
    pub held: Vec<Id>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Shared {
    pub candidates: u32,
    /// Otherwise "in all" means in all found so far.
    pub complete: bool,
    /// One of the candidates, to show the bonds in.
    pub drawing: Candidate,
    pub bonds: Vec<SharedBond>,
    /// Bonds that all candidates have.
    pub settled: u32,
    pub open: Vec<OpenAtom>,
    pub rings: Vec<RingSize>,
    pub next: Vec<Next>,
}

/// What the candidates of the present entries have in common; none without at least two.
pub fn shared(app: &App, state: &State) -> Result<Option<Shared>, Refusal> {
    let posed = pose(state);
    let Some((live, stored)) = app.live.now().filter(|(live, _)| live.problem == posed.fingerprint()) else {
        return Ok(None);
    };
    let LiveState::Done { outcome, .. } = live.state else { return Ok(None) };
    let assigned = stored.candidates.iter().flat_map(|c| &c.assignments).all(|s| s.assigned);
    let Some(first) = stored.candidates.first().and_then(|c| c.assignments.first()) else { return Ok(None) };
    if !assigned || stored.candidates.len() < 2 {
        return Ok(None);
    }
    // The first in the order by shifts, if there is one.
    let ranked = crate::candidates::list(app, &live.problem, &stored, state, 24).ok();
    let drawing = match ranked.and_then(|l| l.items.first().cloned()) {
        Some(first) => first,
        None => drawn(app, &stored, first)?,
    };
    // Every bond that occurs, because the drawing may have one that is rare.
    let found = common(&posed.problem, &stored.candidates, 0.0);
    let same = posed.problem.interchangeable();
    let bonds = drawing
        .bonds
        .iter()
        .filter_map(|b| {
            let (x, y) = (*same.get(b.a as usize)?, *same.get(b.b as usize)?);
            let known = found.bonds.iter().find(|c| (c.a, c.b) == (x.min(y), x.max(y)))?;
            Some(SharedBond {
                a: b.a,
                b: b.b,
                everywhere: known.always == found.candidates,
                candidates: count(known.always + known.sometimes),
            })
        })
        .collect();
    let id = |i: usize| posed.atoms.get(i).cloned();
    let next = next_evidence(&posed.problem, &stored.candidates, NEXT);
    Ok(Some(Shared {
        candidates: count(found.candidates),
        complete: outcome.is_complete(),
        drawing,
        bonds,
        settled: count(found.bonds.iter().filter(|b| b.always == found.candidates).count()),
        open: found
            .changeable
            .iter()
            .take(OPEN)
            .filter_map(|c| Some(OpenAtom { id: id(c.atom)?, surroundings: count(c.surroundings) }))
            .collect(),
        rings: rings(&found.rings),
        next: next
            .into_iter()
            .filter_map(|e| {
                Some(Next {
                    kind: if e.kind == engine::LinkKind::Cosy { LinkKind::Cosy } else { LinkKind::Hmbc },
                    a: id(e.a)?,
                    b: id(e.b)?,
                    against: count(e.never),
                    depends: count(e.sometimes),
                    held: e.held.iter().map(|h| Id::from(h.as_str())).collect(),
                })
            })
            .collect(),
    }))
}

/// For each size the candidates with such a ring, the smallest first.
fn rings(profiles: &[case_engine::insight::RingProfile]) -> Vec<RingSize> {
    let mut found: BTreeMap<u8, u32> = BTreeMap::new();
    for profile in profiles {
        for size in profile.rings.iter().collect::<BTreeSet<_>>() {
            *found.entry(*size).or_default() += count(profile.candidates);
        }
    }
    found.into_iter().map(|(size, candidates)| RingSize { size, candidates }).collect()
}
