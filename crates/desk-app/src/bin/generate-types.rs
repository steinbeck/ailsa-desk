//! Writes the TypeScript types of everything that crosses the border to the interface, and the list of commands.
//!
//! `generate-types <folder>`; CI runs it and fails if the result differs from what is committed.

use desk_core::command::Command;
use serde_json::json;
use std::path::Path;
use ts_rs::{Config, TS};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args().nth(1).ok_or("usage: generate-types <folder>")?;
    let folder = Path::new(&folder);
    if folder.exists() {
        std::fs::remove_dir_all(folder)?;
    }
    std::fs::create_dir_all(folder)?;
    let config = Config::new().with_out_dir(folder).with_large_int("number");
    Command::export_all(&config)?;
    desk_core::model::Entity::export_all(&config)?;
    desk_core::journal::Entry::export_all(&config)?;
    desk_core::exec::Refusal::export_all(&config)?;
    desk_core::text::Language::export_all(&config)?;
    desk_app::app::Event::export_all(&config)?;
    desk_app::rpc::Snapshot::export_all(&config)?;
    desk_app::rpc::Step::export_all(&config)?;
    desk_app::workspace::Known::export_all(&config)?;
    desk_app::candidates::CandidateList::export_all(&config)?;
    desk_app::lookup::LookupStatus::export_all(&config)?;
    desk_app::lookup::Asked::export_all(&config)?;
    desk_app::lookup::Answer::export_all(&config)?;
    desk_app::lookup::Suggestion::export_all(&config)?;
    desk_app::lookup::Drawing::export_all(&config)?;
    lookup::Reading::export_all(&config)?;
    desk_app::checks::Check::export_all(&config)?;
    desk_app::conclude::Draft::export_all(&config)?;
    desk_app::insight::WhatIf::export_all(&config)?;
    desk_app::propose::Outside::export_all(&config)?;
    desk_app::insight::Blame::export_all(&config)?;
    desk_app::conditions::Conditions::export_all(&config)?;
    desk_app::conditions::Named::export_all(&config)?;
    desk_app::conditions::EngineInput::export_all(&config)?;
    desk_app::engines::EngineInfo::export_all(&config)?;
    desk_app::engines::Isomers::export_all(&config)?;
    desk_app::rounds::Round::export_all(&config)?;
    desk_app::compare::Compared::export_all(&config)?;
    desk_app::compare::Shared::export_all(&config)?;
    desk_app::stability::Stability::export_all(&config)?;
    desk_app::fragments::Sketch::export_all(&config)?;
    desk_app::fragments::Block::export_all(&config)?;
    desk_app::idea::Idea::export_all(&config)?;
    desk_app::picture::PictureWish::export_all(&config)?;
    desk_app::output::Export::export_all(&config)?;
    desk_app::output::report::Report::export_all(&config)?;
    desk_app::output::clean::Cleaned::export_all(&config)?;
    desk_app::output::engine::EngineRecord::export_all(&config)?;
    desk_app::output::journal::JournalText::export_all(&config)?;
    desk_app::settings::Settings::export_all(&config)?;
    desk_app::preview::Suggestion::export_all(&config)?;
    desk_app::solvents::KnownSignal::export_all(&config)?;
    desk_app::ai::access::Checked::export_all(&config)?;
    desk_app::ai::access::Tried::export_all(&config)?;
    desk_app::ai::access::Kept::export_all(&config)?;
    desk_app::ai::consent::Needs::export_all(&config)?;
    desk_app::ai::runs::Now::export_all(&config)?;
    desk_app::ai::visitors::Invitation::export_all(&config)?;
    desk_app::ai::runs::Said::export_all(&config)?;
    desk_app::resolution::Resolved::export_all(&config)?;
    desk_app::masses::Scans::export_all(&config)?;
    desk_app::masses::Formulas::export_all(&config)?;
    desk_app::hints::Hint::export_all(&config)?;
    desk_app::spectra::ImportReport::export_all(&config)?;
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
