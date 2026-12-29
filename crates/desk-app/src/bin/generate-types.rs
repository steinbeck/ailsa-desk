//! Writes the TypeScript types of everything that crosses the border to the interface, and the list of commands.
//!
//! `generate-types <folder>`; CI runs it and fails if the result differs from what is committed.

use desk_core::command::Command;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use ts_rs::{Config, TS, TypeVisitor};

/// Which type each file is for. Of two types with the same name only the first would be written, without a word.
#[derive(Default)]
struct Names {
    known: BTreeMap<PathBuf, &'static str>,
    clashes: Vec<String>,
}

impl TypeVisitor for Names {
    fn visit<T: TS + 'static + ?Sized>(&mut self) {
        let Some(file) = T::output_path() else { return };
        let this = std::any::type_name::<T::WithoutGenerics>();
        match self.known.get(&file) {
            Some(known) if *known == this => {}
            Some(known) => self.clashes.push(format!("{known} and {this} are both called {}", file.display())),
            None => {
                self.known.insert(file, this);
                T::visit_dependencies(self);
                T::visit_generics(self);
            }
        }
    }
}

struct Types {
    config: Config,
    names: Names,
}

impl Types {
    fn add<T: TS + 'static>(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.names.visit::<T>();
        if let Some(clash) = self.names.clashes.first() {
            return Err(clash.clone().into());
        }
        Ok(T::export_all(&self.config)?)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args().nth(1).ok_or("usage: generate-types <folder>")?;
    let folder = Path::new(&folder);
    if folder.exists() {
        std::fs::remove_dir_all(folder)?;
    }
    std::fs::create_dir_all(folder)?;
    let config = Config::new().with_out_dir(folder).with_large_int("number");
    let mut types = Types { config, names: Names::default() };
    types.add::<Command>()?;
    types.add::<desk_core::model::Entity>()?;
    types.add::<desk_core::journal::Entry>()?;
    types.add::<desk_core::exec::Refusal>()?;
    types.add::<desk_core::text::Language>()?;
    types.add::<desk_app::app::Event>()?;
    types.add::<desk_app::rpc::Snapshot>()?;
    types.add::<desk_app::rpc::Step>()?;
    types.add::<desk_app::workspace::Known>()?;
    types.add::<desk_app::candidates::CandidateList>()?;
    types.add::<desk_app::lookup::LookupStatus>()?;
    types.add::<desk_app::lookup::Asked>()?;
    types.add::<desk_app::lookup::Answer>()?;
    types.add::<desk_app::lookup::Suggestion>()?;
    types.add::<desk_app::lookup::Drawing>()?;
    types.add::<lookup::Reading>()?;
    types.add::<desk_app::checks::Check>()?;
    types.add::<desk_app::conclude::Draft>()?;
    types.add::<desk_app::insight::WhatIf>()?;
    types.add::<desk_app::insight::Blame>()?;
    types.add::<desk_app::conditions::Conditions>()?;
    types.add::<desk_app::conditions::Named>()?;
    types.add::<desk_app::conditions::EngineInput>()?;
    types.add::<desk_app::engines::EngineInfo>()?;
    types.add::<desk_app::engines::Isomers>()?;
    types.add::<desk_app::rounds::Round>()?;
    types.add::<desk_app::stability::Stability>()?;
    types.add::<desk_app::fragments::Sketch>()?;
    types.add::<desk_app::fragments::Block>()?;
    types.add::<desk_app::propose::Outside>()?;
    types.add::<desk_app::compare::Compared>()?;
    types.add::<desk_app::compare::Shared>()?;
    types.add::<desk_app::idea::Idea>()?;
    types.add::<desk_app::picture::PictureWish>()?;
    types.add::<desk_app::output::Export>()?;
    types.add::<desk_app::output::report::Report>()?;
    types.add::<desk_app::output::clean::Cleaned>()?;
    types.add::<desk_app::output::engine::EngineRecord>()?;
    types.add::<desk_app::output::journal::JournalText>()?;
    types.add::<desk_app::settings::Settings>()?;
    types.add::<desk_app::preview::Suggestion>()?;
    types.add::<desk_app::solvents::KnownSignal>()?;
    types.add::<desk_app::ai::access::Checked>()?;
    types.add::<desk_app::ai::access::Tried>()?;
    types.add::<desk_app::ai::access::Kept>()?;
    types.add::<desk_app::ai::consent::Needs>()?;
    types.add::<desk_app::ai::services::AiOffer>()?;
    types.add::<desk_app::ai::runs::Now>()?;
    types.add::<desk_app::ai::visitors::Invitation>()?;
    types.add::<desk_app::ai::runs::Said>()?;
    types.add::<desk_app::ai::runs::Called>()?;
    types.add::<desk_app::ai::runs::Instructions>()?;
    types.add::<desk_app::resolution::Resolved>()?;
    types.add::<desk_app::masses::Scans>()?;
    types.add::<desk_app::masses::Formulas>()?;
    types.add::<desk_app::hints::Hint>()?;
    types.add::<desk_app::spectra::ImportReport>()?;
    types.add::<desk_app::formula_file::FormulaOffer>()?;
    types.add::<desk_app::output::original::FromFile>()?;
    types.add::<desk_app::spectra::SpectrumWords>()?;
    let commands: Vec<_> = Command::ALL
        .iter()
        .map(|(name, text, spec)| {
            let text = text.lines().map(str::trim).collect::<Vec<_>>().join(" ");
            json!({ "name": name, "text": text.trim(), "undoable": spec.undoable, "ai": spec.ai, "why": spec.why })
        })
        .collect();
    std::fs::write(folder.join("commands.json"), serde_json::to_string_pretty(&commands)? + "\n")?;
    Ok(())
}
