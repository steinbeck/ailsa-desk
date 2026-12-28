//! The side of the app: takes connections of bridges, knows who is there, and carries out their calls.

use super::socket::{Duplex, Listener};
use super::talk::{Client, FromApp, ToApp, VERSION, line, read};
use crate::conductor::Engine;
use crate::link::Link;
use crate::tools::{Call, Cancel, Catalogue, OnProgress, ToolOutput, ToolSpec, Tools, plain_name};
use serde_json::Value;
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncWriteExt as _, BufReader};
use tokio::sync::{mpsc, watch};

/// How long a call of a visitor waits for the user's decision before the visitor is told to come back.
const PATIENCE: Duration = Duration::from_secs(120);

/// What the app does about programs from outside.
pub trait Reception: Send + Sync {
    /// The tools for a visitor. Asked once per connection; they act in the visitor's name, not in the user's.
    fn tools(&self, visitor: &Client) -> Arc<dyn Tools>;

    /// Whether the visitor may use them. Asked before the first call of a connection. The app answers at once if the
    /// user has decided about this program before, or whenever the user has decided. The name is what the program says
    /// about itself, so the question should be asked in these words and not as a fact.
    fn admit(&self, visitor: &Client, decision: Decision);
}

/// The answer to the question whether a visitor may come in. Dropping it means no.
pub struct Decision(watch::Sender<Option<bool>>);

impl Decision {
    pub fn allow(self) {
        self.0.send_replace(Some(true));
    }
    pub fn deny(self) {
        self.0.send_replace(Some(false));
    }
}

impl Drop for Decision {
    fn drop(&mut self) {
        self.0.send_if_modified(|answer| answer.is_none() && answer.replace(false).is_none());
    }
}

#[derive(Default)]
struct Passes(Mutex<HashMap<String, Arc<Link>>>);

impl Passes {
    fn all(&self) -> MutexGuard<'_, HashMap<String, Arc<Link>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The open door. Dropping it closes it and ends all connections.
pub struct Front {
    address: String,
    passes: Arc<Passes>,
    door: tokio::task::JoinHandle<()>,
}

/// Lets one run in, for as long as it exists.
pub struct Pass {
    token: String,
    passes: Arc<Passes>,
}

impl Pass {
    pub(crate) fn token(&self) -> &str {
        &self.token
    }
}

impl Drop for Pass {
    fn drop(&mut self) {
        self.passes.all().remove(&self.token);
    }
}

impl Drop for Front {
    fn drop(&mut self) {
        self.door.abort();
    }
}

impl Front {
    /// Opens the door. `data` is the data folder of the app, where the bridge looks for the address.
    pub fn open(engine: &Engine, data: &Path, reception: Arc<dyn Reception>) -> io::Result<Arc<Self>> {
        let _inside = engine.handle().enter();
        let listener = Listener::open(data)?;
        let address = listener.address.clone();
        let passes = Arc::new(Passes::default());
        let door = {
            let passes = passes.clone();
            engine.handle().spawn(async move {
                // Connections end with the door.
                let mut guests = tokio::task::JoinSet::new();
                loop {
                    tokio::select! {
                        come = listener.accept() => match come {
                            Ok(stream) => { guests.spawn(welcome(stream, passes.clone(), reception.clone())); }
                            Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
                        },
                        Some(_) = guests.join_next() => {}
                    }
                }
            })
        };
        Ok(Arc::new(Self { address, passes, door }))
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    pub(crate) fn pass(&self, link: Arc<Link>) -> Pass {
        let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        self.passes.all().insert(token.clone(), link);
        Pass { token, passes: self.passes.clone() }
    }
}

/// Who is on the other end.
enum Guest {
    Run(Arc<Link>),
    Visitor { client: Client, tools: Arc<dyn Tools>, catalogue: Catalogue, admitted: watch::Sender<Option<bool>> },
}

const INSTRUCTIONS: &str = "Ailsa-Desk determines the constitution of organic compounds from NMR data. The tools read and \
    change the project that is open in the app; the user sees every step there. Read the state of the project first. \
    Every decision needs a reason. The user has to agree once before you can use the tools.";

async fn welcome(stream: Box<dyn Duplex>, passes: Arc<Passes>, reception: Arc<dyn Reception>) {
    let (from, mut to) = tokio::io::split(stream);
    let mut from = BufReader::new(from);
    let hello = tokio::time::timeout(Duration::from_secs(10), read::<ToApp>(&mut from)).await;
    let Ok(Some(ToApp::Hello { version, client, pass })) = hello else { return };
    let client = Client::new(&client.name, &client.version);
    let guest = match pass {
        _ if version != VERSION => Err("The app and its bridge have different versions. Please restart both."),
        Some(token) => passes.all().get(&token).cloned().map(Guest::Run).ok_or("This run is over."),
        None => {
            let tools = reception.tools(&client);
            Catalogue::new(tools.list())
                .map(|catalogue| Guest::Visitor { client, tools, catalogue, admitted: watch::Sender::new(None) })
                .map_err(|_| "The app has a mistake in its list of tools.")
        }
    };
    let guest = match guest {
        Ok(guest) => Arc::new(guest),
        Err(why) => {
            let _ = to.write_all(line(&FromApp::Denied { why: why.into() }).as_bytes()).await;
            return;
        }
    };
    let (send, mut outgoing) = mpsc::channel::<FromApp>(64);
    let writer = tokio::spawn(async move {
        while let Some(message) = outgoing.recv().await {
            if to.write_all(line(&message).as_bytes()).await.is_err() || to.flush().await.is_err() {
                return;
            }
        }
    });
    let _ = send.send(FromApp::Welcome { instructions: INSTRUCTIONS.into() }).await;
    let mut running: HashMap<u64, Cancel> = HashMap::new();
    let asked = Arc::new(tokio::sync::Mutex::new(false));
    while let Some(message) = read::<ToApp>(&mut from).await {
        match message {
            ToApp::Hello { .. } => break,
            ToApp::List { id } => {
                let _ = send.send(FromApp::Tools { id, tools: guest.list() }).await;
            }
            ToApp::Cancel { id } => {
                if let Some(cancel) = running.remove(&id) {
                    cancel.cancel();
                }
            }
            ToApp::Call { id, tool, input, name } => {
                running.retain(|_, c| !c.is_cancelled());
                let cancel = Cancel::default();
                running.insert(id, cancel.clone());
                let (guest, reception, send, asked) = (guest.clone(), reception.clone(), send.clone(), asked.clone());
                tokio::spawn(async move {
                    let on_progress: OnProgress = {
                        let send = send.clone();
                        // Progress is dropped if the other side does not keep up.
                        Arc::new(move |progress| drop(send.try_send(FromApp::Progress { id, progress })))
                    };
                    let name = name.unwrap_or_else(|| format!("mcp-{id}"));
                    let output = guest.call(&name, &tool, input, cancel, on_progress, reception.as_ref(), &asked).await;
                    let _ = send.send(FromApp::Output { id, output }).await;
                });
            }
        }
    }
    // The other side is gone; nobody waits for the results any more.
    for cancel in running.values() {
        cancel.cancel();
    }
    drop(send);
    writer.abort();
}

impl Guest {
    fn list(&self) -> Vec<ToolSpec> {
        let (catalogue, inside) = match self {
            Self::Run(link) => (link.catalogue(), true),
            Self::Visitor { catalogue, .. } => (catalogue, false),
        };
        catalogue
            .iter()
            .map(|(name, spec)| ToolSpec {
                name: name.to_owned(),
                // A client that knows a schema for the result may show the model only the data and not the text, and with
                // it not the news. For our own runs everything is in the text.
                output: spec.output.clone().filter(|_| !inside),
                ..spec.clone()
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    async fn call(
        &self,
        id: &str,
        tool: &str,
        input: Value,
        cancel: Cancel,
        on_progress: OnProgress,
        reception: &dyn Reception,
        asked: &tokio::sync::Mutex<bool>,
    ) -> ToolOutput {
        let (client, tools, catalogue, admitted) = match self {
            Self::Run(link) => {
                link.until_announced(id).await;
                let done = link.call(id, tool, Ok(input), cancel, Some(on_progress)).await;
                return ToolOutput { text: done.text, data: None, images: done.images, is_error: done.is_error };
            }
            Self::Visitor { client, tools, catalogue, admitted } => (client, tools, catalogue, admitted),
        };
        {
            let mut asked = asked.lock().await;
            if !*asked {
                *asked = true;
                reception.admit(client, Decision(admitted.clone()));
            }
        }
        let mut answer = admitted.subscribe();
        let decided = tokio::select! {
            () = cancel.0.cancelled() => return ToolOutput::error("Cancelled."),
            decided = tokio::time::timeout(PATIENCE, answer.wait_for(Option::is_some)) => decided,
        };
        match decided.ok().and_then(Result::ok).and_then(|d| *d) {
            Some(true) => {}
            Some(false) => return ToolOutput::error("The user does not allow this program to use Ailsa-Desk."),
            None => {
                return ToolOutput::error(
                    "The user has not agreed yet. Ask them to look at Ailsa-Desk, where a question is waiting, and call \
                     again.",
                );
            }
        }
        let Some(name) = catalogue.original(tool).map(str::to_owned) else {
            let (tools, asked) = (tools.clone(), plain_name(tool));
            let own = tokio::task::spawn_blocking(move || tools.unknown(&asked)).await;
            return own.ok().flatten().unwrap_or_else(|| ToolOutput::error(format!("There is no tool “{tool}”.")));
        };
        let input = if input.is_null() { serde_json::json!({}) } else { input };
        let call = Call { id: id.to_owned(), cancel, on_progress, on_wish: Arc::new(|_| None) };
        let tools = tools.clone();
        tokio::task::spawn_blocking(move || tools.call(&name, input, &call))
            .await
            .unwrap_or_else(|_| ToolOutput::error("This tool failed because of a mistake in the app."))
            .within_limits()
    }
}
