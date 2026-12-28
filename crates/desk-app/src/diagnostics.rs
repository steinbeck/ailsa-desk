//! What went wrong lately, and a report about it that a person can read in full before passing it on.
//!
//! The report names versions, numbers and error messages. It holds no paths, no names of samples, files or people and no
//! keys: messages are cleaned before they are kept, and the rest is counted, not quoted.

use crate::app::{App, lock};
use desk_core::exec::{Refusal, kind_name};
use desk_core::model::Entity;
use desk_core::state::State;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Kept in the file; the report shows the latest of them.
const MOST: usize = 200;
const SHOWN: usize = 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    pub at: String,
    /// Where: a method, `engine`, `interface`, `core`.
    pub place: String,
    pub code: String,
    pub text: String,
}

pub struct Problems {
    file: PathBuf,
    /// Lines in the file, so that it can be cut now and then.
    lines: Mutex<usize>,
}

fn now() -> String {
    jiff::Timestamp::now().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

impl Problems {
    pub fn new(data: &Path) -> Self {
        let file = data.join("problems.jsonl");
        let lines = std::fs::read_to_string(&file).map_or(0, |t| t.lines().count());
        Self { file, lines: Mutex::new(lines) }
    }

    pub fn note(&self, place: &str, code: &str, text: &str) {
        let problem = Problem { at: now(), place: clean(place), code: clean(code), text: clean(text) };
        let Ok(line) = serde_json::to_string(&problem) else { return };
        let mut lines = lock(&self.lines);
        if *lines >= 2 * MOST {
            let kept: Vec<String> = self.all().iter().filter_map(|p| serde_json::to_string(p).ok()).collect();
            let kept = &kept[kept.len().saturating_sub(MOST)..];
            if std::fs::write(&self.file, kept.join("\n") + "\n").is_ok() {
                *lines = kept.len();
            }
        }
        if let Some(folder) = self.file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        // A problem that cannot be written down must not become another one.
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&self.file)
            && writeln!(file, "{line}").is_ok()
        {
            *lines += 1;
        }
    }

    pub fn all(&self) -> Vec<Problem> {
        let text = std::fs::read_to_string(&self.file).unwrap_or_default();
        text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    }
}

/// Refusals that say nothing about a fault.
pub fn is_ordinary(refusal: &Refusal) -> bool {
    matches!(
        refusal.code.as_str(),
        "no_project" | "no_result" | "history" | "consent" | "busy" | "limit" | "not_running"
    )
}

fn is_path(word: &str) -> bool {
    word.contains(['/', '\\'])
}

/// `spectrum.zip`, `Anna.ailsadesk:`, but not `3.5`, `e.g.` or `C14H18O2.`
fn is_file_name(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    let Some((name, ending)) = word.rsplit_once('.') else { return false };
    name.len() > 1
        && (2..=10).contains(&ending.len())
        && ending.chars().all(char::is_alphanumeric)
        && ending.starts_with(char::is_alphabetic)
}

fn own_names() -> Vec<String> {
    let mut names: Vec<String> = ["USER", "USERNAME", "LOGNAME", "COMPUTERNAME", "HOSTNAME"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .collect();
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    names.extend(home.and_then(|h| h.file_name().map(|n| n.to_string_lossy().into_owned())));
    names.retain(|n| n.chars().count() > 2);
    names
}

/// A message without the names of this project. They stand in sentences like any other word, so only the project knows them.
pub fn without_names(text: &str, state: &State) -> String {
    let mut names: Vec<&str> = Vec::new();
    for entity in state.entities() {
        match &**entity {
            Entity::Project(p) => names.push(&p.title),
            Entity::Source(s) => names.push(&s.name),
            Entity::Fragment(f) => names.push(&f.name),
            Entity::Spectrum(s) => {
                names.extend(s.title.as_deref());
                // `13C` or `HMBC (2)` is what the app calls it itself, and worth knowing.
                let rest = s.label.strip_prefix(kind_name(s.kind)).unwrap_or(&s.label);
                if !rest.chars().all(|c| c.is_ascii_digit() || " ()".contains(c)) {
                    names.push(&s.label);
                }
            }
            _ => {}
        }
    }
    names.retain(|n| n.chars().count() > 2);
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    names.into_iter().fold(text.to_owned(), |text, name| text.replace(name, "…"))
}

/// Names of files and folders in the paths of a request, the longest first. A refusal repeats them without the path around
/// them, and then they look like any other word.
pub fn places_in(params: &serde_json::Value) -> Vec<String> {
    fn collect(value: &serde_json::Value, names: &mut Vec<String>) {
        match value {
            serde_json::Value::String(s) if is_path(s) => {
                for name in s.rsplit(['/', '\\']).filter(|n| !n.is_empty()).take(2) {
                    names.push(name.to_owned());
                    names.extend(name.rsplit_once('.').map(|(stem, _)| stem.to_owned()));
                }
            }
            serde_json::Value::Array(list) => list.iter().for_each(|v| collect(v, names)),
            serde_json::Value::Object(map) => map.values().for_each(|v| collect(v, names)),
            _ => {}
        }
    }
    let mut names = Vec::new();
    collect(params, &mut names);
    names.retain(|n| n.chars().count() > 2);
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    names
}

/// Long words of letters and figures, or what follows the word that announces a key.
fn is_key(word: &str, before: Option<&str>) -> bool {
    let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    let mixed = word.contains(|c: char| c.is_ascii_digit()) && word.contains(|c: char| c.is_ascii_alphabetic());
    let one = word.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    word.starts_with("sk-")
        || (one && mixed && word.len() >= 24)
        || (word.len() > 7 && before.is_some_and(|b| b.trim_end_matches(':').eq_ignore_ascii_case("bearer")))
}

/// Takes out everything that may name a person, a sample or a place: quoted words, paths, file names, the user.
pub fn clean(text: &str) -> String {
    clean_of(text, &own_names())
}

fn clean_of(text: &str, names: &[String]) -> String {
    // What stands in quotation marks was put in from outside.
    let mut out = String::with_capacity(text.len());
    let mut inside: Option<char> = None;
    for c in text.chars().take(2000) {
        match inside {
            Some(end) if c == end => {
                inside = None;
                out.push(c);
            }
            Some(_) => {}
            None => {
                inside = match c {
                    '“' => Some('”'),
                    '„' => Some('“'),
                    '"' => Some('"'),
                    '`' => Some('`'),
                    '«' => Some('»'),
                    _ => None,
                };
                out.push(c);
                if inside.is_some() {
                    out.push('…');
                }
            }
        }
    }
    let mut lines = Vec::new();
    for line in out.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let before = |i: usize| i.checked_sub(1).and_then(|i| words.get(i)).copied();
        let words: Vec<&str> =
            words.iter().enumerate().map(|(i, w)| if is_key(w, before(i)) { "[key]" } else { *w }).collect();
        // Folder names may contain spaces: everything from the first to the last piece of a path goes.
        let first = words.iter().position(|w| is_path(w) || is_file_name(w));
        let last = words.iter().rposition(|w| is_path(w) || is_file_name(w));
        lines.push(match (first, last) {
            (Some(first), Some(last)) => {
                let mut kept: Vec<&str> = words[..first].to_vec();
                kept.push("[path]");
                kept.extend(&words[last + 1..]);
                kept.join(" ")
            }
            _ => words.join(" "),
        });
    }
    let mut out = lines.join("\n");
    for name in names {
        out = out.replace(name.as_str(), "[user]");
    }
    out
}

/// Name and version of the system, without the name of the computer.
fn system() -> String {
    let run = |program: &str, arguments: &[&str]| {
        let output = std::process::Command::new(program).args(arguments).output().ok()?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (!text.is_empty()).then_some(text)
    };
    let version = match std::env::consts::OS {
        "macos" => run("sw_vers", &["-productVersion"]).map(|v| format!("macOS {v}")),
        "windows" => run("cmd", &["/c", "ver"]),
        _ => std::fs::read_to_string("/etc/os-release").ok().and_then(|text| {
            let line = text.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="))?;
            Some(line.trim_matches('"').to_owned())
        }),
    };
    version.unwrap_or_else(|| std::env::consts::OS.to_owned())
}

fn program(path: Option<&PathBuf>) -> String {
    let Some(path) = path else { return "missing".into() };
    match std::fs::read(path) {
        Ok(bytes) => {
            let hash = desk_core::store::sha256_hex(&bytes);
            format!("present, SHA-256 begins with {}", hash.get(..12).unwrap_or(&hash))
        }
        Err(e) => format!("present but not readable ({})", e.kind()),
    }
}

/// The whole report. `window` holds names and versions the interface knows, such as that of the shell.
pub fn report(app: &Arc<App>, window: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let mut line = |name: &str, value: &str| {
        let _ = writeln!(out, "{name:<12} {value}");
    };
    line("Ailsa-Desk", env!("CARGO_PKG_VERSION"));
    line("Made", &now());
    let threads = std::thread::available_parallelism().map_or(0, usize::from);
    line("System", &format!("{}, {}, {threads} threads", system(), std::env::consts::ARCH));
    for (name, value) in window.iter().take(8) {
        line(&clean(name), &clean(value));
    }
    line("LSD", &program(app.places.lsd.as_ref()));
    line("Surge", &program(app.places.surge.as_ref()));
    let chem = match &app.places.chem {
        None => "missing".to_owned(),
        Some(program) => {
            format!("{}{}", if app.chem.is_ready() { "ready" } else { "not ready" }, program.versions())
        }
    };
    line("Chemistry", &chem);
    let settings = app.settings.now();
    let live = if settings.live.on { format!("{} s", settings.live.seconds) } else { "off".into() };
    let words = format!(
        "language {:?}, appearance {:?}, running search {live}, wheel {:?}, {} keys changed",
        settings.language,
        settings.appearance,
        settings.wheel,
        settings.keys.len()
    );
    line("Settings", &words);
    let project = app.with_desk(|desk| {
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for entity in desk.state().entities() {
            *kinds.entry(kind(entity)).or_default() += 1;
        }
        let kinds = kinds.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", ");
        let steps = desk.journal().entries().len();
        let damaged = if desk.damage().is_some() { ", damaged" } else { "" };
        Ok(format!("open, {steps} steps{damaged}; {kinds}"))
    });
    line("Project", &project.unwrap_or_else(|_| "none open".into()));

    let problems = app.problems.all();
    let _ = writeln!(out, "\nLatest problems ({} of {})", problems.len().min(SHOWN), problems.len());
    if problems.is_empty() {
        let _ = writeln!(out, "  none");
    }
    for p in problems.iter().rev().take(SHOWN) {
        // Cleaned again: the file may stem from an older version.
        let _ = writeln!(out, "  {}  {}: {}\n    {}", p.at, clean(&p.place), clean(&p.code), clean(&p.text));
    }
    out
}

fn kind(entity: &Entity) -> String {
    serde_json::to_value(entity)
        .ok()
        .and_then(|v| v.get("type").and_then(|t| t.as_str().map(str::to_owned)))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn nothing_that_names_somebody_is_left() {
        let names = vec!["erika".to_owned()];
        for text in [
            "The file “Brucine from Erika.zip” cannot be read.",
            "Die Datei „Brucine from Erika.zip“ ist nicht lesbar.",
            "No such file: /home/erika/My Brucine data/expno 1/ser (os error 2)",
            r"Access denied: C:\Users\erika\My Brucine data\1\fid.",
            "Cannot open Brucine.ailsadesk now",
            "erika has no rights",
            "in `Brucine`: \"Brucine\"",
        ] {
            let cleaned = clean_of(text, &names);
            assert!(!cleaned.contains("Brucine") && !cleaned.to_lowercase().contains("erika"), "{text} -> {cleaned}");
        }
        assert_eq!(clean_of("Error 116 in line 12, e.g. 3.5 ppm.", &names), "Error 116 in line 12, e.g. 3.5 ppm.");
        assert_eq!(clean_of("No such file: /a b/c d/e (os error 2)", &names), "No such file: [path] (os error 2)");
    }

    #[test]
    fn names_in_the_paths_of_a_request_are_known() {
        let params = serde_json::json!({ "command": { "args": { "paths": ["/data/Anna/my Brucine", r"C:\x\Emetine.zip"] } },
            "why": "no path", "n": 3 });
        assert_eq!(places_in(&params), ["Emetine.zip", "my Brucine", "Emetine", "Anna"]);
    }

    #[test]
    fn keys_are_left_out() {
        // Put together here, so that no text in this file looks like a key.
        let (long, short) = ("a1B2c3".repeat(6), "abcd".repeat(3));
        for text in [format!("401: sk-{}-{short}", "ant"), format!("key {long} refused"), format!("Bearer {short}")] {
            let cleaned = clean_of(&text, &[]);
            assert!(cleaned.contains("[key]") && !cleaned.contains(&short) && !cleaned.contains(&long), "{cleaned}");
        }
        for text in ["C14H18O2 cannot be read", "The bearer of this", "LSD 3.5.3, error 116"] {
            assert_eq!(clean_of(text, &[]), text);
        }
    }

    #[test]
    fn the_list_of_problems_stays_short() {
        let folder = tempfile::tempdir().unwrap();
        let problems = Problems::new(folder.path());
        for n in 0..(2 * MOST + 5) {
            problems.note("test", "code", &format!("number {n}"));
        }
        let all = Problems::new(folder.path()).all();
        assert_eq!(all.len(), MOST + 5);
        assert_eq!(all.last().unwrap().text, format!("number {}", 2 * MOST + 4));
    }
}
