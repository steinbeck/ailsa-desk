//! The example solved through the tools of an AI, and what these tools must never give away or allow.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stderr)]

mod common;

use common::session;
use desk_ai::{Call, ToolOutput, Tools};
use desk_app::ai::tools::{Access, Answer, CaseTools};
use desk_core::command::Command;
use desk_core::model::{Actor, Link, LinkStatus, SourceFiles, Spectrum};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

fn ai() -> Actor {
    Actor::Ai { run: "ai1".into(), model: "test".into() }
}

struct Ai<'a> {
    s: &'a common::Session,
    tools: CaseTools,
}

impl Ai<'_> {
    fn call(&self, name: &str, input: Value) -> ToolOutput {
        let step = self.s.app.with_desk(|d| Ok(d.journal().last_step())).unwrap();
        self.s
            .app
            .with_desk(|d| {
                d.guard().saw("ai1", step);
                Ok(())
            })
            .unwrap();
        self.tools.call(name, input, &Call::alone())
    }

    fn done(&self, name: &str, input: Value) -> String {
        let out = self.call(name, input);
        assert!(!out.is_error, "{name}: {}", out.text);
        out.text
    }
}

#[test]
fn every_tool_has_a_schema_that_stands_alone() {
    let s = session();
    for (access, many) in [(Access::Solve, true), (Access::Review, false)] {
        let list = CaseTools::new(Arc::clone(&s.app), ai(), access).list();
        assert_eq!(list.len() > 30, many, "{}", list.len());
        for tool in &list {
            let text = tool.input.to_string();
            assert_eq!(tool.input["type"], "object", "{}", tool.name);
            for reference in text.split("#/$defs/").skip(1) {
                let name = reference.split('"').next().unwrap();
                assert!(tool.input["$defs"].get(name).is_some(), "{}: {name}", tool.name);
            }
            assert!(tool.description.len() > 15 && !text.contains("extra_lsd"), "{}", tool.name);
        }
        // Reserved for people: importing, consent, files, raw input of the engine.
        for name in ["data.import", "data.remove", "consent.give", "project.set", "search.set_manual_lsd", "app.record"]
        {
            assert!(list.iter().all(|t| t.name != name), "{name}");
        }
    }
    let review = CaseTools::new(Arc::clone(&s.app), ai(), Access::Review);
    let out = review.call("notes.add", json!({ "text": "x" }), &Call::alone());
    assert!(out.is_error);
}

#[test]
fn the_example_is_solved_with_the_tools_and_no_name_gets_out() {
    let s = session();
    s.import();
    let ai = Ai { s: &s, tools: CaseTools::new(Arc::clone(&s.app), ai(), Access::Solve) };
    let mut said = vec![ai.done("case.look", json!({}))];
    s.run(Command::SampleSet { formula: Some("C14H18O2".into()), charge: None, solvent: None, exact_mass: None })
        .unwrap();
    let why = "because the spectra say so";
    let carbon = s.spectrum(desk_core::model::SpectrumKind::Carbon).id;
    said.push(ai.done("peaks.pick", json!({ "spectrum": carbon, "min_snr": 8, "why": why })));
    let peaks = ai.done("peaks.look", json!({ "spectrum": carbon }));
    let grease = peaks.lines().find(|l| l.contains("29.71")).unwrap().split_whitespace().next().unwrap().to_owned();
    said.push(peaks);
    said.push(ai.done("peaks.set_role", json!({ "peaks": [grease], "role": "impurity", "why": why })));
    said.push(ai.done("atoms.propose", json!({})));
    said.push(ai.done("atoms.look", json!({})));
    for kind in [desk_core::model::SpectrumKind::Cosy, desk_core::model::SpectrumKind::Hmbc] {
        let id = s.spectrum(kind).id;
        said.push(ai.done("links.propose", json!({ "spectrum": id, "tolerance_indirect": 0, "tolerance_proton": 0 })));
        let picture = ai.call("spectrum.picture", json!({ "spectrum": id }));
        assert!(!picture.is_error && picture.images.len() == 1 && picture.images[0].0.len() > 10_000);
        said.push(picture.text);
    }
    said.push(ai.done("links.look", json!({ "status": "held" })));
    assert!(said.last().unwrap().contains("0.93/163"), "{}", said.last().unwrap());

    // News of the user, also those that name a file, reach the AI without the name.
    let archive = s.folder.path().join("Secret name of the substance.zip");
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../resources/example/example-1.zip");
    std::fs::copy(example, &archive).unwrap();
    s.run(Command::DataImport { paths: vec![archive.to_string_lossy().into_owned()] }).unwrap();
    let late = ai.tools.call("notes.add", json!({ "text": "x" }), &Call::alone());
    assert!(late.is_error && late.text.contains("outdated"), "{}", late.text);
    said.push(late.text);
    let (news, _) = desk_app::ai::tools::news(&s.app, &self::ai()).unwrap();
    assert!(news.contains("data are open"), "{news}");
    said.push(news);
    s.app.change(|desk| desk.undo(&Actor::Human)).unwrap();

    // Mistakes are answered in a way that helps.
    let odd = ai.call("atoms.set", json!({ "atom": "a1", "hydrogen": [1], "why": why }));
    assert!(odd.is_error && odd.text.contains("hydrogens"), "{}", odd.text);
    let silent = ai.call("atoms.set", json!({ "atom": "a1", "hydrogens": [0] }));
    assert!(silent.is_error && silent.text.contains("why"));
    assert!(ai.call("data.import", json!({ "paths": ["/etc"] })).is_error);
    assert!(ai.call("search.set", json!({ "extra_lsd": "DEFF F1 \"/etc/passwd\"", "why": why })).is_error);

    if s.app.places.lsd.is_some() {
        let found = ai.done("search.start", json!({}));
        assert!(found.contains("complete: these are all structures"), "{found}");
        assert!(
            found.contains("What has to be said") && found.contains("LONG_RANGE_NOT_TRIED")
                || found.contains("long_range_not_tried"),
            "{found}"
        );
        said.push(found);
        let held = s.app.state().unwrap().all::<Link>().find(|l| l.status == LinkStatus::Held).unwrap().id.clone();
        said.push(ai.done("what_if", json!({ "links": [held] })));
        said.push(ai.done("search.start", json!({ "long_range": 1 })));
    }
    said.push(ai.done("record.look", json!({})));

    // Nothing the files say about themselves is in any answer.
    let state = s.app.state().unwrap();
    let mut names: Vec<String> = state.all::<SourceFiles>().map(|f| f.name.clone()).collect();
    for spectrum in state.all::<Spectrum>() {
        names.extend(spectrum.title.clone());
        names.push(spectrum.path.clone());
    }
    names.push("Secret name".into());
    names.retain(|n| n.len() > 3);
    assert!(!names.is_empty());
    for text in &said {
        for name in &names {
            assert!(!text.contains(name.as_str()), "“{name}” is in: {text}");
        }
    }
}

#[test]
fn a_person_is_asked_before_their_decision_is_changed() {
    let s = session();
    s.work_through();
    let link = s.app.state().unwrap().all::<Link>().find(|l| l.status == LinkStatus::Used).unwrap().id.clone();
    s.run(Command::LinksSet {
        links: vec![link.clone()],
        status: Some(LinkStatus::Rejected),
        a: None,
        b: None,
        reach: None,
    })
    .unwrap();
    let wish = json!({ "links": [link], "status": "used", "why": "it is strong" });
    let status = || s.app.state().unwrap().get::<Link>(&link).unwrap().status;

    let alone = Ai { s: &s, tools: CaseTools::new(Arc::clone(&s.app), ai(), Access::Solve) };
    assert!(alone.call("links.set", wish.clone()).text.contains("human_decision"));

    let asked = Arc::new(AtomicU32::new(0));
    let counter = Arc::clone(&asked);
    let tools = CaseTools::new(Arc::clone(&s.app), ai(), Access::Solve).asking(Arc::new(move |command, _, _| {
        assert_eq!(command.name(), "links.set");
        if counter.fetch_add(1, Ordering::Relaxed) == 0 { Answer::No(Some("it is noise".into())) } else { Answer::Yes }
    }));
    let asking = Ai { s: &s, tools };
    let refused = asking.call("links.set", wish.clone());
    assert!(refused.is_error && refused.text.contains("it is noise"));
    assert_eq!(status(), LinkStatus::Rejected);
    assert!(!asking.call("links.set", wish).is_error);
    assert_eq!(status(), LinkStatus::Used);
    assert_eq!(asked.load(Ordering::Relaxed), 2);
}
