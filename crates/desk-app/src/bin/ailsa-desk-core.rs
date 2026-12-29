//! The core of Ailsa-Desk as a program. The window starts it and talks to it over standard input and output.

use desk_app::app::{App, Event, Places};
use desk_app::chem::ChemProgram;
use desk_app::rpc::{Reply, handle, is_change};
use desk_app::wire::{Frame, Request, Response, read_frame, write_frame};
use std::io::{BufWriter, stdin, stdout};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};

const HELP: &str = "ailsa-desk-core: the core of Ailsa-Desk

  ailsa-desk-core serve [--data DIR] [--resources DIR] [--reference DIR]
      speak with the interface over stdin and stdout
  ailsa-desk-core mcp [--data DIR]                       offer the tools of the running app to an MCP client
  ailsa-desk-core --version";

/// Value of `--name` on the command line, or of the environment variable.
fn option(arguments: &[String], name: &str, variable: &str) -> Option<PathBuf> {
    let given = arguments.iter().position(|a| a == name).and_then(|i| arguments.get(i + 1));
    given.map(PathBuf::from).or_else(|| std::env::var_os(variable).map(PathBuf::from))
}

fn program(folder: Option<&PathBuf>, name: &str, variable: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::var_os(variable)
        .map(PathBuf::from)
        .or_else(|| folder.map(|f| f.join("engines").join("bin").join(file)))
        .filter(|p| p.is_file())
}

fn data(arguments: &[String]) -> PathBuf {
    option(arguments, "--data", "AILSA_DESK_DATA").unwrap_or_else(|| std::env::temp_dir().join("ailsa-desk"))
}

fn places(arguments: &[String]) -> Places {
    let resources = option(arguments, "--resources", "AILSA_DESK_RESOURCES");
    let chem = std::env::var_os("AILSA_DESK_CHEM_RUNTIME")
        .map(PathBuf::from)
        .or_else(|| resources.as_ref().map(|r| r.join("chem")))
        .and_then(|folder| ChemProgram::in_folder(&folder).ok());
    let data = data(arguments);
    Places {
        // Not in the folder for temporary files: on Linux all people of a computer share it, whoever came first would own our
        // folder there, and everybody could read the input of the searches.
        scratch: data.join("scratch"),
        data,
        lsd: program(resources.as_ref(), "lsd", "AILSA_DESK_LSD"),
        surge: program(resources.as_ref(), "surge", "AILSA_DESK_SURGE"),
        chem,
        example: std::env::var_os("AILSA_DESK_EXAMPLE")
            .map(PathBuf::from)
            .or_else(|| resources.as_ref().map(|r| r.join("example").join("example-1.zip")))
            .filter(|p| p.is_file()),
    }
}

fn answer(app: &Arc<App>, request: Request, out: &Sender<Frame>) {
    let id = request.id;
    let frame = match handle(app, &request.method, request.params) {
        Ok(Reply::Data(mut head, bytes)) => {
            if let Some(map) = head.as_object_mut() {
                map.insert("id".into(), id.into());
            }
            Frame::Data(head, bytes)
        }
        Ok(Reply::Json(result)) => json_frame(&Response::Fine { id, result }),
        Err(error) => json_frame(&Response::Problem { id, error }),
    };
    // If the interface is gone, the main loop ends as well.
    // Whoever gets the answer has already heard of everything that happened before it.
    app.settle();
    let _ = out.send(frame);
}

fn json_frame(message: &impl serde::Serialize) -> Frame {
    Frame::Json(serde_json::to_value(message).unwrap_or_default())
}

fn serve(arguments: &[String]) -> ExitCode {
    // Before anything else is started: what we start must not outlive us.
    let guarded = std::env::current_exe().and_then(|own| leash::start(&own));
    let (out, frames) = channel::<Frame>();
    let writer = std::thread::spawn(move || {
        let mut to = BufWriter::new(stdout().lock());
        for frame in frames {
            if write_frame(&mut to, &frame).is_err() {
                return;
            }
        }
    });
    let (tell, events) = channel::<Event>();
    let app = App::new(places(arguments), tell);
    let resources = option(arguments, "--resources", "AILSA_DESK_RESOURCES");
    let licences = std::env::var_os("AILSA_DESK_LICENCES").map(PathBuf::from);
    if let Some(file) = licences.or_else(|| resources.map(|r| r.join("licences.json"))) {
        let _ = app.licences.set(file);
    }
    {
        // A fault of the core itself, for the diagnostic report; the usual output follows.
        let (app, usual) = (Arc::downgrade(&app), std::panic::take_hook());
        std::panic::set_hook(Box::new(move |info| {
            if let Some(app) = app.upgrade() {
                let at = info.location().map(|l| {
                    format!("line {} of {}", l.line(), l.file().trim_end_matches(".rs").replace(['/', '\\'], " "))
                });
                let said = info.payload_as_str().unwrap_or("unknown");
                app.problems.note("core", "panic", &format!("{said} (at {})", at.unwrap_or_default()));
            }
            usual(info);
        }));
    }
    if let Some(folder) = option(arguments, "--reference", "AILSA_DESK_REFERENCE") {
        app.lookup.keep_in(&folder);
    }
    // For trying out the download without the real one: a file with another offer. Not in released builds.
    #[cfg(debug_assertions)]
    if let Some(offer) = std::env::var_os("AILSA_DESK_LOOKUP_OFFER")
        .and_then(|file| std::fs::read(file).ok())
        .and_then(|text| serde_json::from_slice(&text).ok())
    {
        app.lookup.offer_instead(offer);
    }
    if let Err(e) = guarded {
        app.problems.note("core", "guard", &e.to_string());
    }
    {
        let app = Arc::clone(&app);
        std::thread::spawn(move || desk_app::search::clear_leftovers(&app.places.scratch));
    }
    app.keep_saving();
    if let Err(refusal) = app.ai_open_door() {
        desk_app::diagnostics::note(&app, "mcp", &refusal.code, &refusal.text.en, &[]);
    }
    {
        let out = out.clone();
        std::thread::spawn(move || {
            for event in events {
                if let Event::Mark(done) = event {
                    let _ = done.send(());
                    continue;
                }
                if out.send(json_frame(&event)).is_err() {
                    return;
                }
            }
        });
    }
    {
        let app = Arc::clone(&app);
        // Missing chemistry is reported when it is needed; the app starts without it.
        std::thread::spawn(move || {
            let _ = app.chem.warm_up();
        });
    }
    let (changes, in_order) = channel::<Request>();
    {
        let (app, out) = (Arc::clone(&app), out.clone());
        std::thread::spawn(move || {
            for request in in_order {
                answer(&app, request, &out);
            }
        });
    }
    let mut input = stdin().lock();
    loop {
        match read_frame(&mut input) {
            Ok(Some(Frame::Json(message) | Frame::Data(message, _))) => {
                let Ok(request) = serde_json::from_value::<Request>(message) else { continue };
                if is_change(&request.method) {
                    if changes.send(request).is_err() {
                        break;
                    }
                } else {
                    let (app, out) = (Arc::clone(&app), out.clone());
                    std::thread::spawn(move || answer(&app, request, &out));
                }
            }
            Ok(None) => break,
            Err(e) => {
                eprintln!("ailsa-desk-core: {e}");
                break;
            }
        }
    }
    app.finish();
    app.lookup.pause();
    app.chem.stop();
    drop(out);
    // Threads of finished requests may still hold the channel; the process ends anyway.
    drop(writer);
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("serve") => serve(&arguments),
        Some("mcp") => desk_ai::mcp::bridge(&data(&arguments)),
        Some(leash::COMMAND) => {
            leash::guard(stdin().lock());
            ExitCode::SUCCESS
        }
        Some("--version") => {
            println!("ailsa-desk-core {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{HELP}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_the_app_writes_goes_below_its_own_folder() {
        let given = ["serve", "--data", "home/anna/ailsa"].map(String::from);
        let places = places(&given);
        assert_eq!(places.data, PathBuf::from("home/anna/ailsa"));
        assert!(places.scratch.starts_with(&places.data), "{}", places.scratch.display());
    }
}
