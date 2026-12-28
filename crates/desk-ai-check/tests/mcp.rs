//! The tools over the Model Context Protocol, through the real bridge as a program of its own.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_ai::mcp::{Client as Visitor, Decision, Front, Reception};
use desk_ai::{Engine, Tools};
use desk_ai_check::client::Client;
use desk_ai_check::stage::{Bench, picture};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum Answer {
    Yes,
    No,
    Later,
}

struct Door {
    bench: Arc<Bench>,
    answer: Answer,
    asked: Mutex<Vec<String>>,
    pending: Mutex<Vec<Decision>>,
}

impl Reception for Door {
    fn tools(&self, _: &Visitor) -> Arc<dyn Tools> {
        self.bench.clone()
    }
    fn admit(&self, visitor: &Visitor, decision: Decision) {
        self.asked.lock().unwrap().push(visitor.name.clone());
        match self.answer {
            Answer::Yes => decision.allow(),
            Answer::No => decision.deny(),
            Answer::Later => self.pending.lock().unwrap().push(decision),
        }
    }
}

struct App {
    engine: Engine,
    door: Arc<Door>,
}

impl App {
    fn new(answer: Answer) -> Self {
        let door = Door { bench: Arc::default(), answer, asked: Mutex::default(), pending: Mutex::default() };
        Self { engine: Engine::new().unwrap(), door: Arc::new(door) }
    }
    fn open(&self, data: &Path) -> Arc<Front> {
        Front::open(&self.engine, data, self.door.clone()).unwrap()
    }
}

fn client(data: &Path, modern: bool) -> Client {
    Client::start(Path::new(env!("CARGO_BIN_EXE_sample-bridge")), &[data.to_str().unwrap()], &[], modern)
}

#[test]
fn both_generations_of_clients_get_the_same_tools_and_results() {
    let data = tempfile::tempdir().unwrap();
    let app = App::new(Answer::Yes);
    let _front = app.open(data.path());
    for modern in [true, false] {
        let mut c = client(data.path(), modern);
        let hello = c.hello();
        assert!(hello["instructions"].as_str().unwrap().contains("Every decision needs a reason"));
        if modern {
            assert_eq!(hello["supportedVersions"], json!(["2026-07-28"]));
            assert_eq!((&hello["resultType"], &hello["cacheScope"]), (&json!("complete"), &json!("private")));
            assert_eq!(hello["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "ailsa-desk");
        } else {
            assert_eq!(hello["protocolVersion"], "2025-11-25");
            assert!(hello.get("resultType").is_none());
        }
        let list = c.get("tools/list", json!({})).unwrap();
        let state = list["tools"].as_array().unwrap().iter().find(|t| t["name"] == "project_state").unwrap();
        assert_eq!(
            state["annotations"],
            json!({
                "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false
            })
        );
        assert_eq!(state["outputSchema"]["type"], "object");
        let result = c.call("project_state", &json!({}));
        assert_eq!(result["structuredContent"], json!({ "formula": "C10H16O" }));
        assert_eq!(result["content"][0]["text"], "{\"formula\":\"C10H16O\"}", "the same in words");
        let result = c.call("view_picture", &json!({}));
        assert_eq!(
            result["content"][1],
            json!({ "type": "image", "mimeType": "image/png", "data": picture().base64() })
        );
        let result = c.call("links_set", &json!({}));
        assert_eq!((&result["isError"], &result["content"][0]["text"]), (&json!(true), &json!("`id` is missing.")));
        assert_eq!(c.call("app_mistake", &json!({}))["isError"], true);
        assert_eq!(c.call("no_such_tool", &json!({}))["isError"], true);
        let result = c.call("search_database", &json!({}));
        assert_eq!(
            result["content"][0]["text"], "There is no database here.",
            "the app hears of tools that do not exist"
        );
        assert!(c.finish(), "the bridge ends with its input");
    }
    assert_eq!(*app.door.asked.lock().unwrap(), ["Sample Client", "Sample Client"], "asked once per connection");
}

#[test]
fn wrong_requests_are_answered_as_the_protocol_wants() {
    let data = tempfile::tempdir().unwrap();
    let app = App::new(Answer::Yes);
    let _front = app.open(data.path());
    let mut c = client(data.path(), true);
    let code = |c: &mut Client, text: &str| {
        c.write(text);
        c.next(Duration::from_secs(10)).unwrap()["error"].clone()
    };
    assert_eq!(code(&mut c, "{nonsense")["code"], -32700);
    assert_eq!(code(&mut c, r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)["code"], -32602);
    let old = code(
        &mut c,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"1900-01-01"}}}"#,
    );
    assert_eq!(old["code"], -32022);
    assert_eq!((&old["data"]["requested"], &old["data"]["supported"][0]), (&json!("1900-01-01"), &json!("2026-07-28")));
    let no_capabilities = r#"{"jsonrpc":"2.0","id":3,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#;
    assert_eq!(code(&mut c, no_capabilities)["code"], -32602);
    assert_eq!(c.get("resources/list", json!({})).unwrap_err()["code"], -32601);
    assert_eq!(c.get("ping", json!({})).unwrap_err()["code"], -32601, "gone since 2026-07-28");
    // The connection survived all of this.
    assert_eq!(c.tools().len(), 5);

    let mut c = client(data.path(), false);
    let hello = c.get("initialize", json!({ "protocolVersion": "2099-01-01", "clientInfo": { "name": "x" } })).unwrap();
    assert_eq!(hello["protocolVersion"], "2025-11-25");
    assert_eq!(c.get("ping", json!({})), Ok(json!({})));
    assert_eq!(c.get("server/discover", json!({})).unwrap_err()["code"], -32601);
}

#[test]
fn progress_grows_and_a_cancelled_call_is_never_answered() {
    let data = tempfile::tempdir().unwrap();
    let app = App::new(Answer::Yes);
    let _front = app.open(data.path());
    for modern in [true, false] {
        app.door.bench.calls.lock().unwrap().clear();
        let mut c = client(data.path(), modern);
        c.hello();
        let params = json!({ "name": "engine_run", "arguments": { "ms": 300 }, "_meta": { "progressToken": "p1" } });
        let result = c.get("tools/call", params).unwrap();
        assert_eq!(result["content"][0]["text"], "4 structures");
        let steps: Vec<f64> = c
            .aside
            .iter()
            .filter(|m| m["method"] == "notifications/progress" && m["params"]["progressToken"] == "p1")
            .map(|m| m["params"]["progress"].as_f64().unwrap())
            .collect();
        assert!(steps.len() > 3 && steps.is_sorted_by(|a, b| a < b), "{steps:?}");

        c.aside.clear();
        let long = json!({ "name": "engine_run", "arguments": { "ms": 60000 } });
        let id = c.ask("tools/call", long);
        let begun = Instant::now();
        while app.door.bench.calls.lock().unwrap().len() < 2 {
            assert!(begun.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
        c.tell("notifications/cancelled", &json!({ "requestId": id }));
        // Other work goes on, and nothing more is heard of the cancelled call.
        assert_eq!(c.call("project_state", &json!({}))["content"][0]["type"], "text");
        assert_eq!(c.next(Duration::from_millis(500)), None);
        assert!(c.aside.iter().all(|m| m["id"] != id), "{:?}", c.aside);
    }
}

#[test]
fn a_visitor_has_to_be_admitted() {
    let data = tempfile::tempdir().unwrap();
    let app = App::new(Answer::No);
    let front = app.open(data.path());
    let mut c = client(data.path(), true);
    let result = c.call("links_set", &json!({ "id": "l1" }));
    assert!(result["content"][0]["text"].as_str().unwrap().contains("does not allow"));
    assert!(app.door.bench.names().is_empty(), "nothing was done");
    drop((c, front));

    let app = App::new(Answer::Later);
    let _front = app.open(data.path());
    let mut c = client(data.path(), true);
    c.name = "Evil\u{7}\nName with a very long tail that goes on and on and on and on and on";
    let id = c.ask("tools/call", json!({ "name": "links_set", "arguments": { "id": "l1" } }));
    assert_eq!(c.next(Duration::from_millis(500)), None, "waits for the user");
    let asked = app.door.asked.lock().unwrap().clone();
    assert!(asked[0].starts_with("EvilName with") && asked[0].chars().count() <= 60, "{asked:?}");
    app.door.pending.lock().unwrap().pop().unwrap().allow();
    assert_eq!(c.answer(id)["result"]["content"][0]["text"], "Link l1 is held back.");
    // Without a decision, for example because the window was closed, the answer is no.
    let mut c = client(data.path(), true);
    let id = c.ask("tools/call", json!({ "name": "links_set", "arguments": { "id": "l1" } }));
    let begun = Instant::now();
    while app.door.pending.lock().unwrap().is_empty() {
        assert!(begun.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(10));
    }
    app.door.pending.lock().unwrap().clear();
    assert_eq!(c.answer(id)["result"]["isError"], true);
}

#[test]
fn the_app_may_come_and_go_while_a_client_stays() {
    let data = tempfile::tempdir().unwrap();
    for modern in [true, false] {
        let mut c = client(data.path(), modern);
        c.hello();
        if modern {
            c.ask(
                "subscriptions/listen",
                json!({ "notifications": { "toolsListChanged": true, "promptsListChanged": true } }),
            );
            let agreed = c.next(Duration::from_secs(5)).unwrap();
            assert_eq!(agreed["params"]["notifications"], json!({ "toolsListChanged": true }));
        }
        assert_eq!(c.tools(), ["ailsa_desk_status"]);
        let said = c.call("ailsa_desk_status", &json!({}));
        assert!(said["content"][0]["text"].as_str().unwrap().contains("not running"));
        assert_eq!(c.call("links_set", &json!({ "id": "l1" }))["isError"], true);

        let app = App::new(Answer::Yes);
        let front = app.open(data.path());
        let news = c.next(Duration::from_secs(10)).expect("the client hears that the app is there");
        assert_eq!(news["method"], "notifications/tools/list_changed");
        assert_eq!(news["params"]["_meta"].is_object(), modern);
        assert_eq!(c.tools().len(), 5);
        assert_eq!(c.call("links_set", &json!({ "id": "l1" }))["content"][0]["text"], "Link l1 is held back.");

        drop(front);
        let news = c.next(Duration::from_secs(10)).expect("and that it is gone");
        assert_eq!(news["method"], "notifications/tools/list_changed");
        assert_eq!(c.tools(), ["ailsa_desk_status"]);
        assert!(c.finish());
    }
}

#[test]
fn a_wrong_pass_opens_nothing() {
    let data = tempfile::tempdir().unwrap();
    let app = App::new(Answer::Yes);
    let front = app.open(data.path());
    let env = [("AILSA_DESK_SOCKET", front.address()), ("AILSA_DESK_PASS", "made up")];
    let mut c = Client::start(Path::new(env!("CARGO_BIN_EXE_sample-bridge")), &["nowhere"], &env, true);
    assert_eq!(c.tools(), Vec::<String>::new());
    assert_eq!(c.call("project_state", &json!({}))["isError"], true);
    assert!(app.door.bench.names().is_empty() && app.door.asked.lock().unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn only_the_user_can_open_the_socket_and_dead_ones_are_removed() {
    use std::os::unix::fs::PermissionsExt as _;
    let data = tempfile::tempdir().unwrap();
    let app = App::new(Answer::Yes);
    let front = app.open(data.path());
    let socket = Path::new(front.address()).to_owned();
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&socket), mode(socket.parent().unwrap())), (0o600, 0o700));
    let dead = socket.with_file_name("dead.sock");
    drop(std::os::unix::net::UnixListener::bind(&dead).unwrap());
    // A program that another test starts at this moment holds it for some milliseconds more.
    while std::os::unix::net::UnixStream::connect(&dead).is_ok() {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(dead.exists());
    let second = app.open(data.path());
    assert!(!dead.exists() && socket.exists());
    // The window opened last is the one clients find; closing the first does not take that away.
    drop(front);
    assert_eq!(client(data.path(), true).tools().len(), 5);
    drop(second);

    // A folder with a very long name does not fit into the address of a socket.
    let deep = data.path().join("x".repeat(120));
    let front = app.open(&deep);
    assert!(front.address().len() <= 104, "{}", front.address());
    assert_eq!(client(&deep, true).tools().len(), 5);
}

/// Everything a server may send, for the comparison with the official schema (`tools/check-mcp.py`).
#[test]
fn a_record_for_the_comparison_with_the_official_schema() {
    let Ok(target) = std::env::var("AILSA_DESK_MCP_RECORD") else { return };
    let data = tempfile::tempdir().unwrap();
    let app = App::new(Answer::Yes);
    let _front = app.open(data.path());
    let mut record: Vec<Value> = Vec::new();
    for modern in [true, false] {
        let mut c = client(data.path(), modern);
        let mut note =
            |kind: &str, message: Value| record.push(json!({ "modern": modern, "kind": kind, "message": message }));
        note(if modern { "DiscoverResult" } else { "InitializeResult" }, c.hello());
        note("ListToolsResult", c.get("tools/list", json!({})).unwrap());
        for (tool, input) in [("project_state", json!({})), ("view_picture", json!({})), ("links_set", json!({}))] {
            note("CallToolResult", c.call(tool, &input));
        }
        let run = json!({ "name": "engine_run", "arguments": { "ms": 60 }, "_meta": { "progressToken": 7 } });
        c.get("tools/call", run).unwrap();
        for m in c.aside.drain(..) {
            note("ProgressNotification", m);
        }
        if modern {
            c.ask("subscriptions/listen", json!({ "notifications": { "toolsListChanged": true } }));
            note("SubscriptionsAcknowledgedNotification", c.next(Duration::from_secs(5)).unwrap());
        }
    }
    std::fs::write(target, serde_json::to_string_pretty(&record).unwrap()).unwrap();
}
