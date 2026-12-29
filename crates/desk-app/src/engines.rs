//! Which engine searches, what it can use, and an LSD input written by a person in place of the generated one.

use crate::app::App;
use crate::reasons;
use case_engine::engine::{Engine, Part, Unused};
use case_engine::formula::Formula;
use case_engine::lsd::{ByHand, ByHandError, Lsd};
use case_engine::search::Cancel;
use case_engine::surge::Surge;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, Atom, Id, UnusedPart};
use desk_core::problem_of::{Posed, pose};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};

use std::path::{Path, PathBuf};
use std::time::Duration;
use ts_rs::TS;

/// Longest time the isomers of a formula are counted while somebody waits.
const COUNTING: Duration = Duration::from_secs(8);

/// Name for people and version of an engine.
pub fn title(engine: &str) -> (&'static str, &'static str) {
    if engine == "surge" { ("Surge", "2.0") } else { ("LSD", "3.5.3") }
}

pub fn version(engine: &str) -> &'static str {
    title(engine).1
}

pub fn missing(engine: &str) -> Refusal {
    let name = title(engine).0;
    Refusal { code: "missing".into(), text: text!("{name} is not installed.", "{name} ist nicht installiert.") }
}

fn place<'a>(app: &'a App, engine: &str) -> Option<&'a PathBuf> {
    if engine == "surge" { app.places.surge.as_ref() } else { app.places.lsd.as_ref() }
}

fn at(engine: &str, program: &Path) -> Box<dyn Engine> {
    if engine == "surge" { Box::new(Surge::new(program)) } else { Box::new(Lsd::new(program)) }
}

/// The engine that searches what is posed; for a text written by hand, one that runs exactly this text.
pub fn chosen(app: &App, posed: &Posed) -> Result<Box<dyn Engine>, Refusal> {
    if posed.by_hand.is_some() {
        return Ok(Box::new(by_hand(app, posed)?));
    }
    Ok(at(&posed.engine, place(app, &posed.engine).ok_or_else(|| missing(&posed.engine))?))
}

pub fn by_hand(app: &App, posed: &Posed) -> Result<ByHand, Refusal> {
    let program = place(app, "lsd").ok_or_else(|| missing("lsd"))?;
    let text = posed.by_hand.as_deref().unwrap_or_default();
    // The text may name the definitions that belong to the generated input it was made from.
    let files = generated(posed, None).map(|i| i.files).unwrap_or_default();
    ByHand::new(program, text, files).map_err(|e| Refusal::invalid(problem_of_text(&e)))
}

pub fn problem_of_text(problem: &ByHandError) -> Text {
    match problem {
        ByHandError::NoAtoms => {
            text!("The LSD input has no MULT command.", "Die LSD-Eingabe enthält keinen MULT-Befehl.")
        }
        ByHandError::Numbers => text!(
            "The MULT commands of the LSD input have to number the atoms 1, 2, 3 … without a gap; otherwise the structures cannot be read back.",
            "Die MULT-Befehle der LSD-Eingabe müssen die Atome lückenlos mit 1, 2, 3 … nummerieren; sonst lassen sich die Strukturen nicht einlesen."
        ),
        ByHandError::Element(symbol) => text!(
            "The app cannot show structures with the atom “{}” of the LSD input.",
            "Strukturen mit dem Atom „{}“ aus der LSD-Eingabe kann die App nicht zeigen."; symbol
        ),
        ByHandError::Mult(command) => text!(
            "“{}” is not a complete MULT command: number, element, hybridisation (1 to 3), hydrogens.",
            "„{}“ ist kein vollständiger MULT-Befehl: Nummer, Element, Hybridisierung (1 bis 3), Wasserstoffe."; command
        ),
        ByHandError::WritesElsewhere(path) => text!(
            "COUF would make LSD overwrite the file “{}”. Give a plain file name or leave the command out.",
            "COUF würde LSD die Datei „{}“ überschreiben lassen. Gib einen einfachen Dateinamen an oder lass den Befehl weg.";
            path
        ),
        ByHandError::OtherComputer(path) => text!(
            "“{}” lies on another computer. Copy the file to this one first.",
            "„{}“ liegt auf einem anderen Rechner. Kopiere die Datei zuerst auf diesen."; path
        ),
    }
}

/// The atoms of the project a run with a text by hand can be compared with: same number, same element.
pub fn atoms_of_text(state: &State, posed: &Posed, engine: &ByHand) -> Vec<Id> {
    let same = |i: usize, element: &str| {
        posed.atoms.get(i).filter(|id| state.get::<Atom>(id).is_some_and(|a| a.element == element)).cloned()
    };
    let atoms = engine.problem().atoms.iter().enumerate();
    atoms.map(|(i, a)| same(i, &a.element).unwrap_or_else(|| Id(format!("#{}", i + 1)))).collect()
}

/// What the engine would be given for one of the combinations of open alternatives, without needing the program.
pub fn generated(posed: &Posed, combination: Option<usize>) -> Result<case_engine::engine::Input, Text> {
    let engine = at(&posed.engine, Path::new(""));
    if !engine.abilities().assigns_atoms {
        let open = case_engine::problem::Assignment { hydrogens: vec![], hybrid: vec![] };
        let (readings, _) = posed.problem.readings();
        let one = readings.get(combination.unwrap_or(0)).map_or(&[][..], |r| &r.valences);
        return engine.input(&posed.problem.with_valences(one), &open, 0).map_err(|e| reasons::unable(&e));
    }
    let place = combination.unwrap_or(0);
    let list = posed.problem.combinations(place + 1).list;
    let one = list.get(place).ok_or_else(|| {
        text!(
            "Hydrogens, hybridisation and correlations leave no way to join these atoms.",
            "Wasserstoffe, Hybridisierung und Korrelationen lassen keinen Weg, diese Atome zu verbinden."
        )
    })?;
    let input = engine.input(&posed.problem.with_valences(&one.valences), &one.assignment, posed.max_solutions);
    input.map_err(|e| reasons::unable(&e))
}

/// A person's text stands in for everything the project says, which an AI could not know from what it is shown.
pub fn admit(actor: &Actor, posed: &Posed) -> Result<(), Refusal> {
    if posed.by_hand.is_some() && matches!(actor, Actor::Ai { .. }) {
        return Err(Refusal::not_allowed(text!(
            "A person has replaced the LSD input by a text of their own; a search would not follow the entries. Only they can run it or return to the generated input.",
            "Ein Mensch hat die LSD-Eingabe durch einen eigenen Text ersetzt; eine Suche folgte nicht den Einträgen. Nur er kann sie starten oder zur erzeugten Eingabe zurückkehren."
        )));
    }
    Ok(())
}

/// The name of an enum value in the protocol.
fn word(value: impl Serialize) -> String {
    serde_json::to_value(value).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
}

pub fn unused(parts: &[Unused]) -> Vec<UnusedPart> {
    let entries = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    parts.iter().map(|u| UnusedPart { part: word(u.part), entries: entries(u.ids.len()), checked: u.checked }).collect()
}

/// An engine as the interface offers it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct EngineInfo {
    /// `lsd` or `surge`, as in `search.set`.
    pub key: String,
    pub name: String,
    pub version: String,
    pub installed: bool,
    /// Parts of a problem it can use: `links`, `bonds`, `forbidden_rings` ...
    pub uses: Vec<String>,
    /// It says which atom of a structure is which signal.
    pub assigns_atoms: bool,
    /// What the project says now and this engine would leave aside.
    pub unused: Vec<UnusedPart>,
    /// Why it cannot work on this project at all.
    pub refuses: Option<Text>,
}

pub fn list(app: &App, state: &State) -> Vec<EngineInfo> {
    let posed = pose(state);
    ["lsd", "surge"]
        .into_iter()
        .map(|key| {
            let abilities = at(key, Path::new("")).abilities();
            let (name, version) = title(key);
            let with = Posed { engine: key.into(), by_hand: None, ..posed.clone() };
            EngineInfo {
                key: key.into(),
                name: name.into(),
                version: version.into(),
                installed: place(app, key).is_some(),
                uses: Part::ALL.iter().filter(|p| abilities.uses.contains(p)).map(word).collect(),
                assigns_atoms: abilities.assigns_atoms,
                unused: unused(&abilities.unused(&with.problem)),
                refuses: (!with.atoms.is_empty()).then(|| generated(&with, None).err()).flatten(),
            }
        })
        .collect()
}

/// Number of isomers of the formula alone, double bonds in different places counted separately as in published tables.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Isomers {
    pub formula: String,
    #[ts(type = "number | null")]
    pub count: Option<u64>,
    /// Without a number: why.
    pub problem: Option<Text>,
}

pub fn isomers(app: &App, state: &State) -> Result<Isomers, Refusal> {
    let formula = state.sample().formula;
    let program = place(app, "surge").ok_or_else(|| missing("surge"))?;
    let parsed = Formula::parse(&formula).map_err(|_| {
        Refusal::invalid(text!("Enter the molecular formula first.", "Gib zuerst die Summenformel ein."))
    })?;
    let counted = Surge::new(program).count(&parsed, COUNTING, &Cancel::default());
    let seconds = COUNTING.as_secs();
    let problem = counted.as_ref().err().map(|end| match end {
        case_engine::engine::End::TimeLimit => text!(
            "Too many to count in {} seconds.", "Zu viele, um sie in {} Sekunden zu zählen."; seconds
        ),
        other => text!("Not counted: {:?}.", "Nicht gezählt: {:?}."; other),
    });
    Ok(Isomers { formula, count: counted.ok(), problem })
}
