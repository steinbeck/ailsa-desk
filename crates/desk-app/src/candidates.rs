//! Candidates ready to be looked at: ranked by predicted 13C shifts, atom by atom, with coordinates for drawing.

use crate::app::{App, lock};
use crate::chem::ChemError;
use crate::search::StoredCandidates;
use crate::why::because;
use case_engine::graph::{Node, Structure};
use desk_core::command::Command;
use desk_core::desk::Receipt;
use desk_core::exec::{Done, Refusal, which_one};
use desk_core::model::named::{self, Named};
use desk_core::model::{Actor, Atom, EngineRun, Id, Kind, Origin, Ranked, Ranking};
use desk_core::state::State;
use desk_core::text;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ts_rs::TS;

/// Below this ratio of the evidences two candidates count as not separated by the shifts (a factor of ten).
const TIE: f64 = std::f64::consts::LN_10;
/// More assignments than this are not ranked while the user waits.
const MOST_ASSIGNMENTS: usize = 4000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct CandidateList {
    /// Structures in all; `items` may hold fewer.
    pub total: u32,
    /// `shiftpred 1.2.0`; none if the candidates are not ranked.
    pub predictor: Option<String>,
    pub solvent: Option<String>,
    /// Why there is no ranking.
    pub unranked: Option<desk_core::text::Text>,
    /// 95 % of right structures of this size have a smaller mean deviation, in ppm.
    pub usual_mean: Option<f64>,
    /// 95 % of right structures of this size have no more carbons outside their usual range.
    pub usual_outside: Option<u32>,
    pub items: Vec<Candidate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Candidate {
    /// Place in the ranking, 0 without one.
    pub rank: u32,
    /// InChIKey; the constitution written as text if there is none. Tautomers can share it: a candidate is named by `key`, a
    /// space and `smiles`.
    pub key: String,
    pub smiles: String,
    /// Assignments of the signals that give this structure.
    pub assignments: u32,
    /// Mean absolute deviation in ppm.
    pub mean: Option<f64>,
    pub largest: Option<f64>,
    pub largest_at: Option<Id>,
    /// Logarithm of the evidence relative to the best candidate, 0 for the best. Not a probability.
    pub support: Option<f64>,
    /// The shifts do not separate this candidate from the best one.
    pub tied: bool,
    /// Carbons further off than 95 % of the carbons of right structures, and carbons compared. One or two are normal.
    pub outside: u32,
    pub compared: u32,
    pub atoms: Vec<CandidateAtom>,
    pub bonds: Vec<CandidateBond>,
}

impl Named for Candidate {
    fn key(&self) -> &str {
        &self.key
    }

    fn smiles(&self) -> &str {
        &self.smiles
    }
}

impl Candidate {
    /// Whether both are one structure, however its double bonds are drawn. Tautomers are two.
    pub fn same(&self, other: &Self) -> bool {
        self.is_called(&other.name()) || self.constitution() == other.constitution()
    }

    fn constitution(&self) -> String {
        let node = |a: &CandidateAtom| Node { element: a.element.clone(), hydrogens: a.h, charge: a.charge };
        let bonds = self.bonds.iter().map(|b| (b.a as usize, b.b as usize, b.order));
        Structure::new(self.atoms.iter().map(node).collect(), bonds, false).identity()
    }
}

/// The candidate somebody names: by InChIKey, and by SMILES as well where tautomers share it.
pub fn find<'a>(list: &'a [Candidate], name: &str) -> Result<Option<&'a Candidate>, Refusal> {
    named::find(list, name).map_err(which_one)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct CandidateAtom {
    /// Atom of the project; none for engines that do not assign atoms.
    pub id: Option<Id>,
    pub element: String,
    pub h: u8,
    pub charge: i8,
    pub x: f64,
    pub y: f64,
    pub observed: Option<f64>,
    pub predicted: Option<f64>,
    /// Predicted minus observed.
    pub deviation: Option<f64>,
    /// Further off than 95 % of such carbons in right structures.
    pub outside: bool,
    /// The predictor knows no similar surroundings.
    pub uncertain: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct CandidateBond {
    pub a: u32,
    pub b: u32,
    pub order: u8,
    pub aromatic: bool,
}

type Cached = (String, Arc<CandidateList>);

/// Rankings are asked for repeatedly by several views; the last few are kept.
#[derive(Default)]
pub struct Cache {
    lists: Mutex<Vec<Cached>>,
    /// One ranking at a time: the second one asking for the same list finds it in the cache.
    busy: Mutex<()>,
    /// Constitutions found by each run.
    found: Mutex<HashMap<Id, Arc<BTreeSet<String>>>>,
}

impl Cache {
    /// Another project numbers its searches from 1 again.
    pub(crate) fn clear(&self) {
        lock(&self.lists).clear();
        lock(&self.found).clear();
    }
}

/// What a run found; none if it was not kept.
pub(crate) fn of_run(app: &App, run: &Id) -> Option<StoredCandidates> {
    let bytes = app.with_desk(|desk| Ok(desk.store().artefact(run.as_str(), crate::search::CANDIDATES)?)).ok()??;
    serde_json::from_slice(&bytes).ok()
}

/// The engine's record of a candidate of a list and the assignment it is shown with.
pub(crate) fn found<'s>(
    stored: &'s StoredCandidates,
    shown: &Candidate,
) -> Option<(&'s case_engine::search::Candidate, &'s Structure)> {
    let bonds: BTreeSet<(usize, usize)> =
        shown.bonds.iter().map(|b| ((b.a.min(b.b)) as usize, (b.a.max(b.b)) as usize)).collect();
    let same = |s: &Structure| {
        s.bonds.len() == bonds.len() && s.bonds.iter().all(|(a, b, _)| bonds.contains(&(*a.min(b), *a.max(b))))
    };
    stored.candidates.iter().find_map(|c| Some((c, c.assignments.iter().find(|s| same(s))?)))
}

/// The constitutions a run found, as text that is equal for equal structures; none if they were not kept.
pub(crate) fn constitutions(app: &App, run: &Id) -> Option<Arc<BTreeSet<String>>> {
    if let Some(known) = lock(&app.candidates.found).get(run) {
        return Some(Arc::clone(known));
    }
    let stored = of_run(app, run)?;
    let found: Arc<BTreeSet<String>> = Arc::new(stored.candidates.into_iter().map(|c| c.identity).collect());
    lock(&app.candidates.found).insert(run.clone(), Arc::clone(&found));
    Some(found)
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn chem_refusal(e: &ChemError) -> Refusal {
    Refusal {
        code: "chem".into(),
        text: because(
            "The structures could not be compared with the shifts: {}.",
            "Die Strukturen ließen sich nicht mit den Verschiebungen vergleichen: {}.",
            e,
        ),
    }
}

fn to_mol(s: &Structure) -> Value {
    json!({
        "atoms": s.nodes.iter().enumerate().map(|(i, n)| json!({
            "id": i + 1, "element": n.element, "h": n.hydrogens, "charge": n.charge,
        })).collect::<Vec<_>>(),
        "bonds": s.bonds.iter().map(|(a, b, o)| json!({ "a": a + 1, "b": b + 1, "order": o })).collect::<Vec<_>>(),
    })
}

/// Candidates kept in the record; the complete list is made again from the run when needed.
const RECORDED: usize = 24;

/// Ranks the candidates of a run and writes the order into the project, so that conclusions can refer to it.
pub fn record(app: &Arc<App>, actor: &Actor, why: Option<String>, run: &Id) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    if state.get::<EngineRun>(run).is_none() {
        return Err(Refusal::not_found(run));
    }
    let bytes = app.with_desk(|desk| Ok(desk.store().artefact(run.as_str(), crate::search::CANDIDATES)?))?;
    let stored: StoredCandidates = bytes.and_then(|b| serde_json::from_slice(&b).ok()).ok_or_else(|| {
        Refusal::invalid(text!("This search has no candidates.", "Diese Suche hat keine Kandidaten."))
    })?;
    let list = list(app, run.as_str(), &stored, &state, RECORDED)?;
    if let Some(why_not) = &list.unranked {
        return Err(Refusal::invalid(why_not.clone()));
    }
    let best: Vec<Ranked> = list
        .items
        .iter()
        .filter_map(|c| {
            Some(Ranked {
                rank: c.rank,
                key: c.key.clone(),
                smiles: c.smiles.clone(),
                mean_deviation: c.mean?,
                largest_deviation: c.largest?,
                largest_at: c.largest_at.clone(),
                support: c.support?,
                tied: c.tied,
            })
        })
        .collect();
    app.change(|desk| {
        desk.record(actor, Command::CandidatesRank { run: run.clone() }, why, |tx| {
            let id = tx.new_id(Kind::Ranking);
            let said = match best.first() {
                Some(first) => text!(
                    "Ranked {} ⟨candidate|candidates⟩; the first deviates by {:.1} ppm on average",
                    "{} ⟨Kandidat|Kandidaten⟩ geordnet; der erste weicht im Mittel um {:.1} ppm ab";
                    list.total, first.mean_deviation
                ),
                None => text!("Nothing to rank", "Nichts zu ordnen"),
            };
            tx.put(Ranking {
                id: id.clone(),
                run: run.clone(),
                predictor: list.predictor.clone().unwrap_or_default(),
                solvent: list.solvent.clone(),
                best,
                total: list.total,
                origin: Origin::of(actor),
            });
            Ok(Done::with(said, vec![id]))
        })
    })
}

/// The measured 13C shifts as the ranking wants them, by the atoms they were given to if the candidates know these.
pub(crate) fn observed(atoms: &[Id], state: &State, assigned: bool) -> Vec<Value> {
    let line = |(i, id): (usize, &Id)| {
        let atom = state.get::<Atom>(id).filter(|a| a.element == "C")?;
        let mut line = json!({ "shift": atom.shift?, "h": atom.hydrogens.decided() });
        if assigned {
            line["atom"] = json!(i + 1);
        }
        Some(line)
    };
    atoms.iter().enumerate().filter_map(line).collect()
}

/// The `most` best candidates of a search, ranked if possible.
///
/// `name` identifies the search and the shifts it is compared with.
pub fn list(
    app: &App,
    name: &str,
    stored: &StoredCandidates,
    state: &State,
    most: usize,
) -> Result<Arc<CandidateList>, Refusal> {
    // An engine that knows the formula only cannot say which carbon is which; the signals then go where they fit best.
    let assigned = stored.candidates.iter().flat_map(|c| &c.assignments).all(|s| s.assigned);
    let observed = observed(&stored.atoms, state, assigned);
    let solvent = state.sample().solvent;
    let name =
        format!("{name} {most} {solvent:?} {}", desk_core::store::sha256_hex(json!(observed).to_string().as_bytes()));
    let find = || lock(&app.candidates.lists).iter().find(|(n, _)| *n == name).map(|(_, list)| Arc::clone(list));
    if let Some(list) = find() {
        return Ok(list);
    }
    let _busy = lock(&app.candidates.busy);
    if let Some(list) = find() {
        return Ok(list);
    }
    let list = Arc::new(make(app, stored, &observed, solvent, most)?);
    let mut lists = lock(&app.candidates.lists);
    lists.push((name, Arc::clone(&list)));
    if lists.len() > 6 {
        lists.remove(0);
    }
    Ok(list)
}

fn make(
    app: &App,
    stored: &StoredCandidates,
    observed: &[Value],
    solvent: Option<String>,
    most: usize,
) -> Result<CandidateList, Refusal> {
    let total = count(stored.candidates.len());
    let assignments: usize = stored.candidates.iter().map(|c| c.assignments.len()).sum();
    let unranked = if stored.candidates.is_empty() {
        None
    } else if observed.is_empty() {
        Some(text!("No atom has a 13C shift yet.", "Noch hat kein Atom eine 13C-Verschiebung."))
    } else if assignments > MOST_ASSIGNMENTS {
        Some(text!(
            "Too many to rank while you wait; start a search to rank them all.",
            "Zu viele, um sie nebenbei zu ordnen; starte eine Suche, um alle zu ordnen."
        ))
    } else {
        let list = ranked(app, stored, observed, solvent.as_deref(), most)?;
        return Ok(CandidateList { total, ..list });
    };
    let first: Vec<(&case_engine::search::Candidate, &Structure)> =
        stored.candidates.iter().take(most).filter_map(|c| Some((c, c.assignments.first()?))).collect();
    let mut items = Vec::new();
    for (candidate, structure) in first {
        let mut item = drawn(app, stored, structure)?;
        item.assignments = count(candidate.assignments.len());
        items.push(item);
    }
    Ok(CandidateList { total, predictor: None, solvent, unranked, usual_mean: None, usual_outside: None, items })
}

pub(crate) fn ranked(
    app: &App,
    stored: &StoredCandidates,
    observed: &[Value],
    solvent: Option<&str>,
    most: usize,
) -> Result<CandidateList, Refusal> {
    let all: Vec<(&case_engine::search::Candidate, &Structure)> =
        stored.candidates.iter().flat_map(|c| c.assignments.iter().map(move |s| (c, s))).collect();
    let mols: Vec<Value> = all.iter().map(|(_, s)| to_mol(s)).collect();
    let ask = |solvent: Option<&str>| {
        app.chem.call(
            "rank.candidates",
            // Twice as many, because of the repetitions left out below.
            json!({ "candidates": mols, "observed": observed, "solvent": solvent, "details": 2 * most }),
            Duration::from_secs(120),
        )
    };
    let answer = match ask(solvent) {
        // A solvent the predictor does not know is treated as an unknown one.
        Err(ChemError::Call { kind, .. }) if kind == "invalid_params" && solvent.is_some() => ask(None),
        other => other,
    }
    .map_err(|e| chem_refusal(&e))?;
    let number = |v: &Value, key: &str| v.get(key).and_then(Value::as_f64);
    let whole = |v: &Value, key: &str| v.get(key).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
    let ranking = answer.get("ranking").and_then(Value::as_array).cloned().unwrap_or_default();
    let best = ranking.first().and_then(|r| number(r, "log_evidence"));
    let mut items: Vec<Candidate> = Vec::new();
    // The service tells structures apart by the places of their double bonds as well. Two ways to draw them, as in a
    // cyclobutadiene, are one candidate here; the one that fits better stands for it.
    let mut listed: BTreeSet<&str> = BTreeSet::new();
    for entry in &ranking {
        let Some((candidate, structure)) = whole(entry, "candidate").and_then(|i| all.get(i)) else { continue };
        if items.len() >= most || !listed.insert(&candidate.identity) {
            continue;
        }
        let mut item = drawn(app, stored, structure)?;
        item.rank = whole(entry, "rank").map_or(0, |_| count(items.len() + 1));
        if let Some(key) = entry.get("inchikey").and_then(Value::as_str) {
            item.key = key.to_owned();
        }
        if let Some(smiles) = entry.get("smiles").and_then(Value::as_str) {
            item.smiles = smiles.to_owned();
        }
        item.assignments = count(candidate.assignments.len());
        item.mean = number(entry, "mae");
        item.largest = number(entry, "max_error");
        let named = structure.assigned.then(|| whole(entry, "worst_atom")).flatten();
        item.largest_at = named.and_then(|n| stored.atoms.get(n.checked_sub(1)?).cloned());
        item.support = number(entry, "log_evidence").zip(best).map(|(e, b)| e - b);
        item.tied = item.rank > 1 && item.support.is_some_and(|s| s > -TIE);
        item.compared = whole(entry, "compared").map_or(0, count);
        let rows = entry.get("atoms").and_then(Value::as_array).cloned().unwrap_or_default();
        for row in rows {
            let Some(atom) = whole(&row, "atom").and_then(|n| item.atoms.get_mut(n.checked_sub(1)?)) else { continue };
            atom.observed = number(&row, "observed");
            atom.predicted = number(&row, "predicted");
            atom.deviation = number(&row, "error");
            atom.uncertain = row.get("status").and_then(Value::as_str) == Some("unknown_environment");
            atom.outside = atom.deviation.zip(number(&row, "usual95")).is_some_and(|(off, usual)| off.abs() > usual);
        }
        item.outside = count(item.atoms.iter().filter(|a| a.outside).count());
        items.push(item);
    }
    let model = |key: &str| answer.pointer(&format!("/model/{key}")).and_then(Value::as_str).unwrap_or("").to_owned();
    Ok(CandidateList {
        total: 0,
        predictor: Some(format!("{} {}", model("name"), model("version"))),
        solvent: answer.get("solvent").and_then(Value::as_str).map(str::to_owned),
        unranked: None,
        usual_mean: number(&answer, "usual_mae95"),
        usual_outside: whole(&answer, "usual_outside95").map(count),
        items,
    })
}

/// A structure with coordinates, before anything is known about its shifts.
pub(crate) fn drawn(app: &App, stored: &StoredCandidates, s: &Structure) -> Result<Candidate, Refusal> {
    #[derive(Deserialize)]
    struct Place {
        id: usize,
        charge: i8,
        x: f64,
        y: f64,
    }
    #[derive(Deserialize)]
    struct Line {
        a: usize,
        b: usize,
        order: u8,
        aromatic: bool,
    }
    #[derive(Deserialize)]
    struct Layout {
        atoms: Vec<Place>,
        bonds: Vec<Line>,
        smiles: String,
        inchikey: Option<String>,
    }
    let answer = app
        .chem
        .call("mol.layout", json!({ "mol": to_mol(s) }), Duration::from_secs(20))
        .map_err(|e| chem_refusal(&e))?;
    let layout: Layout = serde_json::from_value(answer)
        .map_err(|e| chem_refusal(&ChemError::Call { kind: "shape".into(), message: e.to_string() }))?;
    let places: HashMap<usize, &Place> = layout.atoms.iter().map(|p| (p.id, p)).collect();
    let atoms = s
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let place = places.get(&(i + 1));
            let (x, y) = place.map(|p| (p.x, p.y)).unwrap_or_default();
            CandidateAtom {
                id: s.assigned.then(|| stored.atoms.get(i).cloned()).flatten(),
                element: n.element.clone(),
                h: n.hydrogens,
                // From where the bonds are from: a nitro group is searched with five bonds and drawn with charges.
                charge: place.map_or(n.charge, |p| p.charge),
                x,
                y,
                observed: None,
                predicted: None,
                deviation: None,
                outside: false,
                uncertain: false,
            }
        })
        .collect();
    let bonds = layout
        .bonds
        .iter()
        .filter_map(|l| {
            Some(CandidateBond {
                a: count(l.a.checked_sub(1)?),
                b: count(l.b.checked_sub(1)?),
                order: l.order,
                aromatic: l.aromatic,
            })
        })
        .collect();
    Ok(Candidate {
        rank: 0,
        key: layout.inchikey.unwrap_or_else(|| s.identity()),
        smiles: layout.smiles,
        assignments: 1,
        mean: None,
        largest: None,
        largest_at: None,
        support: None,
        tied: false,
        outside: 0,
        compared: 0,
        atoms,
        bonds,
    })
}
