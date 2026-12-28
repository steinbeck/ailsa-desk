//! Programs from outside that use the tools over the Model Context Protocol, such as Claude Code or Claude Desktop.
//!
//! They bring an AI and tools of their own, of which this app knows nothing, so what they do is marked as coming from
//! outside. They may ask only if this is switched on in the settings, and in each project a person has to agree before
//! such a program sees anything of it.

use super::Ai;
use super::consent::{self, Needs};
use super::services::cannot;
use super::tools::{self, Access, CaseTools};
use crate::app::{App, Event, lock};
use desk_ai::mcp::{Client, Decision, Front, Reception};
use desk_ai::{Call, ToolOutput, ToolSpec, Tools};
use desk_core::exec::Refusal;
use desk_core::model::Actor;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use ts_rs::TS;

/// How long a call waits for the person before the program is told to come back. Most programs give up after two minutes.
const PATIENCE: Duration = Duration::from_secs(100);

/// A program that has knocked.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct Visitor {
    /// What it calls itself. Not a proof of anything.
    pub name: String,
    pub version: String,
    /// Set while it waits for agreement: what the person is asked.
    pub needs: Option<Needs>,
    /// A person has said no in this project.
    pub declined: bool,
}

#[derive(Default)]
struct Guest {
    visitor: Visitor,
    /// Calls that wait for the person.
    waiting: u32,
    /// Has worked on a project before; another one that is open now may surprise it.
    known: bool,
}

#[derive(Default)]
pub struct Visitors {
    guests: Mutex<BTreeMap<String, Guest>>,
}

/// How to make the tools known to other programs.
#[derive(Debug, Clone, Serialize, TS)]
pub struct Invitation {
    /// A line for the terminal.
    pub claude_code: String,
    /// For the file with the settings of Claude Desktop.
    pub claude_desktop: String,
}

/// Name under which the steps of such a program are recorded.
fn run_of(name: &str) -> String {
    format!("mcp:{name}")
}

struct Door(Weak<App>);

impl Reception for Door {
    fn tools(&self, client: &Client) -> Arc<dyn Tools> {
        Arc::new(FromOutside { app: self.0.clone(), client: client.clone() })
    }
    /// Asked for each project and not for each connection, so not here but with the first call.
    fn admit(&self, _: &Client, decision: Decision) {
        decision.allow();
    }
}

struct FromOutside {
    app: Weak<App>,
    client: Client,
}

impl FromOutside {
    fn tools(&self, app: Arc<App>) -> (Actor, CaseTools) {
        let actor = Actor::Ai { run: run_of(&self.client.name), model: self.client.version.clone() };
        (actor.clone(), CaseTools::new(app, actor, Access::Visitor))
    }

    /// Whether the program may go on; otherwise what it is told.
    fn admitted(&self, app: &App, call: &Call) -> Result<(), &'static str> {
        const OFF: &str = "Programs from outside are not let in. The user can change this in the settings of Ailsa-Desk, under AI access.";
        const NO: &str = "The user does not want you to work on this project.";
        const CLOSED: &str = "No project is open in Ailsa-Desk. Ask the user to open one.";
        let name = &self.client.name;
        let end = Instant::now() + PATIENCE;
        let mut knock: Option<Knock<'_>> = None;
        loop {
            if !app.settings.now().ai.visitors {
                return Err(OFF);
            }
            let state = app.state().map_err(|_| CLOSED)?;
            if consent::is_agreed(app, &state, name, consent::OUTSIDE) {
                return Ok(());
            }
            if knock.is_none() {
                if app.ai.visitors.has_declined(name) {
                    return Err(NO);
                }
                knock = Some(Knock::new(app, &self.client, consent::needs_outside(app, &state, name)));
            } else if app.ai.visitors.has_declined(name) {
                return Err(NO);
            }
            if call.is_cancelled() {
                return Err("Cancelled.");
            }
            if Instant::now() > end {
                return Err(
                    "The user has not agreed yet. Ask them to look at Ailsa-Desk, where a question is waiting, and call again.",
                );
            }
            call.progress(0.0, None, "waiting for the user");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// The question to the person is visible for as long as this exists.
struct Knock<'a> {
    app: &'a App,
    name: String,
}

impl<'a> Knock<'a> {
    fn new(app: &'a App, client: &Client, needs: Needs) -> Self {
        app.ai.visitors.change(app, &client.name, |guest| {
            guest.visitor.name.clone_from(&client.name);
            guest.visitor.version.clone_from(&client.version);
            guest.waiting += 1;
            guest.visitor.needs = Some(needs);
        });
        Self { app, name: client.name.clone() }
    }
}

impl Drop for Knock<'_> {
    fn drop(&mut self) {
        self.app.ai.visitors.change(self.app, &self.name, |guest| {
            guest.waiting = guest.waiting.saturating_sub(1);
            if guest.waiting == 0 {
                guest.visitor.needs = None;
            }
        });
    }
}

impl Visitors {
    fn has_declined(&self, name: &str) -> bool {
        lock(&self.guests).get(name).is_some_and(|g| g.visitor.declined)
    }

    /// Changes what is known of a program and tells the interface if this can be seen.
    fn change(&self, app: &App, name: &str, work: impl FnOnce(&mut Guest)) {
        let changed = {
            let mut guests = lock(&self.guests);
            let guest = guests.entry(name.to_owned()).or_default();
            let before = guest.visitor.clone();
            work(guest);
            (guest.visitor != before).then(|| guest.visitor.clone())
        };
        if let Some(visitor) = changed {
            app.tell(Event::Visitor { visitor: Box::new(visitor) });
        }
    }

    /// Notes that a program is at work. True if it was at work before.
    fn greet(&self, client: &Client) -> bool {
        let mut guests = lock(&self.guests);
        let guest = guests.entry(client.name.clone()).or_default();
        guest.visitor.name.clone_from(&client.name);
        guest.visitor.version.clone_from(&client.version);
        std::mem::replace(&mut guest.known, true)
    }

    /// Another project is another question.
    pub(crate) fn forget_answers(&self) {
        for guest in lock(&self.guests).values_mut() {
            guest.visitor.declined = false;
        }
    }
}

impl Tools for FromOutside {
    fn list(&self) -> Vec<ToolSpec> {
        self.app.upgrade().map(|app| self.tools(app).1.list()).unwrap_or_default()
    }

    fn call(&self, name: &str, input: Value, call: &Call) -> ToolOutput {
        let Some(app) = self.app.upgrade() else { return ToolOutput::error("Ailsa-Desk is closing.") };
        if let Err(why) = self.admitted(&app, call) {
            return ToolOutput::error(why);
        }
        let run = run_of(&self.client.name);
        let only_looks = tools::questions().any(|q| q == name);
        if !only_looks && app.ai.runs.is_at_work() {
            return ToolOutput::error(
                "An AI of the app itself is working on this case. You can look at everything, but change nothing until it is done.",
            );
        }
        let (actor, case) = self.tools(Arc::clone(&app));
        // The first call in this project: what is there now is the case as the program finds it.
        let is_new = app.with_desk(|desk| {
            let last = desk.journal().last_step();
            let is_new = !desk.guard().knows(&run);
            if is_new {
                desk.guard().saw(&run, last);
            }
            Ok(is_new)
        });
        let moved = is_new.unwrap_or(false) && app.ai.visitors.greet(&self.client);
        const MOVED: &str = "[Another project is open than at your last call. Ids mean something else here.]";
        if moved && !only_looks {
            return ToolOutput::error(format!("{MOVED}\nNothing was done. Look at the case first."));
        }
        let mut output = case.call(name, input, call);
        if moved {
            output.text = format!("{MOVED}\n{}", output.text);
        }
        // A program from outside does not tell when its model begins an answer. What was delivered counts as read.
        if let Some((news, last)) = tools::news(&app, &actor) {
            output.text.push_str(&format!("\n\n[Changed by others since your last call]\n{news}"));
            let _ = app.with_desk(|desk| {
                desk.guard().saw(&run, last);
                Ok(())
            });
        }
        output
    }

    fn unknown(&self, name: &str) -> Option<ToolOutput> {
        self.app.upgrade().and_then(|app| self.tools(app).1.unknown(name))
    }
}

impl Ai {
    /// The door through which Claude Code and programs from outside reach the tools; opened when it is first needed.
    pub(crate) fn front(&self, app: &Arc<App>) -> Result<Arc<Front>, Refusal> {
        let engine = self.engine()?;
        let mut front = lock(&self.front);
        if let Some(front) = &*front {
            return Ok(Arc::clone(front));
        }
        let open =
            Front::open(&engine, &app.places.data, Arc::new(Door(Arc::downgrade(app)))).map_err(|e| cannot(&e))?;
        *front = Some(Arc::clone(&open));
        Ok(open)
    }
}

/// One word for a command line, whatever is in it.
fn quoted(word: &str) -> String {
    if !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:".contains(c)) {
        word.to_owned()
    } else if cfg!(windows) {
        format!("\"{word}\"")
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

impl App {
    /// Lets programs from outside knock, if the person has switched this on.
    pub fn ai_open_door(self: &Arc<Self>) -> Result<(), Refusal> {
        if self.settings.now().ai.visitors {
            self.ai.front(self)?;
        }
        Ok(())
    }

    pub fn ai_visitors(&self) -> Vec<Visitor> {
        lock(&self.ai.visitors.guests).values().map(|g| g.visitor.clone()).collect()
    }

    /// The person does not want this program in this project. To let it in, they give their agreement (`consent.give`).
    pub fn ai_decline(&self, name: &str) {
        self.ai.visitors.change(self, name, |guest| guest.visitor.declined = true);
    }

    pub fn ai_outside(&self) -> Invitation {
        let (program, arguments) = &self.ai.equipment.bridge;
        let program = program.to_string_lossy().into_owned();
        let words: Vec<String> = std::iter::once(&program).chain(arguments).map(|w| quoted(w)).collect();
        let server = json!({ "mcpServers": { "ailsa-desk": { "command": program, "args": arguments } } });
        Invitation {
            claude_code: format!("claude mcp add --transport stdio --scope user ailsa-desk -- {}", words.join(" ")),
            claude_desktop: serde_json::to_string_pretty(&server).unwrap_or_default(),
        }
    }
}
