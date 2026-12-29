//! What went wrong lately, and a report about it that a person can read in full before passing it on.
//!
//! The report names versions, numbers and error messages. It holds no paths, no names of samples, files or people and no
//! keys: messages are cleaned before they are kept, and the rest is counted, not quoted.

use crate::app::{App, lock};
use desk_core::exec::{Refusal, kind_name};
use desk_core::model::Entity;
use desk_core::state::State;
use serde::{Deserialize, Serialize};
use serde_json::Value;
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

/// `spectrum.zip`, `Anna.ailsadesk:`, `7.zip`, but not `3.5`, `e.g.` or `C14H18O2.`
fn is_file_name(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    let Some((name, ending)) = word.rsplit_once('.') else { return false };
    !name.is_empty()
        && !name.contains('@')
        && (2..=10).contains(&ending.len())
        && ending.chars().all(char::is_alphanumeric)
        && ending.starts_with(char::is_alphabetic)
}

/// Words after which the name of a file may begin.
const LEADING: &[&str] = &[
    "open", "read", "reading", "write", "writing", "load", "loading", "save", "saving", "file", "in", "of", "at", "to",
];

/// `Müller`, `7`, `Brucin`: what may belong to a name with spaces beside a piece of a path. Our own sentences go on in small
/// letters.
fn may_belong_to_a_name(word: &str) -> bool {
    word.chars().find(|c| c.is_alphanumeric()).is_none_or(|c| !c.is_ascii_lowercase())
}

/// Keys, passwords in the head of a request, addresses of people, and the InChIKey, which names a structure.
fn is_secret(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    let (digits, letters) = (word.chars().any(|c| c.is_ascii_digit()), word.chars().any(|c| c.is_ascii_alphabetic()));
    let code = word.chars().all(|c| c.is_ascii_alphanumeric() || "-_=+.~".contains(c));
    let begins =
        ["sk-", "pk-", "key-", "ghp_", "gho_", "github_pat_", "AIza", "eyJ"].iter().any(|b| word.starts_with(b));
    let inchikey = word.len() == 27 && word.split('-').map(str::len).eq([14, 10, 1]);
    (begins && word.len() > 8)
        || (code && digits && letters && word.len() >= 20)
        || inchikey
        || word.split_once('@').is_some_and(|(who, place)| !who.is_empty() && place.contains('.'))
}

/// What a request brought along from outside: names, paths and their parts, titles, formulas. A refusal may repeat it.
pub fn given(params: &Value) -> Vec<String> {
    // `used`, `atoms.set`, `a7`: words of the protocol, which tell what went wrong.
    let ours = |text: &str| text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._".contains(c));
    let mut found = Vec::new();
    let mut open = vec![params];
    while let Some(value) = open.pop() {
        match value {
            Value::String(text) if is_path(text) => {
                found.push(text.clone());
                // A refusal repeats the last parts without the path around them, now and then without the ending.
                for name in text.rsplit(['/', '\\']).filter(|n| !n.is_empty()).take(2) {
                    found.push(name.to_owned());
                    found.extend(name.rsplit_once('.').map(|(stem, _)| stem.to_owned()));
                }
            }
            Value::String(text) if !ours(text) => found.push(text.clone()),
            Value::Array(list) => open.extend(list),
            Value::Object(map) => open.extend(map.values()),
            _ => {}
        }
    }
    found
}

/// Notes a problem without the names of the open project and without those in `given`.
pub fn note(app: &App, place: &str, code: &str, text: &str, given: &[String]) {
    let text = without(text, given.iter().map(String::as_str).collect());
    let text = match app.state() {
        Ok(state) => without_names(&text, &state),
        Err(_) => text,
    };
    app.problems.note(place, code, &text);
}

fn without(text: &str, mut names: Vec<&str>) -> String {
    names.retain(|n| n.chars().count() > 2);
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    names.into_iter().fold(text.to_owned(), |text, name| text.replace(name, "…"))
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
    without(text, names)
}

/// Takes out everything that may name a person, a sample or a place, and what looks like a key: quoted words, paths, file
/// names, the user, addresses.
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
        let mut words: Vec<&str> = Vec::new();
        for word in line.split(' ') {
            let announced = words.last().is_some_and(|w| w.trim_end_matches(':').eq_ignore_ascii_case("bearer"));
            words.push(if announced || is_secret(word) { "[key]" } else { word });
        }
        // Folder names may contain spaces: everything from the first to the last piece of a path goes.
        let first = words.iter().position(|w| is_path(w) || is_file_name(w));
        let last = words.iter().rposition(|w| is_path(w) || is_file_name(w));
        lines.push(match (first, last) {
            (Some(mut first), Some(mut last)) => {
                // `Brucine batch 7.zip`, `/data/Brucine 7`: the neighbours belong to the name. Where a file name begins
                // cannot be seen, so nothing is kept but what stands before the first word that leads up to one.
                if !is_path(words[first]) {
                    let leads = |w: &&str| w.ends_with(':') || LEADING.contains(&w.to_lowercase().as_str());
                    first = words[..first].iter().position(leads).map_or(0, |at| at + 1);
                }
                while words.get(last + 1).is_some_and(|w| may_belong_to_a_name(w) && !w.starts_with('(')) {
                    last += 1;
                }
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
        // Found by a reviewer: names without quotation marks, with spaces, and keys.
        for text in [
            "Brucine batch 7.zip",
            "Cannot open Brucine from Batch 7.zip",
            "cannot read /home/erika/Data/Brucine Batch 7: no such file",
            "file:///Users/erika/Brucine%207/1r failed",
            r"ENOENT \\server\group\Brucine\ser",
            "TypeError at C:\\Users\\Erika Brucine\\Batch 7\\pdata\\1\\1r",
        ] {
            let cleaned = clean_of(text, &names);
            assert!(!cleaned.contains("Brucine") && !cleaned.contains("Batch"), "{text} -> {cleaned}");
        }
        let (random, long) = ("AbCdEf0123456789".repeat(2), "abcdefghijk1234567890");
        for text in [
            format!("key sk-ant-{random} refused"),
            format!("Authorization: Bearer {long}"),
            format!("Authorization: Bearer {}", "short"),
            format!("({random})"),
            "HENCVVUSSBDNMR-UHFFFAOYSA-N is not among them".to_owned(),
            "write to erika.muster@example.org, please".to_owned(),
        ] {
            let cleaned = clean_of(&text, &names);
            assert!(cleaned.contains("[key]"), "{text} -> {cleaned}");
            for part in [&random, long, "short", "HENCVV", "muster"] {
                assert!(!cleaned.contains(part), "{text} -> {cleaned}");
            }
        }
        for plain in [
            "Error 116 in line 12, e.g. 3.5 ppm.",
            "The search stopped: LSD ended with 255 (No solution found.)",
            "present, SHA-256 begins with 0123456789ab",
            "called `Option::unwrap()` on a `None` value",
        ] {
            let kept = clean_of(plain, &names);
            assert!(!kept.contains('['), "{plain} -> {kept}");
        }
        assert_eq!(clean_of("No such file: /a b/c d/e (os error 2)", &names), "No such file: [path] (os error 2)");
    }

    #[test]
    fn what_a_request_brought_along_is_not_repeated() {
        let given = given(&serde_json::json!({
            "command": { "cmd": "data.import", "args": { "paths": ["/home/x/meine brucin probe", r"D:\\Data\\Alkaloid"] } },
            "title": "Alkaloid from nux vomica", "status": "used", "atom": "a7", "formula": "C23H26N2O4",
        }));
        let told =
            "meine brucin probe cannot be opened, Alkaloid neither; a7 is used, C23H26N2O4 (Alkaloid from nux vomica)";
        assert_eq!(
            without(told, given.iter().map(String::as_str).collect()),
            "… cannot be opened, … neither; a7 is used, … (…)"
        );
    }

    #[test]
    fn names_in_the_paths_of_a_request_are_known() {
        let params = serde_json::json!({ "command": { "args": { "paths": ["/data/Anna/my Brucine", r"C:\x\Emetine.zip"] } },
            "why": "No path", "n": 3 });
        let found = given(&params);
        for name in ["my Brucine", "Anna", "Emetine.zip", "Emetine", "No path"] {
            assert!(found.iter().any(|f| f == name), "{name} in {found:?}");
        }
        assert!(!found.iter().any(|f| f == "data"), "{found:?}");
    }

    #[test]
    fn keys_are_left_out() {
        // Put together here, so that no text in this file looks like a key.
        let (long, short) = ("a1B2c3".repeat(6), "abcd".repeat(3));
        for text in [format!("401: sk-{}-{short}", "ant"), format!("key {long} refused"), format!("Bearer {short}")] {
            let cleaned = clean_of(&text, &[]);
            assert!(cleaned.contains("[key]") && !cleaned.contains(&short) && !cleaned.contains(&long), "{cleaned}");
        }
        for text in ["C14H18O2 cannot be read", "LSD 3.5.3, error 116"] {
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
