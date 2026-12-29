//! What has to be said beside a result, in the cases a reviewer built to get a wrong structure past the checks. Asked over
//! the protocol, as the interface asks. Needs LSD and the chemistry service.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::{Session, length, session, settled};
use desk_ai::{Call, Tools};
use desk_app::ai::tools::{Access, CaseTools};
use desk_app::candidates::{Candidate, CandidateList};
use desk_app::output::report::report;
use desk_app::output::signals::Paths;
use desk_app::rpc::{Reply, handle};
use desk_core::model::{Actor, EngineRun, Id, Link, LinkKind, LinkStatus, Ranking};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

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

fn ask(s: &Session, method: &str, params: Value) -> Value {
    match handle(&s.app, method, params).unwrap_or_else(|e| panic!("{method}: {e}")) {
        Reply::Json(value) => value,
        Reply::Data(..) => panic!("no data expected"),
    }
}

fn run(s: &Session, cmd: &str, args: Value) -> Value {
    ask(s, "run", json!({ "command": { "cmd": cmd, "args": args } }))
}

fn set_link(s: &Session, link: &Id, status: &str, reach: Option<[u8; 2]>) {
    run(s, "links.set", json!({ "links": [link], "status": status, "a": null, "b": null, "reach": reach }));
}

fn hmbc(s: &Session, carbon: f64, proton_on: f64) -> Id {
    let (c, h) = (s.atom(carbon).id, s.atom(proton_on).id);
    let state = s.app.state().unwrap();
    state.all::<Link>().find(|l| l.kind == LinkKind::Hmbc && l.a.contains(&c) && l.b.contains(&h)).unwrap().id.clone()
}

fn candidates(s: &Session) -> Vec<Candidate> {
    serde_json::from_value::<CandidateList>(ask(s, "candidates", json!({ "most": 50 }))).unwrap().items
}

fn checks(s: &Session) -> Vec<Value> {
    ask(s, "checks", json!({})).as_array().unwrap().clone()
}

fn kind<'a>(list: &'a [Value], kind: &str) -> Option<&'a Value> {
    list.iter().find(|c| c["kind"] == kind)
}

fn refs(check: &Value) -> BTreeSet<Id> {
    check["refs"].as_array().unwrap().iter().map(|r| Id::from(r.as_str().unwrap())).collect()
}

fn en(value: &Value) -> &str {
    value["text"]["en"].as_str().unwrap()
}

fn sentences(value: &Value) -> Vec<&str> {
    value.as_array().unwrap().iter().map(en).collect()
}

/// A ranked search in the record, which a conclusion needs.
fn recorded(s: &Session) -> Id {
    recorded_with(s, None)
}

fn recorded_with(s: &Session, long_range: Option<u8>) -> Id {
    let id = Id::from(run(s, "search.start", json!({ "long_range": long_range }))["created"][0].as_str().unwrap());
    let end = Instant::now() + Duration::from_secs(60);
    while s.app.is_busy_with(&id) || !s.app.state().unwrap().all::<Ranking>().any(|k| k.run == id) {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(20));
    }
    id
}

/// Concludes on a candidate with everything the draft offers, as the window does.
fn conclude(s: &Session, key: &str) -> Value {
    recorded(s);
    let draft = ask(s, "conclusion.draft", json!({ "key": key }));
    declare(s, key, &draft);
    draft
}

fn declare(s: &Session, key: &str, draft: &Value) {
    let take = |list: &Value| -> Vec<Value> {
        list.as_array().unwrap().iter().map(|o| json!({ "text": en(o), "refs": o["refs"] })).collect()
    };
    let (support, open) = (take(&draft["support"]), take(&draft["open"]));
    run(s, "conclusion.declare", json!({ "kind": "proposal", "key": key, "support": support, "open": open }));
}

/// Everything the report says about doubts, wherever it stands.
fn reported(s: &Session) -> String {
    let (report, _) = report(&s.app).unwrap();
    let mut said: Vec<String> = report.open.iter().map(|c| c.text.en.clone()).collect();
    said.extend(report.checks.iter().map(|c| c.text.en.clone()));
    said.join("\n")
}

#[test]
fn a_shift_away_from_its_own_signal_is_an_objection_everywhere() {
    let Some(s) = ready() else { return };
    set_link(&s, &hmbc(&s, 107.20, 29.43), "used", None);
    settled(&s);
    let first = candidates(&s).remove(0);
    assert!(kind(&checks(&s), "poor_fit").is_some(), "the wrong structure fits badly at first");
    assert!(kind(&checks(&s), "shift_off_signal").is_none());
    // One digit less is no other value.
    let round = s.atom(47.54).id;
    let set = |atom: &Id, shift: f64| {
        let rest = json!({ "atom": atom, "shift": shift, "hydrogens": null, "hybrid": null, "charge": null,
            "valence": null, "proton_shifts": null });
        run(&s, "atoms.set", rest);
    };
    set(&round, 47.5);
    // Entered as the wrong structure would have it.
    let mut wrong = BTreeSet::new();
    for atom in first.atoms.iter().filter(|a| a.outside) {
        set(atom.id.as_ref().unwrap(), (atom.predicted.unwrap() * 10.0).round() / 10.0);
        wrong.insert(atom.id.clone().unwrap());
    }
    assert!(wrong.len() >= 3);
    settled(&s);
    let list = checks(&s);
    assert!(kind(&list, "poor_fit").is_none(), "the danger: it now seems to fit");
    let said = kind(&list, "shift_off_signal").expect("nothing says that the shifts are not those measured");
    assert_eq!((said["weight"].as_str(), refs(said)), (Some("objection"), wrong.clone()));
    let state = s.app.state().unwrap();
    let one = state.get::<desk_core::model::Atom>(wrong.first().unwrap()).unwrap();
    assert!(en(said).contains(&format!("{:.2}", one.shift.unwrap())), "{}", en(said));

    let draft = conclude(&s, &candidates(&s)[0].key);
    let open = draft["open"].as_array().unwrap();
    assert!(open.iter().any(|o| o["needed"] == true && refs(o) == wrong), "{draft}");
    assert!(reported(&s).contains(en(said)));

    // A carbon typed in where no signal lies.
    run(&s, "atoms.remove", json!({ "atoms": [s.atom(38.13).id] }));
    let typed = json!({ "element": "C", "shift": 45.0, "hydrogens": [1], "hybrid": ["sp3"], "proton_shifts": [2.1],
        "peak": null });
    let typed = Id::from(run(&s, "atoms.add", typed)["created"][0].as_str().unwrap());
    settled(&s);
    assert_eq!(refs(kind(&checks(&s), "shift_unmeasured").unwrap()), BTreeSet::from([typed]));
}

#[test]
fn carbons_without_a_shift_are_counted_and_named() {
    let Some(s) = ready() else { return };
    let gone: BTreeSet<Id> = [199.95, 163.11, 117.32].map(|x| s.atom(x).id).into();
    run(&s, "atoms.clear_shift", json!({ "atoms": gone }));
    let state = s.app.state().unwrap();
    for id in &gone {
        let atom = state.get::<desk_core::model::Atom>(id).unwrap();
        assert!(atom.shift.is_none() && atom.peak.is_none() && atom.hydrogens.allowed == [0]);
    }
    settled(&s);
    let first = candidates(&s).remove(0);
    assert_eq!(first.compared, 11);
    let list = checks(&s);
    let said = kind(&list, "shifts_missing").expect("nothing says that three carbons were not compared");
    assert_eq!((said["weight"].as_str(), refs(said)), (Some("caution"), gone));
    assert!(en(said).contains("3 of 14"), "{}", en(said));
    let draft = conclude(&s, &first.key);
    assert!(sentences(&draft["support"]).iter().any(|t| t.contains("11 of its 14 carbons")), "{draft}");
    assert!(reported(&s).contains(en(said)));
    // With all shifts there, the number stands beside the mean as well.
    s.app.change(|desk| desk.withdraw(&Actor::Human, clearing(desk))).unwrap();
    settled(&s);
    assert!(kind(&checks(&s), "shifts_missing").is_none());
    let draft = ask(&s, "conclusion.draft", json!({ "key": candidates(&s)[0].key }));
    assert!(sentences(&draft["support"]).iter().any(|t| t.contains("all 14 carbons")), "{draft}");
}

/// The step that took the shifts away.
fn clearing(desk: &desk_core::desk::Desk) -> u64 {
    let entries = desk.journal().entries();
    entries.iter().rev().find(|e| e.command.known().is_some_and(|c| c.name() == "atoms.clear_shift")).unwrap().step
}

/// The later searches let correlations reach further. Their orders hold the same structure, at a place among many more.
#[test]
fn a_conclusion_rests_on_the_search_with_the_present_entries() {
    let Some(s) = ready() else { return };
    let key = candidates(&s)[0].key.clone();
    let kept = recorded(&s);
    let wider = recorded_with(&s, Some(1));
    let state = s.app.state().unwrap();
    let total = |run: &Id| state.all::<Ranking>().find(|k| k.run == *run).unwrap().total;
    assert!(total(&wider) > total(&kept), "both searches found as many, so this proves nothing");

    let draft = ask(&s, "conclusion.draft", json!({ "key": key }));
    assert_eq!(draft["run"], json!(kept));
    declare(&s, &key, &draft);
    let (report, _) = report(&s.app).unwrap();
    assert_eq!(report.place, Some([1, total(&kept)]));
    assert!(!report.outdated, "no entry was changed");
}

#[test]
fn a_conclusion_on_another_candidate_is_judged_by_that_one() {
    let Some(s) = ready() else { return };
    let all = candidates(&s);
    let (first, second) = (&all[0], &all[1]);
    assert!(first.mean.unwrap() < 2.0 && second.mean.unwrap() > 5.0);
    recorded(&s);
    let draft = ask(&s, "conclusion.draft", json!({ "key": second.key }));
    // What speaks against it is no support.
    assert!(!sentences(&draft["support"]).iter().any(|t| t.contains("ppm")), "{}", draft["support"]);
    let open = sentences(&draft["open"]).join("\n");
    assert!(open.contains("Candidate 2 fits the 13C shifts badly: 7."), "{open}");
    assert!(!open.contains("first candidate:"), "{open}");

    conclude(&s, &second.key);
    let list = checks(&s);
    for (what, needed) in [("poor_fit", "objection"), ("not_first", "objection")] {
        assert_eq!(kind(&list, what).unwrap_or_else(|| panic!("{what}: {list:?}"))["weight"], needed);
    }
    assert!(kind(&list, "one_atom_off").is_none(), "that is said about the first one");
    // The correlations held against it are those a separate count finds in its drawing.
    let state = s.app.state().unwrap();
    let held: Vec<&Link> =
        state.all::<Link>().filter(|l| l.status == LinkStatus::Held && l.kind != LinkKind::OneBond).collect();
    let far = |c: &Candidate, further: bool| -> BTreeSet<Id> {
        let spans = |l: &&&Link| length(c, l).is_some_and(|n| if further { n > 4 } else { n == 4 });
        held.iter().filter(spans).map(|l| l.id.clone()).collect()
    };
    assert_eq!(refs(kind(&list, "held_back_violated").unwrap()), far(second, true));
    assert_eq!(refs(kind(&list, "held_back_long").unwrap()), far(second, false));
    assert_ne!(far(first, true), far(second, true), "the two do not differ, so this proves nothing");
    // Bonds without support are bonds of the structure drawn.
    let bonds: BTreeSet<BTreeSet<String>> = second
        .bonds
        .iter()
        .map(|b| [b.a, b.b].map(|i| label(&s, second.atoms[i as usize].id.as_ref().unwrap())).into())
        .collect();
    let bare = en(kind(&list, "unsupported").unwrap());
    let named = bare.split(['.', ' ', ',']).filter(|w| w.contains('–'));
    for name in named {
        let ends: BTreeSet<String> = name.split('–').map(str::to_owned).collect();
        assert!(bonds.contains(&ends), "{name} is no bond of the structure concluded on: {bare}");
    }
    let said = reported(&s);
    assert!(
        said.contains("Candidate 2 fits the 13C shifts badly") && !said.contains("in the first candidate"),
        "{said}"
    );
}

fn label(s: &Session, id: &Id) -> String {
    s.app.state().unwrap().get::<desk_core::model::Atom>(id).unwrap().label.clone()
}

#[test]
fn a_correlation_allowed_to_span_four_bonds_is_named() {
    let Some(s) = ready() else { return };
    let decisive = hmbc(&s, 163.11, 17.83);
    set_link(&s, &decisive, "used", Some([2, 4]));
    settled(&s);
    let first = candidates(&s).remove(0);
    let state = s.app.state().unwrap();
    assert_eq!(length(&first, state.get::<Link>(&decisive).unwrap()), Some(4));
    let list = checks(&s);
    let said = kind(&list, "longer_allowed").expect("nothing says that the result rests on a coupling over four bonds");
    assert_eq!((said["weight"].as_str(), refs(said)), (Some("caution"), BTreeSet::from([decisive.clone()])));
    assert!(!en(kind(&list, "long_range_not_tried").unwrap()).starts_with("All correlations"));
    let draft = conclude(&s, &first.key);
    let all = &draft["support"].as_array().unwrap()[0];
    assert!(en(all).contains("Longer than usual") && en(all).contains(": 4"), "{all}");
    assert!(sentences(&draft["open"]).contains(&en(said)));
    assert!(reported(&s).contains(en(said)));
}

#[test]
fn what_was_tried_is_counted_by_what_happened() {
    let Some(s) = ready() else { return };
    assert!(kind(&checks(&s), "tried").is_none());
    let (misleading, decisive) = (hmbc(&s, 107.20, 29.43), hmbc(&s, 163.11, 17.83));
    // In and out again: two other sets of entries, nothing left of it.
    set_link(&s, &misleading, "used", None);
    s.app.change(|desk| desk.undo(&Actor::Human)).unwrap();
    // Without a part in the search either way.
    set_link(&s, &decisive, "rejected", None);
    set_link(&s, &decisive, "used", Some([2, 4]));
    settled(&s);
    let list = checks(&s);
    let said = kind(&list, "tried").expect("nothing says what was tried");
    assert_eq!(refs(said), BTreeSet::from([misleading.clone(), decisive.clone()]));
    let words = en(said);
    for part in
        ["2 correlations", "3 times", "1 of these steps was taken back", "changed 3 times", "no search was started"]
    {
        assert!(words.contains(part), "{part}: {words}");
    }
    let draft = conclude(&s, &candidates(&s)[0].key);
    assert!(sentences(&draft["open"]).iter().any(|t| t.starts_with("2 correlations were switched")), "{draft}");
    let after = checks(&s);
    assert!(en(kind(&after, "tried").unwrap()).contains("1 search was started"));
    assert_eq!(s.app.state().unwrap().all::<EngineRun>().count(), 1);
}

#[test]
fn the_rival_is_named_by_the_order_and_by_the_mean() {
    let Some(s) = ready() else { return };
    let all = candidates(&s);
    let means: Vec<f64> = all.iter().map(|c| c.mean.unwrap()).collect();
    let closest = all[1..].iter().min_by(|a, b| a.mean.unwrap().total_cmp(&b.mean.unwrap())).unwrap();
    assert!(means[1] > closest.mean.unwrap(), "order and mean agree here, so this proves nothing: {means:?}");
    recorded(&s);
    let draft = ask(&s, "conclusion.draft", json!({ "key": all[0].key }));
    let rivals = sentences(&draft["open"]).into_iter().filter(|t| t.contains("rival")).collect::<Vec<_>>().join("\n");
    assert!(rivals.contains(&all[1].smiles) && rivals.contains(&closest.smiles), "{rivals}");
}

#[test]
fn a_search_cut_short_does_not_claim_that_there_is_more() {
    let Some(s) = ready() else { return };
    let all = candidates(&s).len();
    // Enough solutions for all structures, too few for all their assignments.
    let limit = json!({ "engine": null, "time_limit_s": null, "max_solutions": 24, "long_range": null,
        "forbidden_rings": null, "bredt": null, "max_combinations": null, "extra_lsd": null });
    run(&s, "search.set", limit);
    let run = recorded(&s);
    let state = s.app.state().unwrap();
    let ended = state.get::<EngineRun>(&run).unwrap();
    assert!(!ended.outcome.is_complete(), "{:?}", ended.outcome);
    let list = ask(&s, "checks", json!({ "run": run })).as_array().unwrap().clone();
    let said = en(kind(&list, "incomplete").unwrap());
    assert!(said.contains("There may be more") && !said.contains("not all"), "{said}");
    assert!(ended.structures as usize <= all);
}

#[test]
fn what_the_settings_let_be_longer_and_what_is_held_shorter_is_named() {
    let Some(s) = ready() else { return };
    let decisive = hmbc(&s, 163.11, 17.83);
    set_link(&s, &decisive, "used", None);
    let limit = json!({ "engine": null, "time_limit_s": null, "max_solutions": null, "long_range": 1,
        "forbidden_rings": null, "bredt": null, "max_combinations": null, "extra_lsd": null });
    run(&s, "search.set", limit);
    settled(&s);
    let first = candidates(&s).remove(0);
    let state = s.app.state().unwrap();
    let long: BTreeSet<Id> = state
        .all::<Link>()
        .filter(|l| l.status == LinkStatus::Used && l.kind != LinkKind::OneBond)
        .filter(|l| length(&first, l).unwrap() > 3)
        .map(|l| l.id.clone())
        .collect();
    assert_eq!(long, BTreeSet::from([decisive]));
    assert_eq!(refs(kind(&checks(&s), "longer_tolerated").expect("nothing says which one is long")), long);
    let short = hmbc(&s, 57.93, 19.70);
    set_link(&s, &short, "used", Some([2, 2]));
    settled(&s);
    assert_eq!(refs(kind(&checks(&s), "reach_narrowed").unwrap()), BTreeSet::from([short]));
}

/// What a sentence about shifts rests on are the shifts: all of them, and those first that say most.
#[test]
fn sentences_about_shifts_lead_to_the_shifts() {
    let Some(s) = ready() else { return };
    recorded(&s);
    let list = candidates(&s);
    let (first, rival) = (&list[0], &list[1]);
    let draft = ask(&s, "conclusion.draft", json!({ "key": first.key }));
    let of = |part: &str, start: &str| -> Vec<Id> {
        let offers = draft[part].as_array().unwrap();
        let one = offers.iter().find(|o| en(o).starts_with(start)).unwrap_or_else(|| panic!("{start}: {draft}"));
        one["refs"].as_array().unwrap().iter().map(|r| Id::from(r.as_str().unwrap())).collect()
    };
    let predicted =
        |c: &Candidate, id: &Id| c.atoms.iter().find(|a| a.id.as_ref() == Some(id)).unwrap().predicted.unwrap();
    let measured = |id: &Id| s.app.state().unwrap().get::<desk_core::model::Atom>(id).unwrap().shift.unwrap();
    let falls = |values: Vec<f64>| values.windows(2).all(|w| w[0].abs() >= w[1].abs() - 1e-9);

    let mean = of("support", "Its predicted 13C shifts");
    assert_eq!(mean.len(), 15, "14 carbons and the search: {mean:?}");
    assert!(falls(mean[..14].iter().map(|id| predicted(first, id) - measured(id)).collect()), "{mean:?}");
    let strongest = of("open", "Strongest rival");
    assert_eq!(strongest.len(), 15, "{strongest:?}");
    assert!(falls(strongest[..14].iter().map(|id| predicted(first, id) - predicted(rival, id)).collect()));
}

fn declared(s: &Session, key: &str, search: Option<&Id>) -> Result<(), String> {
    let run = search.map(ToString::to_string);
    let refs = [s.atom(199.95).id];
    let args = json!({
        "kind": "proposal", "key": key, "support": [{ "text": "It fits.", "refs": refs }], "open": [], "run": run
    });
    let command = json!({ "command": { "cmd": "conclusion.declare", "args": args } });
    handle(&s.app, "run", command).map(|_| ()).map_err(|refusal| refusal.text.en)
}

/// Searches with long-range couplings are a test of a result, not its source. They hold the same structures and more, and
/// the last of them was taken for the one concluded from.
#[test]
fn a_conclusion_rests_on_the_search_of_the_present_entries() {
    let Some(s) = ready() else { return };
    let own = recorded(&s);
    let wide =
        [1, 2].map(|n| Id::from(run(&s, "search.start", json!({ "long_range": n }))["created"][0].as_str().unwrap()));
    let state = || s.app.state().unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    while wide.iter().any(|id| s.app.is_busy_with(id) || !state().all::<Ranking>().any(|k| k.run == *id)) {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(20));
    }
    let found = |id: &Id| state().get::<EngineRun>(id).unwrap().structures;
    assert!(found(&own) < found(&wide[0]) && found(&wide[0]) < found(&wide[1]));
    let first = candidates(&s)[0].key.clone();
    let rests_on = || {
        let state = state();
        let standing = state.all::<desk_core::model::Conclusion>().find(|c| !c.withdrawn).unwrap();
        state.get::<Ranking>(standing.ranking.as_ref().unwrap()).unwrap().run.clone()
    };

    // An AI first: what a person concluded it could not replace.
    let actor = Actor::Ai { run: "ai1".into(), model: "test".into() };
    let step = s.app.with_desk(|d| Ok(d.journal().last_step())).unwrap();
    s.app
        .with_desk(|d| {
            d.guard().saw("ai1", step);
            Ok(())
        })
        .unwrap();
    let tools = CaseTools::new(Arc::clone(&s.app), actor, Access::Solve);
    let input = json!({
        "kind": "proposal", "key": first, "support": [{ "text": "It fits.", "refs": [s.atom(199.95).id] }], "open": [],
        "why": "the smallest deviation"
    });
    let told = tools.call("conclusion.declare", input, &Call::alone());
    assert!(!told.is_error, "{}", told.text);
    assert_eq!(rests_on(), own);

    declared(&s, &first, None).unwrap();
    assert_eq!(rests_on(), own);
    let (said, _) = report(&s.app).unwrap();
    assert_eq!((said.place, said.outdated, said.complete), (Some([1, found(&own)]), false, Some(true)));
    assert!(said.searches.iter().all(|r| r.basis == (r.id == own)));

    // One named on purpose is taken, and that no entry was changed stays true.
    declared(&s, &first, Some(&wide[0])).unwrap();
    assert_eq!(rests_on(), wide[0]);
    let (said, _) = report(&s.app).unwrap();
    assert_eq!((said.place, said.outdated), (Some([1, found(&wide[0])]), false));

    // A structure only the wider search has: nobody is told that it fits the entries as they are.
    let has =
        |id: &Id, key: &str| state().all::<Ranking>().any(|k| k.run == *id && k.best.iter().any(|c| c.key == key));
    let state = state();
    let wider = state.all::<Ranking>().find(|k| k.run == wide[1]).unwrap();
    let only = wider.best.iter().find(|c| !has(&own, &c.key)).unwrap().key.clone();
    let refused = declared(&s, &only, None).unwrap_err();
    assert!(refused.contains(wide[1].as_str()) || refused.contains(wide[0].as_str()), "{refused}");
    declared(&s, &only, Some(&wide[1])).unwrap();
}

/// An atom taken out of the list: nothing is searched, and nobody else judges by the list that is left.
#[test]
fn with_an_atom_missing_nothing_is_judged() {
    let Some(s) = ready() else { return };
    let link = hmbc(&s, 163.11, 17.83);
    run(&s, "atoms.remove", json!({ "atoms": [s.atom(117.32).id] }));
    for (method, params) in
        [("idea", json!({ "text": "CC1CCC2(C)C(=O)c3ccoc3CC12C" })), ("what_if", json!({ "links": [link] }))]
    {
        let refused = handle(&s.app, method, params).map(|_| ()).unwrap_err();
        assert!(refused.code == "first" && refused.text.en.contains('C'), "{method}: {refused}");
    }
}

/// Equivalent atoms share a signal; whichever of them it is, the correlation says the same.
#[test]
fn equivalent_atoms_leave_nothing_open() {
    let Some(s) = ready() else { return };
    recorded(&s);
    let open = |s: &Session| kind(&checks(s), "ambiguous").map(|c| refs(c).len()).unwrap_or_default();
    let (first, second) = (s.atom(142.80).id, s.atom(107.20).id);
    let before = open(&s);
    let both = |status: &str| {
        let link = hmbc(&s, 163.11, 107.20);
        let args = json!({ "links": [link], "status": status, "a": null, "b": [first, second], "reach": null });
        run(&s, "links.set", args);
        settled(&s);
        link
    };
    let link = both("used");
    assert_eq!(open(&s), before + 1, "two different atoms are an open question");
    s.app
        .change(|desk| {
            desk.record(&Actor::App, desk_core::command::Command::AppRecord { what: "test".into() }, None, |tx| {
                for id in [&first, &second] {
                    let mut atom = tx.get::<desk_core::model::Atom>(id).unwrap().clone();
                    atom.equivalent = Some("e1".into());
                    tx.put(atom);
                }
                Ok(desk_core::exec::Done::new(desk_core::text::Text::same("equivalent")))
            })
        })
        .unwrap();
    settled(&s);
    let listed = checks(&s);
    assert!(kind(&listed, "ambiguous").is_none_or(|c| !refs(c).contains(&link)), "{listed:?}");

    // An HSQC peak of the two joins each with its own proton, however far they lie from each other.
    let state = s.app.state().unwrap();
    let one_bond = state.all::<Link>().find(|l| l.kind == LinkKind::OneBond).unwrap();
    let shared = Link { a: vec![first.clone(), second.clone()], b: vec![first, second], ..one_bond.clone() };
    assert_eq!(Paths::of(&candidates(&s)[0]).shortest(&shared), Some(1));
}

#[test]
fn strong_correlations_somebody_rejected_are_named() {
    let Some(s) = ready() else { return };
    let named = |s: &Session| kind(&checks(s), "strong_rejected").cloned();
    assert!(named(&s).is_none(), "satellites the app struck out itself are no decision of anybody");
    let (one, other) = (hmbc(&s, 142.80, 107.20), hmbc(&s, 163.11, 107.20));
    let turned = |status: LinkStatus| {
        let what = desk_core::command::Command::AppRecord { what: "test".into() };
        let done = s.app.change(|desk| {
            desk.record(&Actor::App, what, None, |tx| {
                tx.put(Link { status, ..tx.get::<Link>(&one).unwrap().clone() });
                Ok(desk_core::exec::Done::new(desk_core::text::Text::same("turned")))
            })
        });
        done.unwrap();
        settled(&s);
    };
    // The app strikes out what it takes for a satellite, even where somebody had picked the signal before.
    turned(LinkStatus::Rejected);
    assert!(named(&s).is_none());
    turned(LinkStatus::Used);
    set_link(&s, &one, "rejected", None);
    set_link(&s, &other, "rejected", None);
    settled(&s);
    let said = named(&s).unwrap();
    assert_eq!(
        (refs(&said), said["weight"].as_str()),
        ([one.clone(), other.clone()].into(), Some("caution")),
        "{said}"
    );
    let args = json!({ "links": [one, other], "status": "rejected", "a": null, "b": null, "reach": null });
    ask(&s, "run", json!({ "command": { "cmd": "links.set", "args": args }, "why": "noise along a strong line" }));
    settled(&s);
    assert_eq!(named(&s).unwrap()["weight"], "note", "a reason was given for each");
    // Whoever reads a conclusion learns of them all the same.
    let draft = ask(&s, "conclusion.draft", json!({ "key": null }));
    let told: Vec<&Value> =
        draft["open"].as_array().unwrap().iter().filter(|o| en(o).contains("were rejected")).collect();
    assert!(told.len() == 1 && told[0]["needed"] == true, "{draft}");
}

/// Whoever goes on after a conclusion has to see that it is about other entries, also where nothing fits any more.
#[test]
fn a_conclusion_from_before_a_change_says_so() {
    let Some(s) = ready() else { return };
    recorded(&s);
    let first = candidates(&s)[0].key.clone();
    let changed = |s: &Session| ask(s, "conclusion.changed", json!(null));
    assert_eq!(changed(&s), Value::Null, "nothing is concluded");
    declared(&s, &first, None).unwrap();
    let step = s.app.with_desk(|d| Ok(d.journal().last_step())).unwrap();
    assert_eq!(changed(&s), Value::Null);
    let gone = |s: &Session| kind(&checks(s), "conclusion_gone").map(|c| (en(c).to_owned(), c["weight"].clone()));
    assert!(gone(&s).is_none());

    // Another list without it, and no list at all.
    let misleading = hmbc(&s, 107.20, 30.73);
    for (link, left) in [(misleading.clone(), 4), (hmbc(&s, 163.11, 17.83), 0)] {
        set_link(&s, &link, "used", None);
        settled(&s);
        assert_eq!(s.app.live.now().unwrap().1.candidates.len(), left);
        assert_eq!(changed(&s), json!(step), "{left}");
        let (words, weight) = gone(&s).unwrap_or_else(|| panic!("{left}: {:?}", checks(&s)));
        assert!(words.contains("The structure of the conclusion") && weight == "objection", "{words}");
        set_link(&s, &link, "held", None);
        settled(&s);
        assert_eq!(changed(&s), Value::Null, "held back as before, only by somebody else");
    }
    assert!(gone(&s).is_none(), "it is there again");
    // A note is no entry the structures follow from.
    run(&s, "notes.add", json!({ "about": null, "text": "Looks right." }));
    ask(&s, "run", json!({ "command": { "cmd": "conclusion.withdraw", "args": { "conclusion": standing(&s) } } }));
    assert_eq!(changed(&s), Value::Null);
}

fn standing(s: &Session) -> Id {
    let state = s.app.state().unwrap();
    state.all::<desk_core::model::Conclusion>().find(|c| !c.withdrawn).unwrap().id.clone()
}
