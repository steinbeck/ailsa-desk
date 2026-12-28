//! What an AI gets to see of a case and what it can do with it, and the runs in which it works.
//!
//! The commands are those of people; `desk-core` decides which of them an AI may give and protects what people decided.
//! Names from the data (titles, file names, paths) are never part of an answer: they can give the substance away and they
//! are text from outside.

pub mod access;
mod agreements;
mod blind;
pub mod consent;
pub mod describe;
pub mod methods;
pub mod runs;
pub mod services;
pub mod strategy;
pub mod tools;
pub mod visitors;
mod wish;
pub(crate) mod words;

use crate::app::{Places, lock};
use desk_ai::mcp::Front;
use desk_ai::{Engine, KeyStore, SystemKeys};
use desk_core::exec::Refusal;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What the AI part takes from the computer. Tests put stand-ins here.
pub struct Equipment {
    pub keys: Box<dyn KeyStore>,
    /// The program that carries our tools to Claude Code, with its arguments.
    pub bridge: (PathBuf, Vec<String>),
    /// Added to the environment of Claude Code; empty except in tests.
    pub extra: Vec<(OsString, OsString)>,
}

impl Equipment {
    /// The key store of the system and this program itself.
    pub fn usual(places: &Places) -> Self {
        let program = std::env::current_exe().unwrap_or_else(|_| "ailsa-desk-core".into());
        let arguments = vec!["mcp".into(), "--data".into(), places.data.to_string_lossy().into_owned()];
        Self { keys: Box::new(SystemKeys), bridge: (program, arguments), extra: Vec::new() }
    }
}

pub struct Ai {
    pub(crate) equipment: Equipment,
    engine: Mutex<Option<Arc<Engine>>>,
    front: Mutex<Option<Arc<Front>>>,
    runs: runs::Runs,
    pub(crate) agreements: agreements::Agreements,
    pub(crate) visitors: visitors::Visitors,
}

impl Ai {
    pub fn new(equipment: Equipment, data: &Path) -> Self {
        Self {
            equipment,
            engine: Mutex::default(),
            front: Mutex::default(),
            runs: runs::Runs::default(),
            agreements: agreements::Agreements::new(data),
            visitors: visitors::Visitors::default(),
        }
    }

    /// Started with the first run: most sessions have none.
    pub(crate) fn engine(&self) -> Result<Arc<Engine>, Refusal> {
        let mut engine = lock(&self.engine);
        if let Some(engine) = &*engine {
            return Ok(Arc::clone(engine));
        }
        let new = Arc::new(Engine::new().map_err(|e| services::cannot(&e))?);
        *engine = Some(Arc::clone(&new));
        Ok(new)
    }
}
