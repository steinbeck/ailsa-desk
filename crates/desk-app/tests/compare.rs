//! What separates candidates, held against lengths counted here once more on the drawing itself. Needs LSD and the
//! chemistry service.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, session};
use desk_ai::{Call, Tools};
use desk_app::ai::tools::{Access, CaseTools};
use desk_app::candidates::{Candidate, CandidateList};
use desk_app::compare::{Compared, Shared, Shown};
use desk_app::conditions::Conditions;
use desk_app::rpc::{Reply, handle};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, Atom, Hybrid, Id, Link, LinkKind, LinkStatus};
use desk_core::problem_of::pose;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

const RIGHT: &str = "CC1CCC2(C)C(=O)c3ccoc3CC12C";

fn ready() -> Option<Session> {
    let s = session();
    if s.app.places.lsd.is_none() || s.app.places.chem.is_none() {
        assert!(std::env::var_os("AILSA_DESK_REQUIRE_ENGINES").is_none(), "LSD or the chemistry service is missing");
        eprintln!("skipped: LSD or the chemistry service is missing");
        return None;
    }
    s.work_through();
    settled(&s);
    Some(s)
}

fn settled(s: &Session) {
    s.app.live.once(&s.app);
    let wanted = pose(&s.app.state().unwrap()).fingerprint();
    let end = Instant::now() + Duration::from_secs(60);
    while s.app.live.now().is_none_or(|(live, _)| live.problem != wanted) {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn ask<T: DeserializeOwned>(s: &Session, method: &str, params: Value) -> Result<T, Refusal> {
    match handle(&s.app, method, params)? {
        Reply::Json(value) => Ok(serde_json::from_value(value).unwrap()),
        Reply::Data(..) => panic!("no data expected"),
    }
}

fn candidates(s: &Session) -> Vec<Candidate> {
    ask::<CandidateList>(s, "candidates", json!({ "most": 200 })).unwrap().items
}

fn set(s: &Session, links: Vec<Id>, status: LinkStatus) {
    s.run(Command::LinksSet { links, status: Some(status), a: None, b: None, reach: None }).unwrap();
    settled(s);
}

/// Shortest paths between all atoms of a drawing, by the method of Floyd and Warshall.
fn paths(c: &Candidate) -> Vec<Vec<u32>> {
    let n = c.atoms.len();
    let mut d = vec![vec![999; n]; n];
    for (i, row) in d.iter_mut().enumerate() {
        row[i] = 0;
    }
    for b in &c.bonds {
        d[b.a as usize][b.b as usize] = 1;
        d[b.b as usize][b.a as usize] = 1;
    }
    for k in 0..n {
        for i in 0..n {
            for j in 0..n {
                d[i][j] = d[i][j].min(d[i][k] + d[k][j]);
            }
        }
    }
    d
}

/// Bonds between the nuclei of a correlation, counted on the drawing.
fn length(c: &Candidate, link: &Link) -> Option<u32> {
    let d = paths(c);
    let at = |ids: &[Id]| -> Vec<usize> {
        (0..c.atoms.len()).filter(|i| c.atoms[*i].id.as_ref().is_some_and(|id| ids.contains(id))).collect()
    };
    let proton = |i: &usize| c.atoms[*i].h > 0;
    // To the proton on the atom, and for COSY from the other proton as well.
    let further = if link.kind == LinkKind::Cosy { 2 } else { 1 };
    let from: Vec<usize> = at(&link.a).into_iter().filter(|i| link.kind != LinkKind::Cosy || proton(i)).collect();
    let to: Vec<usize> = at(&link.b).into_iter().filter(proton).collect();
    from.iter()
        .flat_map(|a| to.iter().map(move |b| (a, b)))
        .filter(|(a, b)| a != b)
        .map(|(a, b)| d[*a][*b] + further)
        .min()
}

#[test]
fn the_correlations_that_separate_candidates_are_those_a_hand_count_finds() {
    let Some(s) = ready() else { return };
    let all = candidates(&s);
    assert!(all.len() > 2 && all[0].smiles == RIGHT);
    let state = s.app.state().unwrap();
    let mut separated = 0;
    for (i, j) in (0..all.len()).flat_map(|i| (0..i).map(move |j| (j, i))) {
        let two = [&all[i], &all[j]];
        let found: Compared = ask(&s, "compare", json!({ "shown": two })).unwrap();
        let mut expected = Vec::new();
        let mut alike = 0;
        for link in state.all::<Link>().filter(|l| l.kind != LinkKind::OneBond && l.status != LinkStatus::Rejected) {
            let lengths = two.map(|c| length(c, link));
            if lengths[0] == lengths[1] {
                alike += 1;
            } else {
                expected.push((link.id.clone(), lengths));
            }
        }
        let mut got: Vec<_> =
            found.links.iter().map(|r| (r.id.clone(), [0, 1].map(|c| r.cells[c].bonds.map(u32::from)))).collect();
        got.sort();
        expected.sort();
        assert_eq!(got, expected);
        assert_eq!(found.alike, alike);
        for row in &found.links {
            let link = state.get::<Link>(&row.id).unwrap();
            for cell in &row.cells {
                let inside = |b: u8| (row.reach[0]..=row.reach[1]).contains(&b);
                assert_eq!(cell.within, cell.bonds.is_some_and(inside));
                assert!(cell.otherwise.is_none_or(|b| inside(b) && !cell.within));
                // What the search was given holds in every candidate.
                assert!(link.status == LinkStatus::Held || cell.within, "{} {row:?}", link.id);
            }
            separated += usize::from(row.separates);
        }
        let first_other = found.links.iter().position(|r| !r.separates).unwrap_or(found.links.len());
        assert!(found.links[first_other..].iter().all(|r| !r.separates), "those that separate come first");
        // Bonds only one of them has, by the names of the atoms; oxygens without a name are one and the same.
        let named = |c: &Candidate, a: u32, b: u32| {
            let name = |i: u32| {
                let atom = &c.atoms[i as usize];
                if atom.element == "O" { "O".to_owned() } else { atom.id.as_ref().unwrap().to_string() }
            };
            let (a, b) = (name(a), name(b));
            if a < b { (a, b) } else { (b, a) }
        };
        let bonds = two.map(|c| c.bonds.iter().map(|b| named(c, b.a, b.b)).collect::<Vec<_>>());
        for (k, own) in found.different.iter().enumerate() {
            let mut only: Vec<_> = bonds[k].iter().filter(|b| !bonds[1 - k].contains(b)).cloned().collect();
            let mut own: Vec<_> = own.iter().map(|[a, b]| named(two[k], *a, *b)).collect();
            only.sort();
            own.sort();
            assert_eq!(own, only);
        }
    }
    assert!(separated > 0, "nothing would separate any two of them");
    let shown: Vec<Shown> = all[..2].iter().map(Shown::from).collect();
    s.run(Command::AtomsRemove { atoms: vec![s.atom(107.20).id] }).unwrap();
    let state = s.app.state().unwrap();
    assert_eq!(desk_app::compare::side_by_side(&s.app, &state, &shown).unwrap_err().code, "invalid");
}

/// A bond marked as present everywhere is in each assignment of each candidate, and no other bond of the drawing is.
fn everywhere_is_everywhere(s: &Session, shared: &Shared) {
    let (state, (_, stored)) = (s.app.state().unwrap(), s.app.live.now().unwrap());
    let carbon = |i: u32| state.get::<Atom>(&stored.atoms[i as usize]).unwrap().element == "C";
    let mut marks = [0, 0];
    // Oxygens without a name are taken as one and need another count.
    for bond in shared.bonds.iter().filter(|b| carbon(b.a) && carbon(b.b)) {
        let ends = (bond.a.min(bond.b) as usize, bond.a.max(bond.b) as usize);
        let has = |s: &case_engine::graph::Structure| s.bonds.iter().any(|x| (x.0.min(x.1), x.0.max(x.1)) == ends);
        assert_eq!(bond.everywhere, stored.candidates.iter().flat_map(|c| &c.assignments).all(has), "{bond:?}");
        let there = stored.candidates.iter().filter(|c| c.assignments.iter().any(has)).count();
        assert_eq!(bond.candidates as usize, there, "{bond:?}");
        marks[usize::from(bond.everywhere)] += 1;
    }
    assert!(marks[0] > 0 && marks[1] > 0, "{marks:?}");
}

/// Without COSY and with this share of the HMBC, the strongest first, and 107.20 ppm may be an acetal as well: with an odd number of
/// sp2 carbons an oxygen would have to be sp2, whatever anybody assumes.
fn with_few_correlations(s: &Session, kept: f64) {
    s.run(Command::AtomsSet {
        atom: s.atom(107.2).id,
        shift: None,
        hydrogens: None,
        hybrid: Some(vec![Hybrid::Sp2, Hybrid::Sp3]),
        charge: None,
        valence: None,
        proton_shifts: None,
    })
    .unwrap();
    let state = s.app.state().unwrap();
    let strength = |l: &Link| {
        let peak = l.peak.as_ref().and_then(|p| state.get::<desk_core::model::Peak>(p));
        peak.and_then(|p| p.snr).unwrap_or(0.0)
    };
    let mut hmbc: Vec<&Link> =
        state.all::<Link>().filter(|l| l.kind == LinkKind::Hmbc && l.status == LinkStatus::Used).collect();
    hmbc.sort_by(|a, b| strength(b).total_cmp(&strength(a)));
    let kept = (hmbc.len() as f64 * kept) as usize;
    let weak = hmbc[kept..].iter().map(|l| l.id.clone());
    let cosy = state.all::<Link>().filter(|l| l.kind == LinkKind::Cosy).map(|l| l.id.clone());
    set(s, weak.chain(cosy).collect(), LinkStatus::Held);
}

#[test]
fn more_than_a_thousand_candidates_are_summed_up_and_the_measurement_named_divides_them() {
    let Some(s) = ready() else { return };
    everywhere_is_everywhere(&s, &ask::<Shared>(&s, "shared", json!({})).unwrap());
    with_few_correlations(&s, 0.45);
    let shared: Shared = ask(&s, "shared", json!({})).unwrap();
    assert!(shared.candidates > 1000 && shared.complete, "{}, {}", shared.candidates, shared.complete);
    everywhere_is_everywhere(&s, &shared);
    let (_, stored) = s.app.live.now().unwrap();
    for ring in &shared.rings {
        let has = |s: &case_engine::graph::Structure| case_engine::rings::rings(s).sizes.contains(&ring.size);
        let there = stored.candidates.iter().filter(|c| has(&c.assignments[0])).count();
        assert_eq!(ring.candidates as usize, there, "rings of {}", ring.size);
    }

    // The first measurement named: used as an ordinary correlation it removes exactly the candidates said.
    let next =
        shared.next.iter().find(|n| n.held.is_empty() && n.depends == 0).or(shared.next.first()).unwrap().clone();
    assert!(next.against > 0 && next.against < shared.candidates);
    assert_ne!(next.a, next.b);
    let link = Command::LinksAdd {
        kind: next.kind,
        a: vec![next.a.clone()],
        b: vec![next.b.clone()],
        status: LinkStatus::Used,
        reach: None,
    };
    s.run(link).unwrap();
    settled(&s);
    let after = s.app.live.now().unwrap().1.candidates.len();
    assert_eq!(after, (shared.candidates - next.against) as usize);
}

#[test]
fn an_ai_asks_what_separates_and_what_is_shared() {
    let Some(s) = ready() else { return };
    let actor = Actor::Ai { run: "ai1".into(), model: "test".into() };
    let tools = CaseTools::new(Arc::clone(&s.app), actor, Access::Review);
    let ask = |name: &str, input: Value| tools.call(name, input, &Call::alone());
    let all = candidates(&s);
    let said = ask("compare.look", json!({ "keys": [all[0].key, all[1].key] }));
    assert!(!said.is_error, "{}", said.text);
    let shown: Vec<Shown> = all[..2].iter().map(Shown::from).collect();
    let found = desk_app::compare::side_by_side(&s.app, &s.app.state().unwrap(), &shown).unwrap();
    for row in &found.links {
        assert!(said.text.contains(&format!("{} {}", row.id, row.text)), "{}", said.text);
    }
    assert_eq!(said.text.matches("SEPARATES").count(), found.links.iter().filter(|r| r.separates).count());
    assert!(ask("compare.look", json!({ "keys": ["none", all[1].key] })).is_error);
    let said = ask("common.look", json!({}));
    assert!(said.text.starts_with(&format!("{} candidates. ", all.len())), "{}", said.text);
    assert!(said.text.contains("drop out if it is there"), "{}", said.text);
}

/// Two ways to place the double bonds of a cyclobutadiene are one candidate, with one place in the order.
fn each_candidate_is_listed_once(s: &Session) {
    let found = s.app.live.now().unwrap().1.candidates.len();
    let list = candidates(s);
    assert!(list.iter().any(|c| c.smiles.contains("C=C2") || c.smiles.contains("C=C3")), "no such ring in the list");
    assert_eq!(list.len(), found);
    assert_eq!(list.iter().map(|c| c.rank as usize).collect::<Vec<_>>(), (1..=found).collect::<Vec<_>>());
    assert_eq!(list.iter().map(|c| &c.key).collect::<std::collections::BTreeSet<_>>().len(), found);
}

#[test]
fn an_assumption_made_of_two_entries_is_counted_as_a_whole() {
    let Some(s) = ready() else { return };
    with_few_correlations(&s, 0.5);
    let now = |s: &Session| u32::try_from(s.app.live.now().unwrap().1.candidates.len()).unwrap();
    let before = now(&s);
    // As the question about 199.95 ppm does it: the oxygen is sp2, and it is bonded to the carbon.
    let state = s.app.state().unwrap();
    let oxygen = state.all::<Atom>().find(|a| a.element == "O").unwrap().id.clone();
    let sp2 = |atom: &Id| Command::AtomsSet {
        atom: atom.clone(),
        shift: None,
        hydrogens: None,
        hybrid: Some(vec![Hybrid::Sp2]),
        charge: None,
        valence: None,
        proton_shifts: None,
    };
    s.run(sp2(&oxygen)).unwrap();
    settled(&s);
    let half = now(&s);
    let bond = s.run(Command::BondsAdd { a: s.atom(199.95).id, b: oxygen.clone() }).unwrap().remove(0);
    settled(&s);
    let all = now(&s);
    assert!(all < half && half < before, "{all}, {half}, {before}");
    each_candidate_is_listed_once(&s);
    let found: Conditions = ask(&s, "conditions", json!({})).unwrap();
    assert_eq!(found.now.structures, all);
    let item = found.items.iter().find(|c| c.id == bond.as_str()).unwrap();
    assert_eq!(item.without.structures, half);
    let together = item.together.as_ref().unwrap();
    assert_eq!((together.without.structures, together.without.complete), (before, true));
    assert_eq!(together.text.en, "O1 sp2");
    assert!(found.items.iter().filter(|c| c.id != bond.as_str()).all(|c| c.together.is_none()));

    // A carbon has a shift that speaks for itself, even if a person settled it.
    let carbon = s.atom(107.20);
    assert!(carbon.hybrid.is_open());
    s.run(sp2(&carbon.id)).unwrap();
    let bond = s.run(Command::BondsAdd { a: carbon.id, b: s.atom(117.32).id }).unwrap().remove(0);
    let found: Conditions = ask(&s, "conditions", json!({})).unwrap();
    assert!(found.items.iter().find(|c| c.id == bond.as_str()).unwrap().together.is_none());
}
