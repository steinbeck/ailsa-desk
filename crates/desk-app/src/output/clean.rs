//! A copy of the project to pass on: without the transcripts of AI runs and without the titles, comments and paths that
//! spectrometers write into their files. They often name the compound, the customer or the operator.
//!
//! The measured numbers stay exactly what they were; every spectrum of the copy is read again and compared. What people
//! wrote themselves (title and remarks of the project, notes, reasons) stays as well, and so do the steps of an AI with
//! their reasons. Formats in which names cannot be removed safely are named to the user.

use super::write_whole;
use crate::app::App;
use crate::search::CANDIDATES;
use crate::spectra::FINDS;
use crate::why::{Why, because, damage as damage_of};
use desk_core::exec::Refusal;
use desk_core::journal::Entry;
use desk_core::model::{EngineRun, SourceFiles};
use desk_core::store::{Store, StoreError, sha256_hex};
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use spectro_io::source::MemorySource;
use spectro_io::{Find, Format};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
pub struct Cleaned {
    /// Files from which something was removed.
    pub files: u32,
    /// What may still name the compound or a person.
    pub remaining: Vec<Text>,
}

/// Labels of JCAMP-DX and of the parameter files of Bruker whose values are names, without spaces and signs.
const NAMING: &[&str] = &[
    "TITLE",
    "OWNER",
    "NAMES",
    "CASNAME",
    "CASREGISTRYNO",
    "MOLFORM",
    "WISWESSER",
    "BEILSTEINLAWSONNO",
    "SAMPLEDESCRIPTION",
    "SOURCEREFERENCE",
    "CROSSREFERENCE",
    "AUDITTRAIL",
    "$USERA1",
    "$USERA2",
    "$USERA3",
    "$USERA4",
    "$USERA5",
    "$SMILES",
    "$INCHI",
    "$INCHIKEY",
    "$DATAPATH",
    "$FILENAME",
    "$NAME",
    "$USER",
];

/// Parameters of Varian that hold names or free text.
const VARIAN: &[&str] = &[
    "comment",
    "samplename",
    "sample",
    "sampid",
    "file",
    "gfile",
    "studyid_",
    "operator",
    "operator_",
    "owner",
    "notebook",
    "page",
    "vnmraddr",
    "emailaddr",
    "text",
    "title",
    "explist",
    "autodir",
    "studyowner",
    "studypar",
    "go_id",
];

/// Lines with their ends, so that nothing else changes.
fn lines(content: &[u8]) -> impl Iterator<Item = &[u8]> {
    content.split_inclusive(|b| *b == b'\n')
}

fn end_of(line: &[u8]) -> &[u8] {
    let text = line.iter().rposition(|b| !matches!(b, b'\r' | b'\n')).map_or(0, |i| i + 1);
    &line[text..]
}

/// Parameter files of Bruker and JCAMP-DX files: labelled records that start with `##`.
fn labelled(content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len());
    let mut skipping = false;
    for line in lines(content) {
        if line.starts_with(b"##") {
            let label: String = line[2..]
                .iter()
                .take_while(|b| **b != b'=')
                .filter(|b| !matches!(b, b' ' | b'-' | b'/' | b'_'))
                .map(|b| b.to_ascii_uppercase() as char)
                .collect();
            skipping = NAMING.contains(&label.as_str());
            if skipping {
                let value = line.iter().position(|b| *b == b'=').map_or(line.len(), |i| i + 1);
                out.extend_from_slice(&line[..value]);
                // Strings of Bruker stand in brackets, and an empty one has to keep them.
                if line[value..].trim_ascii_start().starts_with(b"<") {
                    out.extend_from_slice(b" <>");
                }
                out.extend_from_slice(end_of(line));
                continue;
            }
        } else if line.starts_with(b"$$") {
            // Comments with a path or an address; dates and version numbers may stay.
            let names = line.iter().any(|b| matches!(b, b'/' | b'\\' | b'@'));
            out.extend_from_slice(if names { b"$$" } else { line });
            if names {
                out.extend_from_slice(end_of(line));
            }
            continue;
        } else if skipping {
            continue;
        }
        out.extend_from_slice(line);
    }
    out
}

/// `procpar`: a line that starts with a name, then the values, strings in quotation marks.
fn procpar(content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len());
    let mut values = 0usize;
    let mut head = false;
    for line in lines(content) {
        if values > 0 {
            if head {
                let count: String = line.iter().take_while(|b| b.is_ascii_digit()).map(|b| *b as char).collect();
                values = count.parse::<usize>().unwrap_or(1).clamp(1, 10_000);
                head = false;
            }
            values -= 1;
            match (line.iter().position(|b| *b == b'"'), line.iter().rposition(|b| *b == b'"')) {
                (Some(a), Some(b)) if a < b => {
                    out.extend_from_slice(&line[..=a]);
                    out.extend_from_slice(&line[b..]);
                }
                _ => out.extend_from_slice(line),
            }
            continue;
        }
        let name: Vec<u8> = line.iter().copied().take_while(|b| *b != b' ').collect();
        if line.first().is_some_and(u8::is_ascii_alphabetic) && VARIAN.iter().any(|v| v.as_bytes() == name) {
            (values, head) = (1, true);
        }
        out.extend_from_slice(line);
    }
    out
}

/// A file without names; none if nothing had to be removed.
fn without_names(path: &str, content: &[u8]) -> Option<Vec<u8>> {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let cleaned = match name.as_str() {
        "title" | "text" => Vec::new(),
        "procpar" => procpar(content),
        _ if content.trim_ascii_start().starts_with(b"##") => labelled(content),
        _ => return None,
    };
    (cleaned != content).then_some(cleaned)
}

/// New names for folders and files that a person named. Numbers and what lies inside a measurement keep their names.
fn renaming(finds: &[Find]) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    for part in finds.iter().flat_map(|f| f.path.split('/')).filter(|p| !p.is_empty()) {
        if part.chars().all(|c| c.is_ascii_digit()) || names.contains_key(part) {
            continue;
        }
        // The ending says how the file has to be read.
        let ending =
            part.rsplit_once('.').map(|(_, e)| e).filter(|e| e.len() <= 6 && e.chars().all(char::is_alphanumeric));
        let number = names.len() + 1;
        names.insert(part.to_owned(), ending.map_or(format!("data-{number}"), |e| format!("data-{number}.{e}")));
    }
    names
}

fn renamed(path: &str, names: &BTreeMap<String, String>) -> String {
    path.split('/').map(|p| names.get(p).map_or(p, String::as_str)).collect::<Vec<_>>().join("/")
}

struct Source {
    id: String,
    old_name: String,
    new_name: String,
    names: BTreeMap<String, String>,
    /// Old hash to new content, for files that were changed.
    changed: BTreeMap<String, (String, u64)>,
    finds: Vec<Find>,
}

/// Stands for the name of a file that a formula was taken from.
const NO_NAME: &str = "formula-file";

/// Applies the changes to an entity of the journal.
fn clean_entity(entity: &mut Value, sources: &[Source]) {
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    match text(entity, "type").as_str() {
        "spectrum" => {
            let source = text(entity, "source");
            let path = text(entity, "path");
            entity["title"] = Value::Null;
            if let Some(s) = sources.iter().find(|s| s.id == source) {
                entity["path"] = renamed(&path, &s.names).into();
            }
        }
        "source" => {
            let id = text(entity, "id");
            let Some(s) = sources.iter().find(|s| s.id == id) else { return };
            entity["name"] = s.new_name.clone().into();
            for file in entity.get_mut("files").and_then(Value::as_array_mut).into_iter().flatten() {
                let (path, hash) = (text(file, "path"), text(file, "sha256"));
                file["path"] = renamed(&path, &s.names).into();
                if let Some((new, bytes)) = s.changed.get(&hash) {
                    file["sha256"] = new.clone().into();
                    file["bytes"] = (*bytes).into();
                }
            }
        }
        // The file may be called like the compound.
        "sample" if !entity["formula_file"].is_null() => entity["formula_file"] = NO_NAME.into(),
        // Identifies the conversation with the service.
        "ai_run" => entity["session"] = Value::Null,
        _ => {}
    }
}

fn clean_entry(entry: &Entry, sources: &[Source]) -> Result<Entry, serde_json::Error> {
    let mut value = serde_json::to_value(entry)?;
    if entry.command.name() == "sample.formula_from_file" {
        // The sentence names the file, also where the step is undone.
        for side in entry.changes.iter().flat_map(|c| [&c.before, &c.after]).flatten() {
            if let desk_core::model::Entity::Sample(sample) = &**side
                && let (Some(old), Some(text)) = (&sample.formula_file, value.pointer_mut("/text"))
            {
                replace(text, &format!("“{old}”"), &format!("“{NO_NAME}”"));
                replace(text, &format!("„{old}“"), &format!("„{NO_NAME}“"));
            }
        }
    }
    for change in value.get_mut("changes").and_then(Value::as_array_mut).into_iter().flatten() {
        for side in ["before", "after"] {
            if let Some(entity) = change.get_mut(side).filter(|e| !e.is_null()) {
                clean_entity(entity, sources);
            }
        }
    }
    if entry.command.name() == "data.import" {
        // The command and its sentence name what was dropped.
        for s in sources {
            for place in ["/command/args/paths", "/text"] {
                if let Some(part) = value.pointer_mut(place) {
                    replace(part, &s.old_name, &s.new_name);
                }
            }
        }
    }
    serde_json::from_value(value)
}

fn replace(value: &mut Value, old: &str, new: &str) {
    match value {
        Value::String(s) if !old.is_empty() => *s = s.replace(old, new),
        Value::Array(list) => list.iter_mut().for_each(|v| replace(v, old, new)),
        Value::Object(map) => map.values_mut().for_each(|v| replace(v, old, new)),
        _ => {}
    }
}

fn failed(why: &impl Why) -> Refusal {
    Refusal {
        code: "output".into(),
        text: because("The cleaned copy was not made: {}.", "Die bereinigte Kopie wurde nicht angelegt: {}.", why),
    }
}

fn lost() -> Refusal {
    Refusal {
        code: "lost".into(),
        text: text!(
            "The cleaned copy was not made: imported files are lost because the project file was damaged. Open the originals again.",
            "Die bereinigte Kopie wurde nicht angelegt: Eingelesene Dateien sind verloren, weil die Projektdatei beschädigt war. Öffne die Originale noch einmal."
        ),
    }
}

/// The same numbers before and after, for every part of every spectrum.
fn compare(before: &MemorySource, after: &MemorySource, old: &[Find], new: &[Find]) -> Result<(), String> {
    for (a, b) in old.iter().zip(new).filter(|(a, _)| a.format != Format::NmreData) {
        let (x, y) = (spectro_io::read(before, a), spectro_io::read(after, b));
        match (x, y) {
            (Ok(x), Ok(y)) if x.axes == y.axes && same(&x.block.re, &y.block.re) => {}
            (Err(_), _) => {}
            _ => return Err(format!("{} {} no longer reads the same", b.path, b.part)),
        }
    }
    Ok(())
}

fn same(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

/// Writes the cleaned copy. An existing file of this name is replaced; the dialog has asked.
///
/// Never onto the project itself: what is left out of the copy would be gone for good.
pub fn save(app: &App, path: &Path) -> Result<Cleaned, Refusal> {
    let whole = |p: &Path| p.canonicalize().unwrap_or_else(|_| std::path::absolute(p).unwrap_or_else(|_| p.to_owned()));
    let own = app.with_desk(|desk| Ok(desk.store().path().map(Path::to_owned)))?;
    let named = app.saved().path.map(std::path::PathBuf::from);
    if [own, named].into_iter().flatten().any(|p| whole(&p) == whole(path)) {
        return Err(Refusal::invalid(text!(
            "This is the file of the project itself. Choose another name for the cleaned copy.",
            "Das ist die Datei des Projekts selbst. Bitte für die bereinigte Kopie einen anderen Namen wählen."
        )));
    }
    let folder = app.places.scratch.join(format!("clean-{}", std::process::id()));
    std::fs::create_dir_all(&folder).map_err(|e| failed(&e))?;
    let part = folder.join("copy.ailsadesk");
    let _ = std::fs::remove_file(&part);
    let made = make(app, &part).and_then(|cleaned| {
        let content = std::fs::read(&part).map_err(|e| failed(&e))?;
        write_whole(path, &content)?;
        Ok(cleaned)
    });
    let _ = std::fs::remove_dir_all(&folder);
    made
}

fn make(app: &App, path: &Path) -> Result<Cleaned, Refusal> {
    let mut cleaned = Cleaned::default();
    app.with_desk(|desk| {
        let copy = Store::create(path)?;
        let mut sources = Vec::new();
        let mut formats: BTreeSet<String> = BTreeSet::new();
        // Sources that were removed again are still in the journal, with their files.
        let mut all: BTreeMap<String, SourceFiles> = BTreeMap::new();
        for entry in desk.journal().entries() {
            for side in entry.changes.iter().flat_map(|c| [&c.before, &c.after]).flatten() {
                if let desk_core::model::Entity::Source(s) = &**side {
                    all.insert(s.id.to_string(), s.clone());
                }
            }
        }
        for (n, (id, source)) in all.iter().enumerate() {
            let old: Vec<Find> =
                desk.store().artefact(id, FINDS)?.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            // A record of an assignment is no spectrum and therefore not among the finds.
            let names = if old.is_empty() { by_file(source) } else { renaming(&old) };
            let (mut before, mut after) = (Vec::new(), Vec::new());
            let mut changed = BTreeMap::new();
            for file in &source.files {
                let content = desk.store().file(&file.sha256).map_err(|e| match e {
                    StoreError::Damaged(_) => lost(),
                    e => e.into(),
                })?;
                let new = without_names(&file.path, &content);
                cleaned.files += u32::from(new.is_some());
                let kept = new.as_ref().unwrap_or(&content);
                let hash = copy.put_file(kept)?;
                debug_assert_eq!(hash, sha256_hex(kept));
                if new.is_some() {
                    changed.insert(file.sha256.clone(), (hash, kept.len() as u64));
                }
                after.push((renamed(&file.path, &names), kept.clone()));
                before.push((file.path.clone(), content));
            }
            let mut finds = old.clone();
            for find in &mut finds {
                find.path = renamed(&find.path, &names);
                find.group = renamed(&find.group, &names);
                find.experiment.title = None;
            }
            let new_name = format!("data {}", n + 1);
            compare(
                &MemorySource::new(source.name.clone(), before),
                &MemorySource::new(new_name.clone(), after),
                &old,
                &finds,
            )
            .map_err(|e| failed(&text!("its data are not the same ({})", "ihre Daten sind nicht dieselben ({})"; e)))?;
            formats.extend(old.iter().filter_map(|f| still_named(f.format)).map(str::to_owned));
            if old.is_empty() {
                formats.insert("NMReDATA".to_owned());
            }
            sources.push(Source { id: id.clone(), old_name: source.name.clone(), new_name, names, changed, finds });
        }
        for entry in desk.journal().entries() {
            copy.append(&clean_entry(entry, &sources).map_err(|e| failed(&e))?)?;
        }
        for s in &sources {
            let finds = serde_json::to_vec(&s.finds).map_err(|e| failed(&e))?;
            copy.put_artefact(&s.id, FINDS, "application/json", &finds)?;
        }
        // Only what is known to hold no names goes along; transcripts of AI runs stay behind.
        for run in desk.state().all::<EngineRun>() {
            for name in [CANDIDATES, "input.json"] {
                if let Some(content) = desk.store().artefact(run.id.as_str(), name)? {
                    copy.put_artefact(run.id.as_str(), name, "application/json", &content)?;
                }
            }
        }
        cleaned.remaining = formats
            .iter()
            .map(|f| {
                text!(
                    "Files in the format {} keep what they contain, names included.",
                    "Dateien im Format {} behalten ihren Inhalt samt Namen."; f
                )
            })
            .collect();
        Ok(())
    })?;
    // Opened again, so that nobody passes on a file that does not open.
    let check = Store::open(path)?;
    let loaded = check.load()?;
    if let Some(damage) = loaded.damage {
        return Err(failed(&damage_of(&damage)));
    }
    Ok(cleaned)
}

/// Formats in which names stand among the numbers and are left where they are.
fn still_named(format: Format) -> Option<&'static str> {
    match format {
        Format::Bruker | Format::JcampDx | Format::Varian => None,
        Format::Jeol => Some("JEOL"),
        Format::NmrPipe => Some("NMRPipe"),
        Format::NmrMl => Some("nmrML"),
        Format::MzMl => Some("mzML"),
        _ => Some("NMReDATA"),
    }
}

fn by_file(source: &SourceFiles) -> BTreeMap<String, String> {
    let mut names = BTreeMap::new();
    for part in source.files.iter().flat_map(|f| f.path.split('/')).filter(|p| !p.is_empty()) {
        let number = names.len() + 1;
        let ending = part.rsplit_once('.').map(|(_, e)| format!(".{e}")).unwrap_or_default();
        names.entry(part.to_owned()).or_insert(format!("data-{number}{ending}"));
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    #[test]
    fn names_leave_the_parameters_and_numbers_stay() {
        let file = b"##TITLE= Norpinguisone crude\r\nsecond line\r\n##JCAMPDX= 5.0\r\n##OWNER= jane\r\n\
            $$ 2009-01-13 /opt/data/jane/nmr/norp/1/acqus\r\n$$ 2009-01-13 12:00\r\n##$USERA1= <Norp>\r\n##$TD= 65536\r\n\
            ##$PULPROG= <zg30>\r\n##END=\r\n";
        let new = text(&labelled(file));
        assert_eq!(
            new,
            "##TITLE=\r\n##JCAMPDX= 5.0\r\n##OWNER=\r\n$$\r\n$$ 2009-01-13 12:00\r\n##$USERA1= <>\r\n##$TD= 65536\r\n\
             ##$PULPROG= <zg30>\r\n##END=\r\n"
        );
    }

    #[test]
    fn varian_parameters() {
        let file =
            b"samplename 2 2 8 0 0 2 1 8195 1 64\n1 \"secret 7\" \n0 \nsw 1 1 5e5 1 2e-7 2 1 11 1 64\n1 8000\n0 \n\
            comment 2 2 8 0 0 2 1 0 1 64\n2 \"one\"\n\"two\"\n0 \nseqfil 2 2 8 0 0 2 1 0 1 64\n1 \"s2pul\" \n0 \n";
        let new = text(&procpar(file));
        assert!(!new.contains("secret") && !new.contains("one") && !new.contains("two"), "{new}");
        assert!(new.contains("1 8000") && new.contains("\"s2pul\"") && new.contains("samplename 2 2"));
        assert_eq!(new.lines().count(), text(file).lines().count());
    }

    #[test]
    fn numbers_and_endings_are_kept() {
        let names =
            BTreeMap::from([("Norp".to_owned(), "data-1".to_owned()), ("a.jdx".to_owned(), "data-2.jdx".to_owned())]);
        assert_eq!(renamed("Norp/10/pdata/1/1r", &names), "data-1/10/pdata/1/1r");
        assert_eq!(renamed("Norp/a.jdx", &names), "data-1/data-2.jdx");
    }
}
