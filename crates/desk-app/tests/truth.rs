//! Reports of projects in which people, an AI and the app each decided something. `tools/verify/check_report.py` takes every
//! sentence of them apart and compares it with the project file, read by its own code. Here only what has to hold at once.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Session, keep, session};
use desk_app::conclude::{Draft, Offered};
use desk_app::output::html::{Paper, document};
use desk_app::output::journal::Style;
use desk_app::output::{Export, content};
use desk_app::rpc::{Reply, handle};
use desk_core::command::Command;
use desk_core::exec::Done;
use desk_core::model::{
    Actor, AiRole, AiRun, AiState, Atom, AtomSet, Conclusion, ConclusionKind, Count, EngineRun, Hybrid, Id, Kind, Link,
    LinkKind, LinkStatus, Peak, PeakRole, Ranking, ReviewVerdict, SpectrumKind, Statement, Usage,
};
use desk_core::text::{Language, Text};
use serde_json::json;

/// The example with everything the app proposes, before any search.
fn begun() -> Option<Session> {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry is missing");
        return None;
    }
    s.work_through();
    Some(s)
}

fn run(s: &Session, command: Command, why: &str) -> Vec<Id> {
    let why = (!why.is_empty()).then(|| why.to_owned());
    s.app.run(&Actor::Human, command, why).unwrap().created
}

fn hmbc(s: &Session, carbon: f64, proton: f64) -> Link {
    let (c, h) = (s.atom(carbon).id, s.atom(proton).id);
    let state = s.app.state().unwrap();
    state.all::<Link>().find(|l| l.kind == LinkKind::Hmbc && l.a.contains(&c) && l.b == [h.clone()]).unwrap().clone()
}

fn set(link: &Link, status: Option<LinkStatus>, reach: Option<[u8; 2]>) -> Command {
    Command::LinksSet { links: vec![link.id.clone()], status, a: None, b: None, reach }
}

fn atom_set(atom: Id, hydrogens: Option<Vec<u8>>, hybrid: Option<Vec<Hybrid>>) -> Command {
    Command::AtomsSet { atom, shift: None, hydrogens, hybrid, charge: None, valence: None, proton_shifts: None }
}

fn search(settings: serde_json::Value) -> Command {
    let mut all = json!({
        "engine": null, "time_limit_s": null, "max_solutions": null, "long_range": null, "forbidden_rings": null,
        "bredt": null, "max_combinations": null, "extra_lsd": null
    });
    all.as_object_mut().unwrap().extend(settings.as_object().unwrap().clone());
    serde_json::from_value(json!({ "cmd": "search.set", "args": all })).unwrap()
}

/// Concludes on the candidate at a place as the window does: with the sentences the app offers, in the language of the person.
fn conclude(s: &Session, place: usize, language: Language, own: &[&str]) {
    let state = s.app.state().unwrap();
    let ranking = state.all::<Ranking>().last().unwrap();
    let key = ranking.best[place - 1].key.clone();
    let Reply::Json(draft) = handle(&s.app, "conclusion.draft", json!({ "key": key })).unwrap() else { panic!() };
    let draft: Draft = serde_json::from_value(draft).unwrap();
    let take = |offers: Vec<Offered>| -> Vec<Statement> {
        let said = |o: Offered| json!({ "text": o.text.get(language), "refs": o.refs });
        offers.into_iter().map(|o| serde_json::from_value(said(o)).unwrap()).collect()
    };
    let mut support = take(draft.support);
    support.extend(own.iter().map(|t| serde_json::from_value(json!({ "text": t, "refs": [] })).unwrap()));
    let open = take(draft.open);
    run(s, Command::ConclusionDeclare { kind: ConclusionKind::Proposal, key: Some(key), support, open, run: None }, "");
}

/// An AI at work on the project.
fn helper(s: &Session) -> Actor {
    let recorded = s.app.change(|desk| {
        let told = desk.journal().last_step();
        let recorded = desk.record(&Actor::App, Command::AppRecord { what: "ai_run".into() }, None, |tx| {
            let id = tx.new_id(Kind::AiRun);
            tx.put(AiRun {
                id: id.clone(),
                role: AiRole::Solver,
                about: None,
                provider: "Test service".into(),
                service: "test".into(),
                recipient: "Somebody".into(),
                address: "localhost:11434".into(),
                model: "model-x".into(),
                effort: None,
                strategy: "1".into(),
                state: AiState::Running,
                usage: Usage::default(),
                limit_usd: None,
                limit_tokens: None,
                told,
            });
            Ok(Done::with(Text::new("AI started", "KI gestartet"), vec![id]))
        })?;
        desk.guard().saw(recorded.created[0].as_str(), told);
        Ok(recorded)
    });
    Actor::Ai { run: recorded.unwrap().created[0].to_string(), model: "model-x".into() }
}

/// What a second AI made of the conclusion.
fn reviewed(s: &Session, ai: &Actor, verdict: ReviewVerdict, findings: &[(&str, Vec<Id>)]) {
    let Actor::Ai { run, .. } = ai else { panic!() };
    s.app
        .with_desk(|desk| {
            let told = desk.journal().last_step();
            desk.guard().saw(run, told);
            Ok(())
        })
        .unwrap();
    let conclusion = s.app.state().unwrap().all::<Conclusion>().last().unwrap().id.clone();
    let findings = findings.iter().map(|(text, refs)| Statement { text: (*text).into(), refs: refs.clone() }).collect();
    let command = Command::ReviewRecord { conclusion, verdict, findings };
    s.app.run(ai, command, Some("Looked at everything.".into())).unwrap();
}

fn solved(s: &Session) {
    let done = s.solve();
    run(s, Command::CandidatesRank { run: done.id }, "");
}

/// Keeps the project, both reports and the exports for the script, and returns the English report.
fn write(s: &Session, name: &str) -> String {
    let file = s.folder.path().join(format!("{name}.ailsadesk"));
    s.app.save_as(&file).unwrap();
    s.app.write_through();
    keep(&format!("truth-{name}.ailsadesk"), &std::fs::read(&file).unwrap());
    let page = |language| document(&s.app, language, Paper::A4).unwrap();
    let (en, de) = (page(Language::En), page(Language::De));
    keep(&format!("truth-{name}-en.html"), en.as_bytes());
    keep(&format!("truth-{name}-de.html"), de.as_bytes());
    if let Ok(Reply::Json(list)) = handle(&s.app, "report", json!({})) {
        keep(&format!("truth-{name}.json"), list.to_string().as_bytes());
    }
    for (style, name_of) in [(Style::Acs, "acs"), (Style::JNatProd, "jnp")] {
        if let Ok(bytes) = content(&s.app, &Export::Journal { style, positions: true }, "txt") {
            keep(&format!("truth-{name}-{name_of}.txt"), &bytes);
        }
    }
    for (export, what) in [(Export::Structures { key: None }, "sdf"), (Export::Nmredata { key: None }, "nmredata.sdf")]
    {
        if let Ok(bytes) = content(&s.app, &export, "sdf") {
            keep(&format!("truth-{name}.{what}"), &bytes);
        }
    }
    en
}

/// The signals of the 1H spectrum were integrated by the app, in stretches that hold several of them, and none was analysed.
#[test]
fn integrated_by_the_app() {
    let Some(s) = begun() else { return };
    let proton = s.spectrum(SpectrumKind::Proton).id;
    run(&s, Command::RangesDetect { spectrum: proton, min_snr: 8.0 }, "");
    let done = s.search();
    run(&s, Command::CandidatesRank { run: done.id }, "");
    write(&s, "integrated");
    let text = content(&s.app, &Export::Journal { style: Style::Acs, positions: true }, "txt").unwrap();
    let text = String::from_utf8(text).unwrap();
    // The doublet of 18 Hz was integrated in two parts with its shift between them; a methyl singlet and a CH2 share a stretch.
    for part in ["2.85 (1H, H-10)", "1.28–1.06 (m, 4H, H-11, H-12)", "0.93 (3H, H-13)"] {
        assert!(text.contains(part), "{part} is missing in {text}");
    }
}

/// Nobody changed what the app proposed; the conclusion is English, one report German.
#[test]
fn proposed_by_the_app() {
    let Some(s) = begun() else { return };
    solved(&s);
    conclude(&s, 1, Language::En, &["The furan ring agrees with the coupling of 2 Hz."]);
    write(&s, "plain");
}

/// The step on which the example turns: the strong correlation over four bonds is used with a longer reach.
#[test]
fn one_correlation_reaches_further() {
    let Some(s) = begun() else { return };
    let far = hmbc(&s, 163.11, 17.83);
    run(&s, set(&far, Some(LinkStatus::Used), None), "");
    run(&s, set(&far, None, Some([2, 4])), "strong, but along a W-shaped chain");
    solved(&s);
    conclude(&s, 1, Language::En, &[]);
    write(&s, "reach");
}

/// What people can set beside the spectra: LSD lines, ring sizes, Bredt's rule.
#[test]
fn conditions_by_hand() {
    let Some(s) = begun() else { return };
    let condition = json!({ "forbidden_rings": [3, 4], "bredt": false, "extra_lsd": "BOND 2 16 ; by hand" });
    run(&s, search(condition), "no small rings: no signal of a cyclopropane");
    solved(&s);
    conclude(&s, 1, Language::De, &[]);
    write(&s, "lines");
}

/// A person and an AI each confirmed, changed and added something.
#[test]
fn decided_by_people_and_ai() {
    let Some(s) = begun() else { return };
    let atom = |shift: f64| s.atom(shift).id;
    // Confirmed: as proposed. Changed: held back, now used and the other way round.
    run(&s, set(&hmbc(&s, 57.93, 19.70), Some(LinkStatus::Used), None), "");
    run(&s, set(&hmbc(&s, 142.80, 107.20), Some(LinkStatus::Held), None), "");
    run(&s, atom_set(atom(38.13), Some(vec![1]), None), "DEPT-135");
    let by_hand = Command::LinksAdd {
        kind: LinkKind::Hmbc,
        a: vec![atom(28.54)],
        b: vec![atom(30.73)],
        status: LinkStatus::Used,
        reach: None,
    };
    run(&s, by_hand, "seen in a second spectrum");
    let rule = Command::RulesAdd {
        atoms: vec![atom(142.80)],
        count: Count::Exactly,
        n: 1,
        of: AtomSet::Element { symbol: "O".into() },
    };
    run(&s, rule, "shift of an oxygen-bound sp2 CH");
    // A shift somebody corrected, and an atom that carries a charge only on paper.
    let shift = |atom, shift, proton_shifts| Command::AtomsSet {
        atom,
        shift,
        hydrogens: None,
        hybrid: None,
        charge: None,
        valence: None,
        proton_shifts,
    };
    run(&s, shift(atom(14.57), Some(14.61), None), "read from the DEPT");
    run(&s, shift(atom(17.83), None, Some(vec![0.94])), "");
    // The AI comes last: it may not act on a project that changed since it looked.
    let ai = helper(&s);
    let by_ai = |command: Command, why: &str| s.app.run(&ai, command, Some(why.into())).unwrap();
    let foreign = s.app.state().unwrap().all::<Peak>().find(|p| (p.at[0] - 29.71).abs() < 0.05).unwrap().id.clone();
    by_ai(Command::PeaksSetRole { peaks: vec![foreign], role: PeakRole::Impurity }, "weakest line, without a partner");
    by_ai(set(&hmbc(&s, 199.95, 29.43), Some(LinkStatus::Used), None), "three bonds from the ketone");
    by_ai(atom_set(atom(107.20), None, Some(vec![Hybrid::Sp2])), "the proton at 6.64 ppm sits at a double bond");
    solved(&s);
    conclude(&s, 1, Language::En, &[]);
    reviewed(&s, &ai, ReviewVerdict::Objections, &[("The peak at 29.71 ppm is not explained.", vec![])]);
    write(&s, "decided");
}

/// Two correlations may reach further, and the conclusion names the second candidate.
#[test]
fn another_candidate_than_the_first() {
    let Some(s) = begun() else { return };
    run(&s, search(json!({ "long_range": 1 })), "");
    solved(&s);
    conclude(&s, 2, Language::En, &[]);
    // Two looked at it. The graver verdict counts, whichever came last.
    let peak = hmbc(&s, 57.93, 19.70).id;
    let ai = helper(&s);
    reviewed(&s, &ai, ReviewVerdict::Refuted, &[("The first candidate explains the shifts far better.", vec![peak])]);
    reviewed(&s, &ai, ReviewVerdict::Holds, &[]);
    let page = write(&s, "second");
    assert!(page.contains("<h1>Refuted: Proposed structure</h1>"), "a refuted conclusion looks like one that holds");
}

/// Slips and liberties: a shift typed wrongly, one taken away, a correlation held to two bonds, one allowed to be long by the settings,
/// tries that were taken back, and a second candidate concluded on.
#[test]
fn everything_that_makes_a_result_doubtful() {
    let Some(s) = begun() else { return };
    let (narrow, far) = (hmbc(&s, 57.93, 19.70), hmbc(&s, 163.11, 17.83));
    let (typed, bare) = (s.atom(117.32).id, s.atom(47.54).id);
    let shift = |atom, shift| Command::AtomsSet {
        atom,
        shift: Some(shift),
        hydrogens: None,
        hybrid: None,
        charge: None,
        valence: None,
        proton_shifts: None,
    };
    run(&s, shift(typed, 139.0), "");
    run(&s, Command::AtomsClearShift { atoms: vec![bare] }, "");
    run(&s, set(&narrow, Some(LinkStatus::Used), Some([2, 2])), "");
    run(&s, set(&far, Some(LinkStatus::Used), None), "");
    run(&s, search(json!({ "long_range": 1 })), "");
    run(&s, set(&far, Some(LinkStatus::Rejected), None), "");
    s.app.change(|desk| desk.undo(&Actor::Human)).unwrap();
    run(&s, set(&hmbc(&s, 142.80, 107.20), Some(LinkStatus::Rejected), None), "");
    solved(&s);
    conclude(&s, 2, Language::De, &[]);
    let said = write(&s, "doubtful");
    for part in [
        "C4 139.00 (signal 117.3",
        "1 of 14 carbons has no shift",
        "held to fewer bonds",
        "The settings let",
        "taken back",
        "with a strong cross-peak was rejected",
    ] {
        assert!(said.contains(part), "{part}");
    }
}

/// The result was tested with long-range couplings before the conclusion: it still rests on the search without them.
#[test]
fn tested_with_long_range_couplings() {
    let Some(s) = begun() else { return };
    solved(&s);
    let run = s.run(Command::SearchStart { long_range: Some(1) }).unwrap().remove(0);
    while s.app.is_busy_with(&run) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    conclude(&s, 1, Language::En, &[]);
    let said = write(&s, "tested");
    let own = s.app.state().unwrap().all::<EngineRun>().next().unwrap().structures;
    assert!(!said.contains("Entries were changed"));
    assert!(said.contains(&format!("no. 1 of {own}<")), "{own}");
}

/// The three kinds of conclusion that name no candidate, after searches with other entries: with a search of these entries, with one
/// that found nothing, and without any.
#[test]
fn concluded_on_no_candidate() {
    let Some(s) = begun() else { return };
    solved(&s);
    let again = || {
        let run = s.run(Command::SearchStart { long_range: None }).unwrap().remove(0);
        while s.app.is_busy_with(&run) {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    let without = |kind, name: &str| {
        let refs = [s.atom(199.95).id];
        let open = vec![serde_json::from_value(json!({ "text": "An NOE would tell.", "refs": refs })).unwrap()];
        run(&s, Command::ConclusionDeclare { kind, key: None, support: vec![], open, run: None }, "");
        write(&s, name)
    };
    run(&s, set(&hmbc(&s, 142.80, 107.20), Some(LinkStatus::Held), None), "");
    let said = without(ConclusionKind::NotEnoughData, "no-search");
    assert!(said.contains("There is no search with these entries"));
    again();
    let said = without(ConclusionKind::Undecided, "undecided");
    assert!(said.contains("no. 1 of ") && !said.contains("There is no search"));
    run(&s, search(json!({ "forbidden_rings": [3, 4, 5, 6] })), "");
    again();
    let said = without(ConclusionKind::NothingFits, "nothing");
    assert!(said.contains("was complete and found no structure"));
}

/// A quaternary carbon was taken for an impurity: only its cross-peaks still tell of it.
#[test]
fn a_carbon_was_overlooked() {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry is missing");
        return;
    }
    s.work_through_without(&[117.32]);
    solved(&s);
    conclude(&s, 1, Language::En, &[]);
    let said = write(&s, "overlooked");
    assert!(said.contains("Strong cross-peaks belong to no atom of the list: 4 at 117."));
}

/// After a search all atoms were taken back: there is nothing left that a report could show.
#[test]
fn nothing_is_left() {
    let Some(s) = begun() else { return };
    solved(&s);
    let atoms = s.app.state().unwrap().all::<Atom>().map(|a| a.id.clone()).collect();
    run(&s, Command::AtomsRemove { atoms }, "");
    write(&s, "taken-back");
}

/// A conclusion was drawn, then all atoms were taken back: it stands, but nothing may be said about atoms that are gone.
#[test]
fn only_the_conclusion_is_left() {
    let Some(s) = begun() else { return };
    solved(&s);
    conclude(&s, 1, Language::En, &[]);
    let structures = || content(&s.app, &Export::Structures { key: None }, "sdf").unwrap();
    let before = structures();
    let atoms = s.app.state().unwrap().all::<Atom>().map(|a| a.id.clone()).collect();
    run(&s, Command::AtomsRemove { atoms }, "");
    write(&s, "gone");
    assert!(structures() == before, "the file has to say as before which atom is which");
}

/// After the conclusion somebody goes on working: the report still shows what the conclusion was drawn from.
#[test]
fn changed_after_the_conclusion() {
    let Some(s) = begun() else { return };
    solved(&s);
    conclude(&s, 1, Language::De, &[]);
    run(&s, set(&hmbc(&s, 142.80, 107.20), Some(LinkStatus::Held), None), "is that one real?");
    run(&s, search(json!({ "forbidden_rings": [3] })), "");
    write(&s, "changed");
}

/// After the conclusion the 1H spectrum is integrated and atoms get the names of the literature, as a text for journals needs it.
#[test]
fn integrated_and_named_after_the_conclusion() {
    let Some(s) = begun() else { return };
    let done = s.search();
    run(&s, Command::CandidatesRank { run: done.id }, "");
    conclude(&s, 1, Language::En, &["C4 is the only carbon left for this place."]);
    let proton = s.spectrum(SpectrumKind::Proton).id;
    for range in run(&s, Command::RangesDetect { spectrum: proton.clone(), min_snr: 8.0 }, "") {
        let _ = s.app.run(&Actor::Human, Command::RangesAnalyse { range }, None);
    }
    for (shift, label) in [(117.32, "C-3a"), (163.11, "C-7a"), (17.83, "C-13"), (28.54, "C-8a")] {
        run(&s, Command::AtomsName { atom: s.atom(shift).id, label: label.into() }, "");
    }
    run(&s, Command::SpectrumReference { spectrum: proton, dimension: 0, from: 7.26, to: 7.27, linked: true }, "");
    let page = write(&s, "named");
    assert!(page.contains("C4 is the only carbon left for this place. (Renamed since: C4 is now C-3a.)"), "{page}");
    // The same with an entry that counts.
    run(&s, set(&hmbc(&s, 142.80, 107.20), Some(LinkStatus::Held), None), "is that one real?");
    let page = write(&s, "named-changed");
    assert!(page.contains("(Renamed since: C4 is now C-3a.)"), "{page}");
}

/// A project that began with a record, before anybody has concluded anything: the structure is that of the file.
#[test]
fn began_with_a_record() {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry is missing");
        return;
    }
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../spectro-io/tests/data/nmredata/eugenol");
    run(&s, Command::DataImport { paths: vec![folder.into()] }, "");
    let done = s.search();
    run(&s, Command::CandidatesRank { run: done.id }, "");
    let report = write(&s, "record");
    assert!(report.contains("Shown is the structure the opened file came with."));
}

/// Before any search.
#[test]
fn nothing_was_searched() {
    let Some(s) = begun() else { return };
    let _ = s.spectrum(SpectrumKind::Cosy);
    write(&s, "begun");
}

/// Entered by hand, without a spectrum: the methyl carbons with their shifts and the other atoms, nothing said about bonds.
fn by_hand(formula: &str, carbons: &[(f64, u8)], others: &[&str]) -> Option<(Session, Vec<Id>)> {
    let s = session();
    if !s.can_solve() {
        eprintln!("skipped: LSD or the chemistry is missing");
        return None;
    }
    run(&s, serde_json::from_value(json!({ "cmd": "sample.set", "args": { "formula": formula } })).unwrap(), "");
    let add = |element: &str, shift: Option<f64>, hydrogens: Vec<u8>, hybrid: Vec<Hybrid>| {
        let element = element.to_owned();
        let atom = Command::AtomsAdd { element, shift, hydrogens, hybrid, peak: None, proton_shifts: vec![] };
        run(&s, atom, "").remove(0)
    };
    let mut ids: Vec<Id> = carbons.iter().map(|(ppm, h)| add("C", Some(*ppm), vec![*h], vec![Hybrid::Sp3])).collect();
    ids.extend(others.iter().map(|e| match *e {
        "N" => add("N", None, vec![0, 1, 2], vec![Hybrid::Sp2, Hybrid::Sp3]),
        e => add(e, None, vec![0, 1], vec![Hybrid::Sp2, Hybrid::Sp3]),
    }));
    Some((s, ids))
}

fn also(atom: &Id, args: serde_json::Value) -> Command {
    let mut all = json!({ "atom": atom });
    all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
    serde_json::from_value(json!({ "cmd": "atoms.set", "args": all })).unwrap()
}

/// N,N-dimethylmethanesulfonamide: the bonds of sulfur are stated, those of nitrogen assumed, and the report tells one from the
/// other.
#[test]
fn bonds_stated_and_bonds_assumed() {
    let Some((s, ids)) = by_hand("C3H9NO2S", &[(37.8, 3), (37.9, 3), (34.3, 3)], &["S", "N", "O", "O"]) else { return };
    run(&s, also(&ids[3], json!({ "valence": [6] })), "strong bands at 1320 and 1150 in the infrared");
    run(&s, Command::CandidatesRank { run: s.search().id }, "");
    conclude(&s, 1, Language::De, &[]);
    let page = write(&s, "sulfonamide");
    assert!(page.contains("S1 has 6 bonds") && page.contains("N1 was taken with 3 bonds"), "{page}");
}

/// The cation of choline chloride.
#[test]
fn a_cation() {
    let carbons = [(54.1, 3), (54.2, 3), (54.3, 3), (55.8, 2), (67.6, 2)];
    let Some((s, ids)) = by_hand("C5H14NO+", &carbons, &["N", "O"]) else { return };
    run(&s, also(&ids[5], json!({ "charge": 1, "hydrogens": [0], "hybrid": ["sp3"] })), "sharp lines, no exchange");
    run(&s, Command::CandidatesRank { run: s.search().id }, "");
    conclude(&s, 1, Language::En, &[]);
    assert!(write(&s, "cation").contains("N1 carries the charge +1"));
}
