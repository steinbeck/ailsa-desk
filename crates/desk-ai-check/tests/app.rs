//! AI runs through the whole app: settings, consent, project, record, against stand-ins for the services.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_ai::RunEvent;
use desk_ai::secret::MemoryKeys;
use desk_ai_check::client::Client;
use desk_ai_check::service::{Options, Reply, Service};
use desk_ai_check::stage::MARKER;
use desk_app::ai::Equipment;
use desk_app::app::{App, Event, Places};
use desk_app::rpc::{Reply as Answer, handle};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, AiRole, AiRun, AiState, Atom, Conclusion, CostBasis, Hybrid, Id, Lookup, Note, Review};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LONG: Duration = Duration::from_secs(60);

struct Desk {
    app: Arc<App>,
    events: Arc<Mutex<Vec<Event>>>,
    folder: tempfile::TempDir,
}

fn app_in(folder: &Path) -> (Arc<App>, Arc<Mutex<Vec<Event>>>) {
    let places = Places {
        data: folder.join("data"),
        scratch: folder.join("scratch"),
        lsd: None,
        surge: None,
        chem: None,
        example: None,
    };
    let equipment = Equipment {
        keys: Box::new(MemoryKeys::default()),
        bridge: (PathBuf::from(env!("CARGO_BIN_EXE_sample-bridge")), vec![places.data.to_string_lossy().into_owned()]),
        extra: vec![
            ("FAKE_CLAUDE".into(), folder.join("script.json").into()),
            ("FAKE_CLAUDE_LOG".into(), folder.join("log.jsonl").into()),
        ],
    };
    let (tell, heard) = channel();
    let app = App::with(places, tell, equipment);
    let events: Arc<Mutex<Vec<Event>>> = Arc::default();
    let kept = Arc::clone(&events);
    std::thread::spawn(move || heard.into_iter().for_each(|e| kept.lock().unwrap().push(e)));
    app.live.switch(&app, false);
    (app, events)
}

/// An app with an empty project whose service `claude_api` is the stand-in.
fn desk(service: Option<&Service>) -> Desk {
    let folder = tempfile::tempdir().unwrap();
    let (app, events) = app_in(folder.path());
    app.new_project().unwrap();
    let desk = Desk { app, events, folder };
    if let Some(service) = service {
        desk.connect(service);
    }
    desk
}

impl Desk {
    fn ask(&self, method: &str, params: Value) -> Result<Value, Refusal> {
        ask(&self.app, method, params)
    }
    fn connect(&self, service: &Service) {
        connect(&self.app, service);
    }
    fn agree(&self, service: &str) {
        agree(&self.app, service);
    }
    fn start(&self) -> Id {
        start(&self.app)
    }
    fn run(&self, id: &Id) -> AiRun {
        self.app.state().unwrap().get::<AiRun>(id).cloned().unwrap()
    }
    fn wait(&self, id: &Id, what: &str, until: impl Fn(&AiState) -> bool) -> AiRun {
        wait(&self.app, id, what, until)
    }
    fn end(&self, id: &Id) -> AiRun {
        self.wait(id, "the end", |s| !s.is_live())
    }
    fn human(&self, command: Command) -> Vec<Id> {
        self.app.run(&Actor::Human, command, None).unwrap().created
    }
    fn atoms(&self) -> Vec<Atom> {
        self.app.state().unwrap().all::<Atom>().cloned().collect()
    }
    fn journal(&self) -> String {
        let steps = ask(&self.app, "journal", json!({})).unwrap();
        let texts = steps.as_array().unwrap().iter().map(|s| s["text"]["en"].as_str().unwrap().to_owned());
        texts.collect::<Vec<_>>().join("|")
    }
}

fn ask(app: &Arc<App>, method: &str, params: Value) -> Result<Value, Refusal> {
    match handle(app, method, params)? {
        Answer::Json(value) => Ok(value),
        Answer::Data(..) => panic!("{method}"),
    }
}

fn connect(app: &Arc<App>, service: &Service) {
    let way = json!({ "by": "claude_api", "address": service.address });
    ask(app, "settings.set", json!({ "ai": { "services": { "claude_api": { "way": way } } } })).unwrap();
    ask(app, "ai.key.set", json!({ "service": "claude_api", "key": MARKER })).unwrap();
}

/// What the interface does when the person presses “Agree”.
fn agree(app: &Arc<App>, service: &str) {
    let needs = ask(app, "ai.needs", json!({ "service": service })).unwrap();
    let args = json!({ "recipient": needs["recipient"], "address": needs["address"], "kinds": needs["kinds"] });
    ask(app, "run", json!({ "command": { "cmd": "consent.give", "args": args } })).unwrap();
}

fn start(app: &Arc<App>) -> Id {
    let run = ask(app, "ai.start", json!({ "service": "claude_api", "message": "Solve this." })).unwrap();
    serde_json::from_value(run["run"].clone()).unwrap()
}

fn wait(app: &Arc<App>, id: &Id, what: &str, until: impl Fn(&AiState) -> bool) -> AiRun {
    let begun = Instant::now();
    loop {
        let run = app.state().unwrap().get::<AiRun>(id).cloned().unwrap();
        if until(&run.state) {
            return run;
        }
        assert!(begun.elapsed() < LONG, "waited in vain for {what}: {run:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wait_until(what: &str, until: impl Fn() -> bool) {
    let begun = Instant::now();
    while !until() {
        assert!(begun.elapsed() < LONG, "waited in vain for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn carbon(shift: f64) -> Command {
    Command::AtomsAdd {
        element: "C".into(),
        shift: Some(shift),
        hydrogens: vec![2],
        hybrid: vec![Hybrid::Sp3],
        proton_shifts: vec![],
        peak: None,
    }
}

fn call(name: &'static str, input: &Value) -> (&'static str, String) {
    (name, input.to_string())
}

fn note(text: &str) -> (&'static str, String) {
    call("notes_add", &json!({ "text": text }))
}

/// The results of the last request, as text.
fn results(service: &Service, request: usize) -> Vec<String> {
    let body = &service.asked()[request].body;
    let last = body["messages"].as_array().unwrap().last().unwrap();
    let blocks = last["content"].as_array().unwrap().iter().filter(|b| b["type"] == "tool_result");
    blocks.map(|b| b["content"][0]["text"].as_str().unwrap().to_owned()).collect()
}

/// A question in words is answered by doing the thing in the app. Found on Linux: the AI asked for the molecular formula and
/// pointed at the offer below the field, the person took it there, and the run stood still with the question still open.
#[test]
fn doing_it_in_the_app_answers_a_question_in_words() {
    let ask =
        call("ask_user", &json!({ "question": "What is the molecular formula? Enter it above, or tell me here." }));
    let service =
        Service::start(Options::default(), [Reply::Calls(vec![ask]), Reply::Calls(vec![note("C9H10O2 it is.")])]);
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let id = desk.start();
    desk.wait(&id, "the question", |s| matches!(s, AiState::Asking { wants: None, .. }));

    // Instead of typing an answer, the person does what was asked for.
    desk.human(Command::SampleSet { formula: Some("C9H10O2".into()), charge: None, solvent: None, exact_mass: None });

    let run = desk.end(&id);
    assert_eq!(run.state, AiState::Finished);
    let told = results(&service, 1);
    assert!(told[0].contains("did this in the app"), "{}", told[0]);
    assert!(told[0].contains("C9H10O2"), "{}", told[0]);
    let notes: Vec<String> = desk.app.state().unwrap().all::<Note>().map(|n| n.text.clone()).collect();
    assert_eq!(notes, ["C9H10O2 it is."]);
}

/// One measurement and beside it files that disagree about the formula.
fn in_dispute(desk: &Desk) -> Command {
    let samples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spectro-io/tests/data/bruker/xwinnmr-fid/1");
    let folder = desk.folder.path().join("sample-7");
    std::fs::create_dir_all(folder.join("1")).unwrap();
    for name in ["acqus", "fid"] {
        std::fs::copy(samples.join(name), folder.join("1").join(name)).unwrap();
    }
    std::fs::write(folder.join("formula.txt"), "C10H14O2").unwrap();
    std::fs::write(folder.join("formula-old.txt"), "C10H16O2").unwrap();
    Command::DataImport { paths: vec![folder.to_string_lossy().into_owned()] }
}

fn take_first(desk: &Desk) {
    let offer = desk.ask("formula.offers", json!(null)).unwrap()[0].clone();
    let args = json!({ "source": offer["source"], "offer": offer["offer"] });
    desk.ask("run", json!({ "command": { "cmd": "sample.formula_from_file", "args": args } })).unwrap();
}

/// What the app asks itself is answered before an AI begins, so that the two never ask at once.
#[test]
fn no_ai_begins_while_the_app_asks_for_the_formula() {
    let service = Service::start(Options::default(), []);
    let desk = desk(Some(&service));
    desk.human(in_dispute(&desk));
    desk.agree("claude_api");
    let refused = desk.ask("ai.start", json!({ "service": "claude_api" })).unwrap_err();
    assert_eq!(refused.code, "formula_open");
    assert!(service.seen().is_empty());
    take_first(&desk);
    let id = desk.start();
    assert_eq!(desk.end(&id).state, AiState::Finished);
}

/// The dispute arises while the AI is at work, and it asks at that moment: its question waits, and is not put at all once the
/// person has answered the app.
#[test]
fn two_questions_are_never_open_at_once() {
    let plant = call("ask_user", &json!({ "question": "Is it from a plant?" }));
    let formula = call("ask_user", &json!({ "question": "What is the molecular formula?" }));
    let replies = [Reply::Calls(vec![plant]), Reply::Calls(vec![formula]), Reply::Calls(vec![note("I have it.")])];
    let service = Service::start(Options::default(), replies);
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let id = desk.start();
    desk.wait(&id, "the question", asks);
    // Opening data answers it, and now the app has something to ask.
    desk.human(in_dispute(&desk));
    wait_until("the second request", || service.asked().len() == 2);
    let end = Instant::now() + Duration::from_millis(600);
    while Instant::now() < end {
        let state = desk.run(&id).state;
        assert!(service.asked().len() == 2 && state.is_live(), "{state:?}");
        assert!(!matches!(&state, AiState::Asking { question, .. } if question.contains("formula")), "{state:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
    take_first(&desk);
    assert_eq!(desk.end(&id).state, AiState::Finished);
    let told = results(&service, 2);
    assert!(told[0].starts_with("Your question was not put"), "{}", told[0]);
    assert!(told[0].contains("took the molecular formula from a file"), "{}", told[0]);
    assert!(!desk.journal().contains("What is the molecular formula?"), "{}", desk.journal());
}

/// Stopped while its question was held back: the record does not claim it was asked.
#[test]
fn a_question_that_was_held_back_is_not_in_the_record() {
    let plant = call("ask_user", &json!({ "question": "Is it from a plant?" }));
    let formula = call("ask_user", &json!({ "question": "What is the molecular formula?" }));
    let service = Service::start(Options::default(), [Reply::Calls(vec![plant]), Reply::Calls(vec![formula])]);
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let id = desk.start();
    desk.wait(&id, "the question", asks);
    desk.human(in_dispute(&desk));
    wait_until("the second request", || service.asked().len() == 2);
    std::thread::sleep(Duration::from_millis(300));
    desk.ask("ai.stop", json!({})).unwrap();
    assert_eq!(desk.end(&id).state, AiState::Stopped);
    assert!(!desk.journal().contains("What is the molecular formula?"), "{}", desk.journal());
    let refused = desk.ask("ai.review", json!({ "service": "claude_api" })).unwrap_err();
    assert_eq!(refused.code, "formula_open", "no run of any kind");
}

/// The formula of a file is a step of the app, and an AI at work hears of it all the same.
#[test]
fn an_ai_at_work_hears_of_a_formula_the_app_took() {
    let plant = call("ask_user", &json!({ "question": "Is it from a plant?" }));
    let look = call("case_look", &json!({}));
    let service = Service::start(Options::default(), [Reply::Calls(vec![plant]), Reply::Calls(vec![look])]);
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let id = desk.start();
    desk.wait(&id, "the question", asks);
    let command = in_dispute(&desk);
    std::fs::write(desk.folder.path().join("sample-7/formula-old.txt"), "C10H14O2").unwrap();
    desk.human(command);
    assert_eq!(desk.end(&id).state, AiState::Finished);
    let told = (1..service.asked().len()).flat_map(|n| results(&service, n)).collect::<Vec<_>>().join("\n");
    assert!(told.contains("app: took the molecular formula from a file beside the measured data"), "{told}");
    assert!(told.contains("Formula C10H14O2 (from a file beside the measured data)"), "{told}");
}

/// An agreement is not given by working on: only a clear yes or no answers it.
#[test]
fn working_on_is_no_agreement() {
    let set = json!({ "atom": "a1", "hydrogens": [1], "why": "DEPT" });
    let service = Service::start(
        Options::default(),
        [Reply::Calls(vec![call("atoms_set", &set)]), Reply::Calls(vec![note("Understood.")])],
    );
    let desk = desk(Some(&service));
    desk.human(carbon(30.0));
    desk.agree("claude_api");
    let id = desk.start();
    desk.wait(&id, "the question", |s| matches!(s, AiState::Asking { wants: Some(_), .. }));
    desk.human(carbon(77.0));
    std::thread::sleep(Duration::from_millis(300));
    let run = desk.app.state().unwrap().get::<AiRun>(&id).cloned().unwrap();
    assert!(matches!(run.state, AiState::Asking { wants: Some(_), .. }), "{:?}", run.state);
    desk.ask("ai.decide", json!({ "agree": false, "remark": "DEPT says CH2." })).unwrap();
    assert_eq!(desk.end(&id).state, AiState::Finished);
}

#[test]
fn nothing_is_sent_before_a_person_has_agreed() {
    let service = Service::start(Options::default(), []);
    let desk = desk(Some(&service));
    let refused = desk.ask("ai.start", json!({ "service": "claude_api" })).unwrap_err();
    assert_eq!(refused.code, "consent");
    let port = service.address.rsplit(':').next().unwrap();
    assert!(
        refused.text.en.contains(port) && refused.text.en.contains("pictures of the spectra"),
        "{}",
        refused.text.en
    );
    assert!(refused.text.de.contains("Nicht gesendet werden Titel, Dateinamen"), "{}", refused.text.de);
    assert!(desk.app.state().unwrap().all::<AiRun>().next().is_none() && service.seen().is_empty());

    // For one address and less than what would be sent: still no.
    let needs = desk.ask("ai.needs", json!({ "service": "claude_api" })).unwrap();
    assert_eq!((&needs["agreed"], &needs["here"]), (&json!(false), &json!(false)), "it may pass the data on");
    let args = json!({ "recipient": needs["recipient"], "address": needs["address"], "kinds": ["peaks"] });
    desk.ask("run", json!({ "command": { "cmd": "consent.give", "args": args } })).unwrap();
    assert_eq!(desk.ask("ai.start", json!({ "service": "claude_api" })).unwrap_err().code, "consent");

    desk.agree("claude_api");
    let id = desk.start();
    assert_eq!(desk.end(&id).state, AiState::Finished);
    assert_eq!(service.asked().len(), 1);

    // Another address is another recipient.
    let other = Service::start(Options::default(), []);
    desk.connect(&other);
    assert_eq!(desk.ask("ai.start", json!({ "service": "claude_api" })).unwrap_err().code, "consent");
    assert_eq!(desk.ask("ai.resume", json!({ "run": id })).unwrap_err().code, "consent");
    // And another project knows nothing of all this.
    desk.connect(&service);
    desk.app.new_project().unwrap();
    assert_eq!(desk.ask("ai.start", json!({ "service": "claude_api" })).unwrap_err().code, "consent");
    assert!(other.seen().is_empty() && service.asked().len() == 1);
}

#[test]
fn a_run_works_on_the_project_and_is_recorded() {
    let add = json!({ "element": "C", "shift": 55.1, "hydrogens": [3], "hybrid": ["sp3"], "proton_shifts": [], "why": "Tall line." });
    let service = Service::start(
        Options::default(),
        [Reply::Calls(vec![call("case_look", &json!({})), call("atoms_add", &add)]), Reply::Text("One methyl group.")],
    );
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let id = desk.start();
    let run = desk.end(&id);
    service.audit().unwrap();
    assert_eq!(run.state, AiState::Finished);
    assert_eq!((run.model.as_str(), run.provider.as_str()), ("claude-opus-5-6", "Claude API"));
    assert_eq!((run.usage.requests, run.usage.basis, run.limit_usd), (2, CostBasis::Billed, Some(5.0)));
    assert!(run.usage.cost_usd.unwrap() > 0.0 && run.strategy.len() == 12);
    let atom = desk.atoms().remove(0);
    let who =
        desk.app.with_desk(|d| Ok(d.journal().entries().iter().rev().find(|e| e.why.is_some()).cloned())).unwrap();
    assert_eq!(who.unwrap().actor, Actor::Ai { run: id.to_string(), model: "claude-opus-5-6".into() });
    assert!(results(&service, 1)[1].contains(atom.id.as_str()));
    assert!(service.asked()[0].raw.contains("You determine the constitution of an organic compound"));
    assert_eq!(service.asked()[0].body["output_config"]["effort"], "high");
    let journal = desk.journal();
    assert!(journal.contains("AI started: claude-opus-5-6 through Claude API") && journal.ends_with("AI has finished"));

    // The interface hears of it live, and can read it later.
    wait_until("the last event", || {
        let events = desk.events.lock().unwrap();
        events.iter().any(|e| matches!(e, Event::Ai { news: RunEvent::State { state: AiState::Finished }, .. }))
    });
    let said = desk.ask("ai.transcript", json!({ "run": id })).unwrap();
    let kinds: Vec<&str> = said.as_array().unwrap().iter().map(|l| l["line"].as_str().unwrap()).collect();
    assert!(kinds.contains(&"call") && kinds.contains(&"text") && !kinds.contains(&"message"), "{kinds:?}");
    // Words and steps can be put into one order: the model spoke after the atom was added.
    let added = desk.app.with_desk(|d| Ok(d.journal().entries().iter().find(|e| e.why.is_some()).map(|e| e.step)));
    let added = added.unwrap().unwrap();
    let after = |line: &str| {
        let all = said.as_array().unwrap().iter().filter(|l| l["line"] == line);
        all.map(|l| l["after_step"].as_u64().unwrap()).collect::<Vec<_>>()
    };
    assert_eq!((after("text"), after("call")), (vec![added], vec![added - 1, added - 1]));
    let last = said.as_array().unwrap().last().unwrap()["n"].as_u64().unwrap();
    assert_eq!(desk.ask("ai.transcript", json!({ "run": id, "after": last })).unwrap(), json!([]));

    // The key is nowhere: not in the project, not in the settings, not in the list of problems.
    let file = desk.folder.path().join("a.ailsadesk");
    desk.app.save_as(&file).unwrap();
    let mut open = vec![desk.folder.path().to_owned()];
    let mut looked = 0;
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            if entry.path().is_dir() {
                open.push(entry.path());
            } else if let Ok(bytes) = std::fs::read(entry.path()) {
                looked += 1;
                let found = bytes.windows(MARKER.len()).any(|w| w == MARKER.as_bytes());
                assert!(!found, "{}", entry.path().display());
            }
        }
    }
    assert!(looked >= 3, "{looked}");
}

#[test]
fn what_changed_while_nobody_was_at_work_is_told_first() {
    let service = Service::start(
        Options::default(),
        [
            Reply::Text("Nothing to do yet."),
            Reply::Calls(vec![call("case_look", &json!({})), note("It knew.")]),
            Reply::Calls(vec![note("After the news.")]),
        ],
    );
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    // The first answer ends the turn; a message begins the next one after the change.
    let id = desk.start();
    desk.end(&id);
    desk.human(carbon(30.0));
    desk.ask("ai.resume", json!({ "run": id, "message": "Go on." })).unwrap();
    let run = desk.end(&id);
    assert_eq!(run.state, AiState::Finished);
    service.audit().unwrap();
    let asked = service.asked();
    let body = &asked[1].body["messages"];
    let opening = body.as_array().unwrap().last().unwrap()["content"][0]["text"].as_str().unwrap().to_owned();
    assert!(
        opening.starts_with("Go on.") && opening.contains("[Changed by the user since your last call]"),
        "{opening}"
    );
    let notes: Vec<String> = desk.app.state().unwrap().all::<Note>().map(|n| n.text.clone()).collect();
    assert_eq!(notes, ["It knew.", "After the news."]);

    // Told once is told.
    desk.ask("ai.resume", json!({ "run": id, "message": "Once more." })).unwrap();
    desk.end(&id);
    let asked = service.asked();
    let last = asked.last().unwrap().body["messages"].as_array().unwrap().last().unwrap()["content"][0]["text"].clone();
    assert_eq!(last, "Once more.");
}

#[test]
fn a_second_call_of_the_same_answer_does_not_act_on_an_outdated_picture() {
    // The wish to change a decision holds the first call open for as long as the test needs.
    let set = json!({ "atom": "a1", "hydrogens": [3], "why": "It is a methyl." });
    let service = Service::start(
        Options::default(),
        [Reply::Calls(vec![call("atoms_set", &set), note("Too early.")]), Reply::Calls(vec![note("In time.")])],
    );
    let desk = desk(Some(&service));
    let atom = desk.human(carbon(30.0)).remove(0);
    assert_eq!(atom.as_str(), "a1");
    desk.agree("claude_api");
    let id = desk.start();
    let run = desk.wait(&id, "the question", |s| matches!(s, AiState::Asking { .. }));
    let AiState::Asking { wants: Some(wish), .. } = run.state else { panic!("{:?}", run.state) };
    assert!(matches!(&wish.command, Command::AtomsSet { atom: a, .. } if *a == atom), "{wish:?}");
    assert!(wish.text.de.contains("ein Mensch entschieden"), "{}", wish.text.de);
    desk.human(carbon(77.0));
    desk.ask("ai.decide", json!({ "agree": false, "remark": "DEPT says CH2." })).unwrap();
    let run = desk.end(&id);
    assert_eq!(run.state, AiState::Finished);
    service.audit().unwrap();
    let told = results(&service, 1);
    assert!(told[0].contains("does not want this changed. They said: DEPT says CH2."), "{}", told[0]);
    assert!(told[0].contains("[Changed by the user since your last call]"), "{}", told[0]);
    // The news were handed out with the first result, but the model has not read them yet.
    assert!(told[1].starts_with("Not done (outdated)"), "{}", told[1]);
    let notes: Vec<String> = desk.app.state().unwrap().all::<Note>().map(|n| n.text.clone()).collect();
    assert_eq!(notes, ["In time."]);
    assert_eq!(desk.atoms()[0].hydrogens.allowed, [2]);
}

#[test]
fn what_a_person_decided_changes_when_they_agree_and_only_that() {
    let set = json!({ "atom": "a1", "hydrogens": [3], "why": "It is a methyl." });
    let again = json!({ "atom": "a2", "hydrogens": [3], "why": "This one as well." });
    let service = Service::start(
        Options::default(),
        [Reply::Calls(vec![call("atoms_set", &set)]), Reply::Calls(vec![call("atoms_set", &again)])],
    );
    let desk = desk(Some(&service));
    desk.human(carbon(30.0));
    desk.human(carbon(31.0));
    desk.agree("claude_api");
    let id = desk.start();
    // By the atom, not by the state in between: that one may be over before anybody looks.
    let asks = |about: &'static str| {
        move |s: &AiState| match s {
            AiState::Asking { wants: Some(wish), .. } => {
                matches!(&wish.command, Command::AtomsSet { atom, .. } if atom.as_str() == about)
            }
            _ => false,
        }
    };
    desk.wait(&id, "the question", asks("a1"));
    desk.ask("ai.decide", json!({ "agree": true })).unwrap();
    desk.wait(&id, "the second question", asks("a2"));
    assert_eq!(desk.atoms()[0].hydrogens.allowed, [3]);
    assert_eq!(desk.atoms()[1].hydrogens.allowed, [2]);
    desk.ask("ai.stop", json!({})).unwrap();
    assert_eq!(desk.end(&id).state, AiState::Stopped);
    assert_eq!(desk.atoms()[1].hydrogens.allowed, [2]);
    let agreed = |d: &mut desk_core::desk::Desk| Ok(d.journal().entries().iter().filter(|e| e.agreed).count());
    assert_eq!(desk.app.with_desk(agreed).unwrap(), 1);
    assert_eq!(desk.ask("ai.decide", json!({ "agree": true })).unwrap_err().code, "not_running");
}

#[test]
fn while_paused_or_taken_over_nothing_changes_and_only_one_works_at_a_time() {
    let many = (0..40).map(|_| Reply::Calls(vec![note("One more.")]));
    let service = Service::start(Options::default(), many);
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let id = desk.start();
    let count = || desk.app.state().unwrap().all::<Note>().count();
    wait_until("the first note", || count() > 0);
    desk.ask("ai.pause", json!({})).unwrap();
    assert_eq!(desk.run(&id).state, AiState::Paused);
    std::thread::sleep(Duration::from_millis(300));
    let (notes, asked) = (count(), service.asked().len());
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!((count(), service.asked().len()), (notes, asked));
    assert_eq!(desk.ask("ai.start", json!({ "service": "claude_api" })).unwrap_err().code, "busy");
    let going = desk.ask("ai.going", json!({})).unwrap();
    assert_eq!((&going[0]["run"], &going[0]["state"]["state"]), (&json!(id), &json!("paused")));

    desk.ask("ai.take_over", json!({})).unwrap();
    assert_eq!(desk.run(&id).state, AiState::TakenOver);
    desk.human(carbon(12.0));
    desk.ask("ai.limits", json!({ "usd": 1.0, "tokens": 1 })).unwrap();
    assert_eq!((desk.run(&id).limit_usd, desk.run(&id).limit_tokens), (Some(1.0), Some(1)));
    desk.ask("ai.hand_back", json!({ "note": "I added an atom." })).unwrap();
    let run = desk.end(&id);
    assert_eq!(run.state, AiState::LimitReached { what: "tokens".into() });
    assert!(count() < 40);
}

#[test]
fn whoever_takes_the_agreement_back_ends_the_run() {
    let service = Service::start(Options::default(), [Reply::Silence(Duration::from_secs(60))]);
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let id = desk.start();
    wait_until("the request", || !service.asked().is_empty());
    let consent = desk.app.state().unwrap().all::<desk_core::model::Consent>().next().unwrap().id.clone();
    desk.human(Command::ConsentWithdraw { consent });
    assert_eq!(desk.end(&id).state, AiState::Stopped);
    assert_eq!(desk.ask("ai.resume", json!({ "run": id })).unwrap_err().code, "consent");
}

#[test]
fn a_run_goes_on_after_the_app_was_killed() {
    let service = Service::start(
        Options::default(),
        [Reply::Calls(vec![note("Before.")]), Reply::Silence(LONG * 3), Reply::Calls(vec![note("After.")])],
    );
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let id = desk.start();
    wait_until("the second request", || service.asked().len() == 2);
    // What is on the disk at this moment is what a killed app leaves behind.
    let working = std::fs::read_dir(desk.folder.path().join("data/working")).unwrap().flatten().map(|e| e.path());
    let copy = working.into_iter().find(|p| p.extension().is_some_and(|e| e == "ailsadesk")).unwrap();
    let left = tempfile::tempdir().unwrap();
    let file = left.path().join("left.ailsadesk");
    std::fs::copy(copy, &file).unwrap();
    // The same app on the same computer: it knows what was agreed to.
    std::fs::create_dir(left.path().join("data")).unwrap();
    let known = "data/agreements.json";
    std::fs::copy(desk.folder.path().join(known), left.path().join(known)).unwrap();
    desk.ask("ai.stop", json!({})).unwrap();
    desk.end(&id);
    let (app, _events) = app_in(left.path());
    app.open_project(&file).unwrap();
    connect(&app, &service);
    let run = app.state().unwrap().get::<AiRun>(&id).cloned().unwrap();
    assert_eq!(run.state, AiState::Interrupted);
    assert!(run.usage.requests == 1 && run.usage.cost_usd.unwrap() > 0.0, "{:?}", run.usage);
    app.run(&Actor::Human, carbon(44.0), None).unwrap();
    ask(&app, "ai.resume", json!({ "run": id })).unwrap();
    let run = wait(&app, &id, "the end", |s| !s.is_live());
    assert_eq!(run.state, AiState::Finished);
    let raw = &service.asked()[2].raw;
    assert!(raw.contains("Solve this.") && raw.contains("was interrupted and goes on now"), "{raw}");
    assert!(raw.contains("[Changed by the user since your last call]"), "{raw}");
    let notes: Vec<String> = app.state().unwrap().all::<Note>().map(|n| n.text.clone()).collect();
    assert_eq!(notes, ["Before.", "After."]);
}

#[test]
fn closing_the_project_interrupts_and_another_service_can_take_over() {
    let service = Service::start(Options::default(), [Reply::Calls(vec![note("Before.")]), Reply::Silence(LONG)]);
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let id = desk.start();
    wait_until("the second request", || service.asked().len() == 2);
    let file = desk.folder.path().join("a.ailsadesk");
    desk.app.save_as(&file).unwrap();
    let begun = Instant::now();
    desk.ask("project.close", json!({})).unwrap();
    assert!(begun.elapsed() < Duration::from_secs(5));
    assert!(desk.app.unsaved().is_empty(), "the last lines of the run are in the user's file");
    assert!(desk.ask("ai.going", json!({})).unwrap().as_array().unwrap().is_empty());

    desk.app.open_project(&file).unwrap();
    assert_eq!(desk.run(&id).state, AiState::Interrupted);
    assert!(desk.journal().ends_with("AI interrupted, because the project was closed"), "{}", desk.journal());

    let other = Service::start(Options::default(), [Reply::Calls(vec![note("With another model.")])]);
    let way = json!({ "by": "open_ai", "profile": "other", "address": format!("{}/v1", other.address) });
    let mine = json!({ "name": "My computer", "way": way, "model": "gemma4:26b" });
    desk.ask("settings.set", json!({ "ai": { "services": { "mine": mine } } })).unwrap();
    let go = json!({ "run": id, "service": "mine", "message": "Go on." });
    assert_eq!(desk.ask("ai.resume", go.clone()).unwrap_err().code, "consent");
    desk.agree("mine");
    desk.ask("ai.resume", go).unwrap();
    let run = desk.end(&id);
    assert_eq!(run.state, AiState::Finished);
    assert_eq!((run.provider.as_str(), run.model.as_str()), ("My computer", "gemma4:26b"));
    // Its own steps from before are not news of somebody else, although the model has another name now.
    let raw = &other.asked()[0].raw;
    assert!(raw.contains("continues in a new conversation") && !raw.contains("[Changed by the user"), "{raw}");
    assert_eq!(desk.app.state().unwrap().all::<Note>().count(), 2);
}

#[test]
fn claude_code_works_on_the_project_through_the_bridge() {
    let desk = desk(None);
    let add = json!({ "element": "C", "shift": 55.1, "hydrogens": [3], "hybrid": ["sp3"], "proton_shifts": [], "why": "Tall line." });
    let script = json!({ "turns": [[
        { "text": "First I look." },
        { "call": "case_look", "input": {} },
        { "call": "atoms_add", "input": add },
        { "text": "One methyl group." },
        { "result": { "model_usage_since_last_result": { "claude-opus-5-6": { "costUSD": 0.02 } } } }
    ]] });
    std::fs::write(desk.folder.path().join("script.json"), script.to_string()).unwrap();
    let program = env!("CARGO_BIN_EXE_fake-claude");
    let way = json!({ "way": { "by": "claude_code", "program": program } });
    desk.ask("settings.set", json!({ "ai": { "services": { "claude_code": way } } })).unwrap();
    let refused = desk.ask("ai.start", json!({ "service": "claude_code" })).unwrap_err();
    assert!(refused.text.en.contains("through Claude Code with the account you use there"), "{}", refused.text.en);
    assert!(!desk.folder.path().join("log.jsonl").exists(), "not even started");
    desk.agree("claude_code");
    let id: Id =
        serde_json::from_value(desk.ask("ai.start", json!({ "service": "claude_code" })).unwrap()["run"].clone())
            .unwrap();
    let run = desk.end(&id);
    assert_eq!(run.state, AiState::Finished, "{}", desk.journal());
    assert_eq!((run.usage.cost_usd, run.usage.basis), (Some(0.02), CostBasis::ListPrice));
    assert_eq!(desk.atoms().len(), 1);
}

#[test]
fn without_a_key_or_service_it_says_so() {
    let service = Service::start(Options::default(), []);
    let desk = desk(Some(&service));
    let way = json!({ "by": "claude_api", "address": service.address });
    let other = json!({ "name": "No key", "way": way, "model": "claude-opus-5-6" });
    desk.ask("settings.set", json!({ "ai": { "services": { "other": other } } })).unwrap();
    desk.agree("other");
    let id: Id =
        serde_json::from_value(desk.ask("ai.start", json!({ "service": "other" })).unwrap()["run"].clone()).unwrap();
    assert_eq!(desk.end(&id).state, AiState::NotSignedIn);
    assert!(service.seen().is_empty());
    assert_eq!(desk.ask("ai.start", json!({ "service": "gone" })).unwrap_err().code, "invalid");
    assert_eq!(desk.ask("ai.pause", json!({})).unwrap_err().code, "not_running");
}

#[test]
fn an_ended_run_keeps_nothing_alive() {
    let service = Service::start(Options::default(), [Reply::Calls(vec![note("One.")])]);
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let id = desk.start();
    desk.end(&id);
    let app = Arc::downgrade(&desk.app);
    drop(desk);
    wait_until("the app to go", || app.upgrade().is_none());
}

#[test]
fn an_ai_that_wants_to_look_the_compound_up_is_refused_and_it_is_recorded() {
    let service = Service::start(
        Options::default(),
        [Reply::Calls(vec![call("search_database", &json!({ "formula": "C10H16O" })), call("case_peek", &json!({}))])],
    );
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let id = desk.start();
    assert_eq!(desk.end(&id).state, AiState::Finished);
    let told = results(&service, 1);
    assert!(told[0].contains("cannot be looked up here"), "{}", told[0]);
    assert!(told[1].contains("There is no tool") && told[1].contains("case_look"), "{}", told[1]);
    let looked: Vec<Lookup> = desk.app.state().unwrap().all::<Lookup>().cloned().collect();
    assert_eq!(looked.len(), 1);
    assert!(!looked[0].allowed && matches!(&looked[0].by, Actor::Ai { run, .. } if *run == id.to_string()));
}

fn setting(desk: &Desk, id: &str) -> Value {
    desk.ask("settings.get", json!({})).unwrap()["ai"]["services"][id].clone()
}

#[test]
fn a_connection_is_set_up_checked_and_removed() {
    let service = Service::start(Options::default(), []);
    let desk = desk(None);
    let checked = |id: &str| desk.ask("ai.check", json!({ "service": id })).unwrap();
    let said = |v: &Value| v["text"]["en"].as_str().unwrap().to_owned();

    let before = checked("claude_api");
    assert_eq!(before["ready"], false);
    assert!(said(&before).contains("Enter a key"), "{before}");
    let first = &before["models"][0];
    assert_eq!((&first["id"], &first["recommended"]), (&json!("claude-opus-5-6"), &json!(true)));
    assert_eq!(first["price"], json!({ "input": 4.0, "output": 20.0 }));
    assert_eq!(before["prices_of"].as_str().unwrap().len(), 10);

    // A key that cannot be one, or is a sign-in of Claude Code, is refused and not quoted.
    for (key, why) in
        [("", "not a key"), ("two words", "not a key"), ("sk-ant-oat01-abcdefghijkl", "sign-in of Claude Code")]
    {
        let refused = desk.ask("ai.key.set", json!({ "service": "claude_api", "key": key })).unwrap_err();
        assert!(refused.text.en.contains(why), "{}", refused.text.en);
        assert!(key.is_empty() || !refused.text.en.contains(key));
    }
    assert!(desk.ask("ai.key.set", json!({ "service": "claude_code", "key": MARKER })).is_err());

    desk.connect(&service);
    let after = checked("claude_api");
    assert_eq!(after["ready"], true, "{after}");
    assert_eq!(service.seen().last().unwrap().key_in, Some("x-api-key"));
    let everything = desk.ask("settings.get", json!({})).unwrap().to_string();
    assert!(!everything.contains(MARKER) && everything.contains("key_for"));

    // The key was entered for one address. It does not go to another one, however the address was changed.
    let other = Service::start(Options::default(), []);
    let mut moved = setting(&desk, "claude_api");
    moved["way"]["address"] = json!(other.address);
    moved["key_for"] = json!(other.address.trim_start_matches("http://"));
    desk.ask("ai.service.set", json!({ "id": "claude_api", "service": moved })).unwrap();
    assert!(said(&checked("claude_api")).contains("Enter a key"));
    assert!(other.seen().is_empty());

    // A new connection gets an id of its own; what it can do is tried out.
    let way = json!({ "by": "open_ai", "profile": "ollama", "address": format!("{}/v1", service.address) });
    let mine = json!({ "name": " Ollama ", "way": way, "model": "gemma4:26b" });
    let kept = desk.ask("ai.service.set", json!({ "service": mine })).unwrap();
    assert_eq!(
        (&kept["id"], &kept["settings"]["ai"]["services"]["ollama"]["name"]),
        (&json!("ollama"), &json!("Ollama"))
    );
    assert_eq!(desk.ask("ai.service.set", json!({ "service": mine })).unwrap()["id"], "ollama_2");
    assert!(said(&checked("ollama")).contains("answers on this computer"));
    let tried = desk.ask("ai.try", json!({ "service": "ollama", "model": "gemma4:26b" })).unwrap();
    assert_eq!(tried["usable"], true, "{tried}");
    assert_eq!(setting(&desk, "ollama")["way"]["images"], true);

    desk.ask("settings.set", json!({ "ai": { "usual": "ollama" } })).unwrap();
    let left = desk.ask("ai.service.remove", json!({ "service": "ollama" })).unwrap();
    assert!(left["ai"]["services"]["ollama"].is_null() && left["ai"]["usual"] != "ollama");
    assert_eq!(desk.ask("ai.service.set", json!({ "id": "ollama", "service": mine })).unwrap_err().code, "invalid");
    desk.ask("ai.key.remove", json!({ "service": "claude_api" })).unwrap();
    assert_eq!(setting(&desk, "claude_api")["key_for"], Value::Null);
}

#[test]
fn a_model_without_tools_or_eyes_is_told_apart() {
    for (options, usable, says) in [
        (Options { clumsy: true, ..Options::default() }, false, "does not call tools"),
        (Options { blind: true, ..Options::default() }, true, "does not see pictures"),
    ] {
        let service = Service::start(options, []);
        let desk = desk(None);
        let way = json!({ "by": "open_ai", "profile": "other", "address": format!("{}/v1", service.address) });
        let id = desk.ask("ai.service.set", json!({ "service": { "name": "Lab", "way": way } })).unwrap()["id"].clone();
        let tried = desk.ask("ai.try", json!({ "service": id, "model": "m" })).unwrap();
        assert_eq!(tried["usable"], usable);
        assert!(tried["text"]["en"].as_str().unwrap().contains(says), "{tried}");
        assert_eq!(setting(&desk, "other")["way"]["images"], says != "does not see pictures");
    }
}

#[test]
fn a_connection_that_does_not_work_says_what_helps() {
    let desk = desk(None);
    let nobody = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let way = json!({ "by": "open_ai", "profile": "lm_studio", "address": format!("http://{nobody}/v1") });
    desk.ask("ai.service.set", json!({ "service": { "name": "LM Studio", "way": way } })).unwrap();
    let checked = desk.ask("ai.check", json!({ "service": "lm_studio" })).unwrap();
    assert!(checked["text"]["en"].as_str().unwrap().contains("Is LM Studio running?"), "{checked}");

    let program = json!({ "way": { "by": "claude_code", "program": env!("CARGO_BIN_EXE_fake-claude") } });
    desk.ask("settings.set", json!({ "ai": { "services": { "claude_code": program } } })).unwrap();
    let script = |s: Value| std::fs::write(desk.folder.path().join("script.json"), s.to_string()).unwrap();
    script(json!({ "turns": [] }));
    let checked = desk.ask("ai.check", json!({ "service": "claude_code" })).unwrap();
    assert!(
        checked["ready"] == true && checked["text"]["en"].as_str().unwrap().contains("covered by your plan"),
        "{checked}"
    );
    script(json!({ "turns": [], "account": { "loggedIn": false } }));
    let checked = desk.ask("ai.check", json!({ "service": "claude_code" })).unwrap();
    assert!(checked["text"]["de"].as_str().unwrap().contains("tippe claude und melde Dich dort"), "{checked}");
    let nowhere = json!({ "way": { "program": "/nowhere/claude" } });
    desk.ask("settings.set", json!({ "ai": { "services": { "claude_code": nowhere } } })).unwrap();
    let checked = desk.ask("ai.check", json!({ "service": "claude_code" })).unwrap();
    assert_eq!(checked["ready"], false);

    // Whoever reads along on the way is mentioned when the person is asked.
    let way = json!({ "by": "open_ai", "profile": "vllm", "address": "http://lab.example.org:8000/v1" });
    desk.ask("ai.service.set", json!({ "service": { "name": "Lab", "way": way } })).unwrap();
    let needs = desk.ask("ai.needs", json!({ "service": "vllm" })).unwrap();
    assert!(needs["text"]["en"].as_str().unwrap().contains("without encryption"), "{needs}");
    assert_eq!(needs["address"], "lab.example.org:8000");
}

/// A program from outside and the calls it makes, one after another.
struct Outsider(Client);

impl Outsider {
    fn start(desk: &Desk) -> Self {
        let data = desk.folder.path().join("data").to_string_lossy().into_owned();
        let bridge = PathBuf::from(env!("CARGO_BIN_EXE_sample-bridge"));
        Self(Client::start(&bridge, &[&data], &[], true))
    }
    fn call(&mut self, name: &str, input: &Value) -> (bool, String) {
        let done = self.0.get("tools/call", json!({ "name": name, "arguments": input })).unwrap();
        (done["isError"] == true, done["content"][0]["text"].as_str().unwrap().to_owned())
    }
}

fn knocks(desk: &Desk) -> Option<Value> {
    let all = desk.ask("ai.visitors", json!({})).unwrap();
    all.as_array().unwrap().iter().find(|v| !v["needs"].is_null()).cloned()
}

#[test]
fn a_program_from_outside_works_on_a_project_only_after_agreement() {
    let desk = desk(None);
    desk.ask("settings.set", json!({ "ai": { "visitors": true } })).unwrap();
    let mut outsider = Outsider::start(&desk);
    let calling = std::thread::spawn(move || {
        let first = outsider.call("case_look", &json!({}));
        (outsider, first)
    });
    wait_until("the question", || knocks(&desk).is_some());
    let asked = knocks(&desk).unwrap();
    assert_eq!(asked["name"], "Sample Client");
    let text = asked["needs"]["text"]["de"].as_str().unwrap();
    assert!(text.contains("das sich „Sample Client“ nennt") && text.contains("nicht isoliert"), "{text}");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!calling.is_finished(), "it gets nothing before");
    let needs = &asked["needs"];
    let args = json!({ "recipient": needs["recipient"], "address": needs["address"], "kinds": needs["kinds"] });
    desk.ask("run", json!({ "command": { "cmd": "consent.give", "args": args } })).unwrap();
    let (mut outsider, first) = calling.join().unwrap();
    assert!(!first.0 && first.1.contains("Formula unknown"), "{}", first.1);
    assert!(knocks(&desk).is_none());
    assert!(!outsider.call("notes_add", &json!({ "text": "From outside." })).0);
    let last = desk.app.with_desk(|d| Ok(d.journal().entries().last().cloned())).unwrap().unwrap();
    assert!(matches!(&last.actor, Actor::Ai { run, .. } if run == "mcp:Sample Client"), "{:?}", last.actor);

    // What it was told counts as read, but not before.
    desk.human(carbon(30.0));
    let (refused, text) = outsider.call("notes_add", &json!({ "text": "Too early." }));
    assert!(refused && text.contains("outdated") && text.contains("[Changed by others"), "{text}");
    assert!(!outsider.call("notes_add", &json!({ "text": "In time." })).0);

    // What a person decided stays, because nobody can be asked here.
    let set = json!({ "atom": "a1", "hydrogens": [3], "why": "It is a methyl." });
    let (refused, text) = outsider.call("atoms_set", &set);
    assert!(refused && text.contains("human_decision"), "{text}");

    // Another project is another question, and a surprise.
    desk.app.new_project().unwrap();
    let calling = std::thread::spawn(move || {
        let no = outsider.call("case_look", &json!({}));
        let again = outsider.call("case_look", &json!({}));
        (outsider, no, again)
    });
    wait_until("the question", || knocks(&desk).is_some());
    desk.ask("ai.visitor.decline", json!({ "name": "Sample Client" })).unwrap();
    let (mut outsider, no, again) = calling.join().unwrap();
    assert!(no.0 && no.1.contains("does not want you to work"), "{}", no.1);
    assert_eq!(no, again, "it is not asked twice");
    // The no was meant for that project.
    desk.app.new_project().unwrap();
    let calling = std::thread::spawn(move || {
        let done = outsider.call("notes_add", &json!({ "text": "Wrong project." }));
        (outsider, done)
    });
    wait_until("the question", || knocks(&desk).is_some());
    desk.ask("run", json!({ "command": { "cmd": "consent.give", "args": args } })).unwrap();
    let (mut outsider, (refused, text)) = calling.join().unwrap();
    assert!(refused && text.contains("Another project is open"), "{text}");
    assert!(!outsider.call("notes_add", &json!({ "text": "Now I know." })).0);

    desk.ask("settings.set", json!({ "ai": { "visitors": false } })).unwrap();
    let (refused, text) = outsider.call("case_look", &json!({}));
    assert!(refused && text.contains("not let in"), "{text}");
    desk.app.close();
    desk.ask("settings.set", json!({ "ai": { "visitors": true } })).unwrap();
    assert!(outsider.call("case_look", &json!({})).1.contains("No project is open"));
    let how = desk.ask("ai.outside", json!({})).unwrap();
    assert!(how["claude_code"].as_str().unwrap().starts_with("claude mcp add --transport stdio"), "{how}");
    assert!(serde_json::from_str::<Value>(how["claude_desktop"].as_str().unwrap()).unwrap()["mcpServers"].is_object());
}

#[test]
fn while_an_ai_of_the_app_works_a_program_from_outside_only_looks() {
    let service = Service::start(Options::default(), [Reply::Silence(LONG * 3)]);
    let desk = desk(Some(&service));
    desk.ask("settings.set", json!({ "ai": { "visitors": true } })).unwrap();
    let all = json!(["sample", "peaks", "pictures", "structure", "notes"]);
    let args = json!({ "recipient": "Sample Client", "address": "MCP", "kinds": all });
    desk.ask("run", json!({ "command": { "cmd": "consent.give", "args": args } })).unwrap();
    desk.agree("claude_api");
    let id = desk.start();
    let mut outsider = Outsider::start(&desk);
    assert!(!outsider.call("case_look", &json!({})).0);
    let (refused, text) = outsider.call("notes_add", &json!({ "text": "x" }));
    assert!(refused && text.contains("change nothing until it is done"), "{text}");
    desk.ask("ai.stop", json!({})).unwrap();
    desk.end(&id);
    assert!(!outsider.call("notes_add", &json!({ "text": "x" })).0);
}

#[test]
fn a_reviewer_sees_the_case_but_not_the_reasons() {
    const REASON: &str = "Because of a hunch about thujone.";
    let add = json!({ "element": "C", "shift": 55.1, "hydrogens": [3], "hybrid": ["sp3"], "proton_shifts": [], "why": REASON });
    let support = json!([{ "text": REASON, "refs": [] }]);
    let declare = |kind: &str| json!({ "kind": kind, "key": null, "support": support, "open": support, "why": REASON });
    let service = Service::start(
        Options::default(),
        [Reply::Calls(vec![
            call("atoms_add", &add),
            note(REASON),
            call("conclusion_declare", &declare("undecided")),
            call("conclusion_declare", &declare("not_enough_data")),
        ])],
    );
    let desk = desk(Some(&service));
    desk.human(Command::NotesAdd { about: None, text: "Isolated from sage.".into() });
    desk.agree("claude_api");
    assert_eq!(desk.ask("ai.review", json!({ "service": "claude_api" })).unwrap_err().code, "invalid");
    let solver = desk.start();
    desk.end(&solver);
    let conclusion = desk.app.state().unwrap().all::<Conclusion>().next().cloned();
    let conclusion = conclusion.unwrap_or_else(|| panic!("{:?}", results(&service, 1)));
    // That several structures fit cannot be known before anything was searched.
    let refused = &results(&service, 1)[2];
    assert!(refused.contains("no search of the present entries"), "{refused}");

    let verdict = json!({ "conclusion": conclusion.id, "verdict": "objections", "why": "Looked at everything.",
        "findings": [{ "text": "Nothing excludes the rival.", "refs": ["a1"] }] });
    let looks = ["case_look", "atoms_look", "record_look"].map(|n| call(n, &json!({})));
    let second = Service::start(
        Options::default(),
        [
            Reply::Calls(looks.to_vec()),
            Reply::Calls(vec![note("x")]),
            Reply::Calls(vec![call("review_record", &verdict)]),
        ],
    );
    desk.connect(&second);
    desk.agree("claude_api");
    desk.ask("settings.set", json!({ "ai": { "usual": "claude_api" } })).unwrap();
    let id: Id = serde_json::from_value(desk.ask("ai.review", json!({})).unwrap()["run"].clone()).unwrap();
    let run = desk.end(&id);
    assert_eq!((run.state, run.role, run.about), (AiState::Finished, AiRole::Reviewer, Some(conclusion.id.clone())));
    second.audit().unwrap();
    let asked = second.asked();
    let first = &asked[0];
    assert!(first.raw.contains("Your task is to refute it") && first.raw.contains("that the data are not sufficient"));
    let names: Vec<&str> =
        first.body["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"review_record") && names.contains(&"spectrum_picture"));
    for name in ["ask_user", "record_look", "atoms_set", "conclusion_declare", "notes_add"] {
        assert!(!names.contains(&name), "{name}");
    }
    let told = results(&second, 1);
    assert!(told[0].contains("Isolated from sage.") && told[1].contains("55.1"), "{told:?}");
    assert!(told[2].contains("There is no tool"), "{}", told[2]);
    assert!(results(&second, 2)[0].contains("There is no tool"));
    for request in &asked {
        assert!(!request.raw.contains("hunch"), "{}", request.raw);
    }
    let review = desk.app.state().unwrap().all::<Review>().next().cloned().unwrap();
    assert_eq!((&review.of, review.findings.len()), (&conclusion.id, 1));
    assert_eq!(desk.app.state().unwrap().all::<Note>().count(), 2);
}

#[test]
fn a_model_on_this_computer_needs_no_agreement_unless_it_is_somewhere_else() {
    let service = Service::start(Options::default(), []);
    let desk = desk(None);
    let way = json!({ "by": "open_ai", "profile": "ollama", "address": format!("{}/v1", service.address) });
    let mine = json!({ "name": "Ollama", "way": way, "model": "gemma4:26b" });
    desk.ask("ai.service.set", json!({ "service": mine })).unwrap();
    let needs = |model: Option<&str>| desk.ask("ai.needs", json!({ "service": "ollama", "model": model })).unwrap();
    assert_eq!((&needs(None)["here"], &needs(None)["agreed"]), (&json!(true), &json!(true)));
    let id: Id =
        serde_json::from_value(desk.ask("ai.start", json!({ "service": "ollama" })).unwrap()["run"].clone()).unwrap();
    // A change of the project looks at the agreements again; a run that needs none goes on.
    desk.human(carbon(30.0));
    let run = desk.end(&id);
    assert_eq!((run.state, run.usage.basis), (AiState::Finished, CostBasis::Free));

    // Ollama passes these on to the computers of its maker, although the address is the same.
    let asked = service.asked().len();
    for model in ["gemma4:cloud", "gpt-oss:120b-cloud"] {
        let there = needs(Some(model));
        assert_eq!((&there["here"], &there["agreed"]), (&json!(false), &json!(false)), "{model}");
        assert_eq!(there["address"], "ollama.com");
        let start = json!({ "service": "ollama", "model": model });
        assert_eq!(desk.ask("ai.start", start).unwrap_err().code, "consent", "{model}");
        let go_on = json!({ "run": id, "model": model });
        assert_eq!(desk.ask("ai.resume", go_on).unwrap_err().code, "consent", "{model}");
    }
    assert_eq!(service.asked().len(), asked);
    // A program that is not known to run models itself may be a gateway.
    let way = json!({ "by": "open_ai", "profile": "other", "address": format!("{}/v1", service.address) });
    desk.ask("ai.service.set", json!({ "service": { "name": "Gateway", "way": way, "model": "m" } })).unwrap();
    let needs = desk.ask("ai.needs", json!({ "service": "other" })).unwrap();
    assert!(needs["here"] == false && needs["text"]["en"].as_str().unwrap().contains("is not known here"), "{needs}");
}

#[test]
fn services_are_offered_in_the_order_we_recommend_with_what_they_take() {
    let desk = desk(None);
    for (profile, name) in [("other", "Lab"), ("open_ai", "OpenAI"), ("ollama", "Ollama")] {
        let address = (profile == "other").then_some("https://lab.example.org/v1");
        let way = json!({ "by": "open_ai", "profile": profile, "address": address });
        desk.ask("ai.service.set", json!({ "service": { "name": name, "way": way, "model": "m" } })).unwrap();
    }
    let all = desk.ask("ai.services", json!({})).unwrap();
    let names: Vec<&str> = all.as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Claude Code", "Claude API", "Ollama", "OpenAI", "Lab"]);
    let says = |i: usize| all[i]["says"]["en"].as_str().unwrap();
    assert!(says(0).contains("quota") && says(1).contains("billed") && says(2).contains("Costs nothing"));
    assert_eq!((&all[2]["here"], &all[3]["here"]), (&json!(true), &json!(false)));
    // Where the data go is said for the model that is chosen now.
    let goes = || desk.ask("ai.services", json!({})).unwrap()[2]["goes"]["en"].as_str().unwrap().to_owned();
    assert!(goes().contains("Data do not leave it"), "{}", goes());
    desk.ask("settings.set", json!({ "ai": { "services": { "ollama": { "model": "gemma4:cloud" } } } })).unwrap();
    assert!(goes().contains("passes the data on to its own servers (ollama.com)"), "{}", goes());
}

fn asks(s: &AiState) -> bool {
    matches!(s, AiState::Asking { .. })
}

/// Whoever is asked has to see what would change, why, and what they had decided, in both languages and without ids.
#[test]
fn the_question_says_what_would_change_and_why() {
    let bond = json!({ "links": ["l1"], "status": "used", "why": "The cross-peak is as strong as its neighbours." });
    let methyl = json!({ "atom": "a1", "hydrogens": [3], "why": "Three protons by the integral." });
    let gone = json!({ "atoms": ["a2"], "why": "It is the solvent." });
    let service = Service::start(
        Options::default(),
        [
            Reply::Calls(vec![call("links_set", &bond)]),
            Reply::Calls(vec![call("atoms_set", &methyl)]),
            Reply::Calls(vec![call("atoms_remove", &gone)]),
        ],
    );
    let desk = desk(Some(&service));
    let mut carbon_with = carbon(17.83);
    if let Command::AtomsAdd { proton_shifts, .. } = &mut carbon_with {
        *proton_shifts = vec![0.93];
    }
    let proton = desk.human(carbon_with).remove(0);
    let far = desk.human(carbon(163.11)).remove(0);
    desk.human(Command::LinksAdd {
        kind: desk_core::model::LinkKind::Hmbc,
        a: vec![far],
        b: vec![proton],
        status: desk_core::model::LinkStatus::Held,
        reach: None,
    });
    desk.ask("run", json!({ "command": { "cmd": "sample.set", "args": { "formula": "C2H6O" } } })).unwrap();
    desk.agree("claude_api");
    let id = desk.start();
    let wish = |run: AiRun| match run.state {
        AiState::Asking { wants: Some(wish), .. } => *wish,
        other => panic!("{other:?}"),
    };
    let first = wish(desk.wait(&id, "the first question", asks));
    assert_eq!(first.changes.len(), 1, "{first:?}");
    let change = &first.changes[0];
    assert_eq!((change.what.en.as_str(), change.what.de.as_str()), ("HMBC 163.11 / 0.93", "HMBC 163.11 / 0.93"));
    assert_eq!((change.before.de.as_str(), change.after.de.as_str()), ("zurückgehalten", "verwendet"));
    assert_eq!((change.before.en.as_str(), change.after.en.as_str()), ("held back", "used"));
    assert_eq!(first.why.as_deref(), Some("The cross-peak is as strong as its neighbours."));
    assert_eq!(first.step, Some(3), "the step in which the person decided it");
    desk.ask("ai.decide", json!({ "agree": false })).unwrap();
    let second = wish(desk.wait(
        &id,
        "the second question",
        |s| matches!(s, AiState::Asking { wants: Some(w), .. } if matches!(w.command, Command::AtomsSet { .. })),
    ));
    let change = &second.changes[0];
    assert_eq!((change.what.de.as_str(), change.before.de.as_str()), ("C bei 17.83 ppm", "CH2"));
    assert_eq!(change.after.de, "CH3");
    for text in [&change.what, &change.before, &change.after] {
        assert!(!text.en.contains("a1") && !text.en.contains("C1"), "{text:?}");
    }
    desk.ask("ai.decide", json!({ "agree": true })).unwrap();
    let german = |what: &str, is: fn(&Command) -> bool| {
        let run = desk.wait(&id, what, |s| matches!(s, AiState::Asking { wants: Some(w), .. } if is(&w.command)));
        desk.ask("ai.decide", json!({ "agree": false })).unwrap();
        let changes = wish(run).changes;
        changes.iter().map(|c| format!("{}: {} → {}", c.what.de, c.before.de, c.after.de)).collect::<Vec<_>>()
    };
    let asked = german("the carbon", |c| matches!(c, Command::AtomsRemove { .. }));
    assert_eq!(asked[0], "C bei 163.11 ppm: CH2, sp3 → gelöscht");
    desk.end(&id);
}

/// The AI goes at a pair of atoms the person set aside in two ways, while a third correlation speaks about the same carbon. The
/// question names what the person decided, whatever else there is.
#[test]
fn the_question_is_about_the_correlation_the_person_set_aside() {
    use desk_core::model::{LinkKind, LinkStatus};
    let either = json!({ "kind": "hmbc", "a": ["a1"], "b": ["a2", "a3"], "status": "used", "reach": null, "why": "x" });
    let same = json!({ "kind": "hmbc", "a": ["a1"], "b": ["a3"], "status": "used", "reach": null, "why": "x" });
    let narrowed = json!({ "links": ["l1"], "b": ["a3"], "why": "x" });
    let twice = json!({ "atom": "a3", "count": 2, "why": "x" });
    let service = Service::start(
        Options::default(),
        [
            Reply::Calls(vec![call("links_add", &either)]),
            Reply::Text("Done."),
            Reply::Calls(vec![call("links_add", &same)]),
            Reply::Calls(vec![call("links_set", &narrowed)]),
            Reply::Calls(vec![call("atoms_set_equivalents", &twice)]),
            Reply::Text("Done."),
            Reply::Calls(vec![call("links_add", &same)]),
        ],
    );
    let desk = desk(Some(&service));
    for (shift, proton) in [(199.95, None), (30.73, Some(2.67)), (17.83, Some(1.45))] {
        let mut atom = carbon(shift);
        if let Command::AtomsAdd { proton_shifts, .. } = &mut atom {
            proton_shifts.extend(proton);
        }
        desk.human(atom);
    }
    desk.agree("claude_api");
    desk.end(&desk.start());
    let (a, b) = (vec!["a1".into()], vec!["a3".into()]);
    let held = Command::LinksAdd { kind: LinkKind::Hmbc, a, b, status: LinkStatus::Held, reach: None };
    let held = desk.human(held).remove(0);
    // Asked, answered with no, and the words of the question.
    let next = |id: &Id, tool: &str| {
        let is = |s: &AiState| matches!(s, AiState::Asking { wants: Some(w), .. } if w.command.name() == tool);
        let run = desk.wait(id, tool, is);
        desk.ask("ai.decide", json!({ "agree": false })).unwrap();
        let AiState::Asking { wants: Some(wish), .. } = run.state else { panic!() };
        wish.changes.iter().map(|c| format!("{}: {} → {}", c.what.de, c.before.de, c.after.de)).collect::<Vec<_>>()
    };
    let id = desk.start();
    assert_eq!(next(&id, "links.add"), ["HMBC 199.95 / 1.45: zurückgehalten → verwendet"]);
    assert_eq!(next(&id, "links.set"), ["HMBC 199.95 / 1.45: zurückgehalten → verwendet"]);
    let doubled = next(&id, "atoms.set_equivalents");
    assert_eq!(doubled[0], "C bei 17.83 ppm: ein einzelnes Atom → eines von mehreren gleichwertigen Atomen");
    desk.end(&id);
    desk.human(Command::LinksRemove { links: vec![held] });
    let id = desk.start();
    assert_eq!(next(&id, "links.add"), ["HMBC 199.95 / 1.45: von Dir gelöscht → verwendet"]);
    desk.end(&id);
}

fn started(desk: &Desk, params: Value) -> Id {
    serde_json::from_value(desk.ask("ai.start", params).unwrap()["run"].clone()).unwrap()
}

#[test]
fn a_limit_can_be_raised_and_the_run_goes_on() {
    let many = (0..6).map(|_| Reply::Calls(vec![note("One more.")]));
    let service = Service::start(Options::default(), many);
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let id = started(&desk, json!({ "service": "claude_api", "limits": { "usd": null, "tokens": 10 } }));
    let run = desk.end(&id);
    assert_eq!(run.state, AiState::LimitReached { what: "tokens".into() });
    let asked = service.asked().len();
    // Going on without a higher limit would end at once; the app says so instead of trying.
    let refused = desk.ask("ai.resume", json!({ "run": id })).unwrap_err();
    assert_eq!(refused.code, "limit");
    assert!(refused.text.de.contains("erhöhe"), "{}", refused.text.de);
    assert_eq!(service.asked().len(), asked);
    desk.ask("ai.resume", json!({ "run": id, "limits": { "usd": null, "tokens": 50_000_000 } })).unwrap();
    let run = desk.end(&id);
    assert_eq!((run.state, run.limit_tokens), (AiState::Finished, Some(50_000_000)));
}

/// A program on this computer can be a gateway to a paid service. Without a price it is not called free, and a limit in
/// dollars would never be reached.
#[test]
fn without_a_known_price_nothing_is_called_free_and_tokens_are_limited() {
    let service = Service::start(Options::default(), []);
    let desk = desk(None);
    let keep = |profile: &str, name: &str| {
        let way = json!({ "by": "open_ai", "profile": profile, "address": format!("{}/v1", service.address) });
        let kept = desk.ask("ai.service.set", json!({ "service": { "name": name, "way": way, "model": "m" } }));
        kept.unwrap()["id"].as_str().unwrap().to_owned()
    };
    let (gateway, local) = (keep("other", "Gateway"), keep("ollama", "Ollama"));
    desk.agree(&gateway);
    let run = desk.end(&started(&desk, json!({ "service": gateway })));
    assert_eq!((run.usage.basis, run.usage.cost_usd), (CostBasis::Unknown, None));
    assert_eq!((run.limit_usd, run.limit_tokens), (None, Some(1_000_000)));
    let run = desk.end(&started(&desk, json!({ "service": local })));
    assert_eq!((run.usage.basis, run.limit_tokens), (CostBasis::Free, None));
    let offers = desk.ask("ai.services", json!({})).unwrap();
    let limits = |name: &str| offers.as_array().unwrap().iter().find(|o| o["name"] == name).unwrap()["limits"].clone();
    assert_eq!(limits("Gateway"), json!({ "usd": null, "tokens": 1_000_000 }));
    assert_eq!(limits("Claude API"), json!({ "usd": 5.0, "tokens": null }));
    assert_eq!(limits("Ollama"), json!({ "usd": null, "tokens": null }));
}

#[test]
fn a_refusal_is_explained_in_both_languages_with_what_can_be_done() {
    let service = Service::start(Options::default(), [Reply::Refusal { said_before: "Let me see." }]);
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let AiState::Refused { text, .. } = desk.end(&desk.start()).state else { panic!("not refused") };
    assert!(text.en.contains("natural products") && text.en.contains("another model"), "{}", text.en);
    assert!(text.de.contains("Naturstoffen") && text.de.contains("von Hand"), "{}", text.de);
}

/// Each write waits for the disk, 1 to 30 ms on the computers measured, longer on old ones. Before the first request there have to be few.
#[test]
fn little_is_written_before_the_first_request() {
    let service = Service::start(Options::default(), [Reply::Silence(LONG)]);
    let desk = desk(Some(&service));
    desk.agree("claude_api");
    let before = desk.app.with_desk(|d| Ok(d.journal().last_step())).unwrap();
    let id = desk.start();
    wait_until("the first request", || !service.asked().is_empty());
    let (step, lines) =
        desk.app.with_desk(|d| Ok((d.journal().last_step(), d.store().lines(id.as_str(), 0)?.len()))).unwrap();
    let writes = usize::try_from(step - before).unwrap() + lines;
    assert!(writes <= 6, "{} steps and {lines} lines of the transcript", step - before);
    desk.ask("ai.stop", json!({})).unwrap();
    desk.end(&id);
}
