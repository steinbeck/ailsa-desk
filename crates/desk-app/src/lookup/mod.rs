//! Known compounds: the optional reference database and the search in it.
//!
//! This stands beside elucidation, not in it. The search is no [`desk_core::command::Command`] and therefore no tool of an
//! AI; it changes nothing in the project except for a note that somebody looked. See `docs/dev/lookup.md`.

mod ask;
mod install;

pub use ask::{Answer, Asked, Suggestion, asked_by_ai, search};
pub use install::Offer;

use crate::app::{App, Event, lock};
use crate::candidates::Candidate;
use crate::rpc::{Reply, give, take};
use crate::why::{because, unread};
use ::lookup::{Contents, Problem};
use desk_core::exec::Refusal;
use desk_core::model::Actor;
use desk_core::text;
use desk_core::text::Text;
use desk_net::Stop;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use ts_rs::TS;

/// What is there, for the interface.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct LookupStatus {
    pub stage: Stage,
    /// Why the last attempt to get the database ended early.
    pub trouble: Option<Text>,
    pub offer: OfferFacts,
}

/// What the user is told before agreeing to a download.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "LookupOffer")]
pub struct OfferFacts {
    /// `AILSA reference database, version 6`
    pub name: String,
    pub doi: String,
    /// Who is contacted.
    pub host: String,
    /// Bytes to download in all.
    #[ts(type = "number")]
    pub download: u64,
    /// Bytes it takes on the disk afterwards.
    #[ts(type = "number")]
    pub installed: u64,
    /// Bytes that must be free now for the rest of the work.
    #[ts(type = "number")]
    pub needed: u64,
    /// Bytes that are free, if the system tells.
    #[ts(type = "number | null")]
    pub free: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "is", rename_all = "snake_case")]
#[ts(rename = "LookupStage")]
pub enum Stage {
    Missing,
    /// A part is there; nothing is going on.
    Begun {
        #[ts(type = "number")]
        held: u64,
    },
    Working {
        work: Work,
        #[ts(type = "number")]
        done: u64,
        #[ts(type = "number")]
        total: u64,
        /// Bytes per second, once that is known.
        #[ts(type = "number | null")]
        speed: Option<u64>,
    },
    Ready {
        contents: Contents,
        /// Name and version of the database.
        name: String,
        /// Path of a file that belongs to the user and is only read.
        file: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(rename = "LookupWork")]
pub enum Work {
    Downloading,
    /// Comparing the checksum.
    Checking,
    Unpacking,
    /// Making the list of all shifts.
    Preparing,
}

/// The thread that gets the database.
struct Worker {
    stop: Stop,
    /// Set before the end is told: whoever hears of it may begin anew at once, although the thread is still leaving.
    over: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

/// The database of this computer; it belongs to the app, not to a project.
pub struct Library {
    folder: Mutex<PathBuf>,
    offer: Mutex<Offer>,
    /// The stage while something is going on.
    working: Mutex<Option<Stage>>,
    trouble: Mutex<Option<Text>>,
    worker: Mutex<Option<Worker>>,
    /// Held for reading by a search and for writing by whoever replaces or removes the files.
    using: RwLock<()>,
    /// The search going on; the next one ends it.
    searching: Mutex<Stop>,
}

impl Library {
    pub fn new(data: &Path) -> Self {
        Self {
            folder: Mutex::new(data.join("reference")),
            offer: Mutex::new(Offer::current()),
            working: Mutex::default(),
            trouble: Mutex::default(),
            worker: Mutex::default(),
            using: RwLock::default(),
            searching: Mutex::default(),
        }
    }

    /// Keeps the database elsewhere than in the app's folder. To be called before anything else.
    pub fn keep_in(&self, folder: &Path) {
        folder.clone_into(&mut lock(&self.folder));
    }

    /// Another download, for tests.
    pub fn offer_instead(&self, offer: Offer) {
        *lock(&self.offer) = offer;
    }

    fn folder(&self) -> PathBuf {
        lock(&self.folder).clone()
    }

    pub fn status(&self) -> LookupStatus {
        let offer = lock(&self.offer).clone();
        let folder = self.folder();
        let stage = lock(&self.working).clone().unwrap_or_else(|| install::stage_on_disk(&folder, &offer));
        let trouble = lock(&self.trouble).clone().or_else(|| install::lost_file(&folder));
        LookupStatus { stage, trouble, offer: offer.facts(&folder) }
    }

    /// Ends a download or its aftermath and waits for that; what is there stays.
    pub fn pause(&self) {
        // Held while waiting, so that nothing new begins before the old one has let go of the files.
        let mut worker = lock(&self.worker);
        if let Some(old) = worker.take() {
            old.stop.stop();
            let _ = old.thread.join();
        }
    }
}

fn storage(e: &std::io::Error) -> Refusal {
    Refusal {
        code: "storage".into(),
        text: because(
            "The files of the reference database cannot be changed: {}.",
            "Die Dateien der Referenzdatenbank lassen sich nicht ändern: {}.",
            e,
        ),
    }
}

/// The methods `lookup.…` of the interface. They are open to people only.
pub(crate) fn handle(app: &Arc<App>, method: &str, params: Value) -> Result<Reply, Refusal> {
    match method {
        "lookup.status" => give(app.lookup.status()),
        "lookup.download" => {
            #[derive(Deserialize)]
            struct P {
                /// The user saw size and recipient and agreed to the connection.
                agreed: bool,
            }
            if !take::<P>(params)?.agreed {
                return Err(Refusal::not_allowed(text!(
                    "The download needs your agreement.",
                    "Der Download braucht Deine Zustimmung."
                )));
            }
            install::download(app)?;
            give(app.lookup.status())
        }
        "lookup.pause" => {
            app.lookup.pause();
            give(app.lookup.status())
        }
        "lookup.use_file" => {
            #[derive(Deserialize)]
            struct P {
                path: PathBuf,
            }
            install::use_file(app, &take::<P>(params)?.path)?;
            give(app.lookup.status())
        }
        "lookup.remove" => {
            install::remove(app)?;
            give(app.lookup.status())
        }
        "lookup.read" => {
            #[derive(Deserialize)]
            struct P {
                text: String,
            }
            give(::lookup::read(&take::<P>(params)?.text))
        }
        "lookup.suggest" => give(app.state().ok().map(|state| ask::suggest(&state))),
        "lookup.search" => give(search(app, &Actor::Human, &take::<Asked>(params)?)?),
        "lookup.drawings" => {
            #[derive(Deserialize)]
            struct P {
                compounds: Vec<i64>,
            }
            give(ask::drawings(app, &take::<P>(params)?.compounds)?)
        }
        _ => Err(crate::rpc::unknown(method)),
    }
}

/// A structure for a compound, or none if it cannot be drawn.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(rename = "LookupDrawing")]
pub struct Drawing {
    #[ts(type = "number")]
    pub compound: i64,
    pub drawing: Option<Candidate>,
}

fn problem(e: &Problem) -> Refusal {
    let text = match e {
        // What exactly is wrong helps nobody who chose the wrong file, and is known in English only.
        Problem::NotTheDatabase(_) => {
            text!("This is not the reference database.", "Das ist nicht die Referenzdatenbank.")
        }
        Problem::Index(_) => text!(
            "The list of shifts is damaged. Remove the database and get it again.",
            "Die Liste der Verschiebungen ist beschädigt. Entferne die Datenbank und lade sie neu."
        ),
        Problem::Cancelled => text!("The search was stopped.", "Die Suche wurde beendet."),
        Problem::Sql(_) | Problem::Io(_) => {
            let why = match e {
                Problem::Io(e) => unread(e),
                // Its words are those of the database, which knows one language.
                _ => text!("the file is damaged or in use", "die Datei ist beschädigt oder in Benutzung"),
            };
            because(
                "The reference database cannot be read: {}.",
                "Die Referenzdatenbank lässt sich nicht lesen: {}.",
                &why,
            )
        }
    };
    Refusal { code: "lookup".into(), text }
}

impl App {
    fn tell_lookup(&self) {
        self.tell(Event::Lookup { status: Box::new(self.lookup.status()) });
    }
}
