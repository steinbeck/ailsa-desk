//! An agreement counts where it was given: for this project, in this app, on this computer. A project file is passed on.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_ai::secret::MemoryKeys;
use desk_ai_check::client::Client;
use desk_ai_check::service::{Options, Reply, Service};
use desk_app::ai::Equipment;
use desk_app::app::{App, Places};
use desk_app::rpc::{Reply as Answer, handle};
use desk_core::command::Command;
use desk_core::desk::Desk;
use desk_core::exec::{Done, Refusal};
use desk_core::model::{Actor, Consent};
use desk_core::text::Text;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const SERVICE: &str = "claude_api";
const OUTSIDER: &str = "Sample Client";

/// An app with a data folder of its own: another person, or another computer.
struct Person {
    app: Arc<App>,
    data: PathBuf,
}

fn person(folder: &Path, name: &str, service: &Service) -> Person {
    let data = folder.join(name);
    let places = Places {
        data: data.clone(),
        scratch: folder.join("scratch"),
        lsd: None,
        surge: None,
        chem: None,
        example: None,
    };
    let bridge = (PathBuf::from(env!("CARGO_BIN_EXE_sample-bridge")), vec![data.to_string_lossy().into_owned()]);
    let equipment = Equipment { keys: Box::new(MemoryKeys::default()), bridge, extra: vec![] };
    let app = App::with(places, channel().0, equipment);
    app.live.switch(&app, false);
    let person = Person { app, data };
    let way = json!({ "by": "claude_api", "address": service.address });
    person.ask("settings.set", json!({ "ai": { "visitors": true, "services": { SERVICE: { "way": way } } } })).unwrap();
    // Put together here, so that nobody takes it for a real one.
    let key = ["made", "up"].join("-");
    person.ask("ai.key.set", json!({ "service": SERVICE, "key": key })).unwrap();
    person
}

impl Person {
    fn ask(&self, method: &str, params: Value) -> Result<Value, Refusal> {
        match handle(&self.app, method, params)? {
            Answer::Json(value) => Ok(value),
            Answer::Data(..) => panic!("{method}"),
        }
    }
    fn needs(&self) -> Value {
        self.ask("ai.needs", json!({ "service": SERVICE })).unwrap()
    }
    fn give(&self, needs: &Value) {
        let args = json!({ "recipient": needs["recipient"], "address": needs["address"], "kinds": needs["kinds"] });
        self.ask("run", json!({ "command": { "cmd": "consent.give", "args": args } })).unwrap();
    }
    fn agree(&self) {
        self.give(&self.needs());
    }
    fn agreed(&self) -> bool {
        let agreed = self.needs()["agreed"] == true;
        let begun = self.ask("ai.start", json!({ "service": SERVICE, "message": "Solve this." }));
        match &begun {
            Ok(_) => self.ask("ai.stop", json!({})).map(|_| ()).unwrap_or_default(),
            Err(refusal) => assert_eq!(refusal.code, "consent"),
        }
        assert_eq!(begun.is_ok(), agreed, "what is shown is what counts");
        agreed
    }
    fn knocks(&self) -> Option<Value> {
        let all = self.ask("ai.visitors", json!({})).unwrap();
        all.as_array().unwrap().iter().find(|v| !v["needs"].is_null()).map(|v| v["needs"].clone())
    }
    /// Whether a program from outside gets to see the project without a question. If there is one, it is answered with no.
    fn lets_in(&self) -> Result<String, Value> {
        self.app.ai_open_door().unwrap();
        let bridge = PathBuf::from(env!("CARGO_BIN_EXE_sample-bridge"));
        let mut client = Client::start(&bridge, &[self.data.to_str().unwrap()], &[], true);
        let calling = std::thread::spawn(move || client.call("case_look", &json!({})));
        let end = Instant::now() + Duration::from_secs(60);
        while Instant::now() < end {
            if let Some(needs) = self.knocks() {
                self.ask("ai.visitor.decline", json!({ "name": OUTSIDER })).unwrap();
                calling.join().unwrap();
                return Err(needs);
            }
            if calling.is_finished() {
                let answer = calling.join().unwrap();
                assert_ne!(answer["isError"], true, "{answer}");
                return Ok(answer["content"][0]["text"].as_str().unwrap().to_owned());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("no question and no answer")
    }
    fn consents(&self) -> Vec<Consent> {
        self.app.state().unwrap().all::<Consent>().cloned().collect()
    }
}

/// Writes an agreement into a project without anybody having been asked.
fn put(person: &Person, consent: Consent) {
    let record = Command::AppRecord { what: "trap".into() };
    let work = |desk: &mut Desk| {
        desk.record(&Actor::App, record, None, |tx| {
            tx.put(consent);
            Ok(Done::new(Text::same("Agreed")))
        })
    };
    person.app.change(work).unwrap();
}

fn quiet() -> Service {
    Service::start(Options::default(), Vec::<Reply>::new())
}

#[test]
fn an_agreement_does_not_travel_with_the_file() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("passed on.ailsadesk");
    let service = quiet();
    let a = person(folder.path(), "Anna", &service);
    a.app.new_project().unwrap();
    let outside = a.lets_in().expect_err("asked the first time");
    assert_eq!(outside["elsewhere"], Value::Null);
    a.agree();
    a.give(&outside);
    assert!(a.agreed() && a.lets_in().is_ok());
    a.app.save_as(&file).unwrap();

    // Another person opens it: the record is there, but it is no permission.
    let b = person(folder.path(), "Bertha", &service);
    b.app.open_project(&file).unwrap();
    assert_eq!(b.consents().len(), 2);
    let before = service.asked().len();
    assert!(!b.agreed(), "somebody else agreed, not this person");
    assert_eq!(service.asked().len(), before, "nothing was sent");
    let said = b.needs()["elsewhere"]["de"].as_str().unwrap().to_owned();
    assert!(said.contains("schon einmal zugestimmt") && said.contains("Hier gilt das nicht"), "{said}");
    let question = b.lets_in().expect_err("a program from outside is asked about as well");
    assert!(question["elsewhere"]["en"].as_str().unwrap().contains("does not count here"), "{question}");

    // The own agreement stands beside that of the other person, who is not asked again when the file comes back.
    b.agree();
    assert!(b.agreed() && b.needs()["elsewhere"].is_null());
    assert_eq!(b.consents().len(), 3);
    b.app.finish();
    a.app.open_project(&file).unwrap();
    assert!(a.agreed() && a.lets_in().is_ok());
}

#[test]
fn an_agreement_outlives_closing_and_renaming_and_ends_when_it_is_taken_back() {
    let folder = tempfile::tempdir().unwrap();
    let (file, copy) = (folder.path().join("a.ailsadesk"), folder.path().join("copy.ailsadesk"));
    let service = quiet();
    let first = person(folder.path(), "Anna", &service);
    first.app.new_project().unwrap();
    first.agree();
    let once = first.consents();
    first.agree();
    assert_eq!(first.consents(), once, "said twice, agreed once");
    first.app.save_as(&file).unwrap();
    first.app.save_copy(&copy).unwrap();
    first.app.finish();
    drop(first);

    // The app is started again, by the same person.
    let again = person(folder.path(), "Anna", &service);
    for path in [&file, &copy] {
        again.app.open_project(path).unwrap();
        assert!(again.agreed(), "{}", path.display());
    }
    let consent = again.consents()[0].id.clone();
    again.app.run(&Actor::Human, Command::ConsentWithdraw { consent }, None).unwrap();
    assert!(!again.agreed());
    // It was taken back for this project, also where a copy still says yes.
    again.app.open_project(&file).unwrap();
    assert_eq!(again.consents().len(), 1);
    assert!(!again.agreed());
}

/// Older files hold agreements without a mark. Nobody knows who gave them.
#[test]
fn an_agreement_without_a_mark_does_not_count() {
    let folder = tempfile::tempdir().unwrap();
    let service = quiet();
    let a = person(folder.path(), "Anna", &service);
    a.app.new_project().unwrap();
    let needs = a.needs();
    let args = json!({
        "id": "c1", "recipient": needs["recipient"], "address": needs["address"], "kinds": needs["kinds"]
    });
    put(&a, serde_json::from_value(args).unwrap());
    assert!(!a.agreed() && !a.needs()["elsewhere"].is_null());
    a.agree();
    assert!(a.agreed());
}

/// Whoever knows a project can copy the mark of an agreement out of it.
#[test]
fn a_mark_copied_into_another_project_opens_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("trap.ailsadesk");
    let service = quiet();
    let a = person(folder.path(), "Anna", &service);
    a.app.new_project().unwrap();
    a.agree();
    let stolen = a.consents().remove(0);

    let other = person(folder.path(), "Mallory", &service);
    other.app.new_project().unwrap();
    put(&other, stolen);
    other.app.save_as(&file).unwrap();
    other.app.finish();

    a.app.open_project(&file).unwrap();
    assert_eq!(a.consents().len(), 1);
    assert!(!a.agreed(), "the mark is known, the project is another one");
}
