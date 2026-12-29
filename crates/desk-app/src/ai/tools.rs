//! The tools of an AI: the commands it may give and questions about the case.

use super::describe;
use crate::app::App;
use crate::candidates::{self, CandidateList};
use crate::picture::{Names, PictureWish};
use crate::search::{CANDIDATES, LiveState, StoredCandidates};
use crate::{checks, insight};
use desk_ai::{Call, Nature, Png, ToolOutput, ToolSpec, Tools};
use desk_core::command::Command;
use desk_core::exec::Refusal;
use desk_core::model::{Actor, EngineRun, Id, LinkStatus, SearchOutcome, Spectrum, Wish};
use desk_core::problem_of::pose;
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use desk_render::molecule;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What somebody may do with the tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Works on the case.
    Solve,
    /// Looks at everything and records a verdict; changes nothing else.
    Review,
    /// A program from outside, admitted by the user. May do what a solver may.
    Visitor,
}

/// What a person says when an AI wants to change what they decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Yes,
    /// With their remark, if there is one.
    No(Option<String>),
    /// Nobody can be asked.
    Nobody,
}

/// Puts such a question to the person: the command, and what the core said about it.
pub type AskPerson = Arc<dyn Fn(Wish, &Call) -> Answer + Send + Sync>;

pub struct CaseTools {
    app: Arc<App>,
    actor: Actor,
    access: Access,
    ask: Option<AskPerson>,
}

/// How long the count that follows each change is waited for.
const SETTLE: Duration = Duration::from_millis(2500);

type Outcome = Result<ToolOutput, Refusal>;

struct Question {
    name: &'static str,
    text: &'static str,
    input: fn() -> Value,
    answer: fn(&CaseTools, Value, &Call) -> Outcome,
}

fn none() -> Value {
    json!({ "type": "object", "properties": {} })
}

/// Questions change nothing. The names say what is looked at.
const QUESTIONS: &[Question] = &[
    Question {
        name: "case.look",
        text: "Formula, spectra with their ids, number of peaks, atoms and correlations, settings, notes of the user, present conclusion. Start here.",
        input: none,
        answer: |t, _, _| {
            let state = t.state()?;
            let waiting = !crate::formula_file::offers(&t.app, &state)?.is_empty();
            Ok(ToolOutput::text(describe::overview(&state, waiting)))
        },
    },
    Question {
        name: "atoms.look",
        text: "The atom list with everything that is decided or open, who decided it and why; also fixed bonds, rules and fragments.",
        input: none,
        answer: |t, _, _| Ok(ToolOutput::text(describe::atoms(&*t.state()?))),
    },
    Question {
        name: "links.look",
        text: "Correlations (HSQC, HMBC, COSY) with status, peak, strength and reason. Optionally only those of one atom or with one status.",
        input: || {
            json!({ "type": "object", "properties": {
            "atom": { "type": "string", "description": "Id of an atom, such as a7." },
            "status": { "type": "string", "enum": ["used", "held", "rejected"] } } })
        },
        answer: |t, input, _| {
            #[derive(Deserialize)]
            struct P {
                atom: Option<Id>,
                status: Option<LinkStatus>,
            }
            let p: P = take(input)?;
            Ok(ToolOutput::text(describe::links(&*t.state()?, p.atom.as_ref(), p.status)))
        },
    },
    Question {
        name: "peaks.look",
        text: "Peaks of a spectrum with position, height relative to the noise and role; for 1H also integrals and multiplets, for mass and infrared spectra what a position fits, such as an ion of the formula or C=O.",
        input: || {
            json!({ "type": "object", "required": ["spectrum"], "properties": {
            "spectrum": { "type": "string", "description": "Id of a spectrum, such as s2." },
            "region": { "type": "array", "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
                "description": "Stretch in each dimension, slowest first, in the unit of the axis (ppm; cm⁻¹, nm or m/z outside NMR): 1D [[200, 160]], HMBC [[13C from, to], [1H from, to]]." },
            "min_snr": { "type": "number", "description": "Only peaks at least so many times above the noise." } } })
        },
        answer: |t, input, _| {
            #[derive(Deserialize)]
            struct P {
                spectrum: Id,
                region: Option<Vec<[f64; 2]>>,
                #[serde(default)]
                min_snr: f64,
            }
            let p: P = take(input)?;
            let state = t.state()?;
            let spectrum = state.get::<Spectrum>(&p.spectrum).ok_or_else(|| Refusal::not_found(&p.spectrum))?;
            Ok(ToolOutput::text(describe::peaks(&state, spectrum, p.region.as_deref(), p.min_snr)))
        },
    },
    Question {
        name: "spectrum.picture",
        text: "A picture of a spectrum or a section of it, with peaks, correlations and atoms marked by their ids. Look at the measurement itself before you trust a list: overlap, line shape, foot of a strong signal and noise stripes are only visible here.",
        input: picture_schema,
        answer: |t, input, _| {
            let mut wish: PictureWish = take(input)?;
            wish.names = Names::Ids;
            wish.pixels = wish.pixels.min(crate::picture::MOST_PIXELS_AI);
            let (png, words) = crate::picture::render_spectrum(&t.app, &wish)?;
            Ok(ToolOutput { text: words.en, images: vec![Png(png)], ..ToolOutput::default() })
        },
    },
    Question {
        name: "result.look",
        text: "The candidates that satisfy the entries as they are now, ranked by predicted 13C shifts, and what has to be said about this result. With `run` those of an earlier search.",
        input: || {
            json!({ "type": "object", "properties": {
            "run": { "type": "string", "description": "Id of a search, such as r2. Without it the present entries." },
            "most": { "type": "integer", "minimum": 1, "maximum": 50, "description": "Number of candidates listed, 10 without it." } } })
        },
        answer: |t, input, call| {
            #[derive(Deserialize)]
            struct P {
                run: Option<Id>,
                most: Option<usize>,
            }
            let p: P = take(input)?;
            let found = t.found(p.run.as_ref(), call)?;
            Ok(ToolOutput::text(t.report(&found, p.most.unwrap_or(10).clamp(1, 50))))
        },
    },
    Question {
        name: "candidate.look",
        text: "One candidate atom by atom: bonds, measured and predicted shifts, and a drawing.",
        input: || {
            json!({ "type": "object", "required": ["key"], "properties": {
            "key": { "type": "string", "description": "InChIKey as listed in result.look; with a space and the SMILES behind it if several share it." },
            "run": { "type": "string", "description": "Id of a search. Without it the present entries." } } })
        },
        answer: |t, input, call| {
            #[derive(Deserialize)]
            struct P {
                key: String,
                run: Option<Id>,
            }
            let p: P = take(input)?;
            let found = t.found(p.run.as_ref(), call)?;
            let candidate = candidates::find(&found.ranked.items, &p.key)?.ok_or_else(|| {
                Refusal::invalid(text!("{} is not among the candidates.", "{} ist nicht unter den Kandidaten."; p.key))
            })?;
            let words = describe::candidate(&found.state, candidate);
            let images = drawing(&found.state, candidate).into_iter().map(Png).collect();
            Ok(ToolOutput { text: words, images, ..ToolOutput::default() })
        },
    },
    Question {
        name: "compare.look",
        text: "What separates two or three candidates: the correlations that span a different number of bonds in them, those first that some can explain and others cannot. Held ones count as well: one that fits only one of the candidates is an argument. Look at its cross-peak before you rely on it.",
        input: || {
            json!({ "type": "object", "required": ["keys"], "properties": {
            "keys": { "type": "array", "items": { "type": "string" }, "minItems": 2, "maxItems": 3, "description": "InChIKeys as listed in result.look; with a space and the SMILES behind it if several share one." } } })
        },
        answer: |t, input, call| {
            #[derive(Deserialize)]
            struct P {
                keys: Vec<String>,
            }
            let p: P = take(input)?;
            let found = t.found(None, call)?;
            let candidate = |key: &String| {
                candidates::find(&found.ranked.items, key)?.ok_or_else(|| {
                    Refusal::invalid(
                        text!("{} is not among the candidates.", "{} ist nicht unter den Kandidaten."; key),
                    )
                })
            };
            let candidates: Vec<_> = p.keys.iter().map(candidate).collect::<Result<_, _>>()?;
            let shown: Vec<_> = candidates.iter().map(|c| crate::compare::Shown::from(*c)).collect();
            let compared = crate::compare::side_by_side(&t.app, &found.state, &shown)?;
            Ok(ToolOutput::text(describe::compared(&candidates, &compared)))
        },
    },
    Question {
        name: "common.look",
        text: "With many candidates: how many bonds all of them share, whose neighbours are open, the sizes of their rings, and which correlation not used yet would divide them best, with the number that would drop out if it is there.",
        input: none,
        answer: |t, _, call| {
            let found = t.found(None, call)?;
            let shared = crate::compare::shared(&t.app, &found.state)?;
            Ok(ToolOutput::text(describe::shared(&found.state, shared.as_ref())))
        },
    },
    Question {
        name: "what_if",
        text: "For each of the correlations named: how many structures are left if it spans two or three bonds, up to four, or is not used. Changes nothing. Use it to see what a doubtful correlation decides, never to pick the reading with the nicest number.",
        input: || {
            json!({ "type": "object", "required": ["links"], "properties": {
            "links": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 40 } } })
        },
        answer: |t, input, _| {
            #[derive(Deserialize)]
            struct P {
                links: Vec<Id>,
            }
            let p: P = take(input)?;
            let state = t.app.state()?;
            let mut out = String::from(
                "correlation: structures with 2-3 bonds / up to 4 / not used (>= means the search was not complete)\n",
            );
            for answer in insight::what_if(&t.app, &state, &p.links)? {
                let name = state
                    .get::<desk_core::model::Link>(&answer.link)
                    .map_or_else(String::new, |l| insight::name_of_link(&state, l));
                let numbers: Vec<String> = answer
                    .left
                    .iter()
                    .map(|l| format!("{}{}", if l.complete { "" } else { ">= " }, l.structures))
                    .collect();
                out.push_str(&format!("{} {name}: {}\n", answer.link, numbers.join(" / ")));
            }
            Ok(ToolOutput::text(out))
        },
    },
    Question {
        name: "why_nothing",
        text: "If no structure satisfies the entries: which of them exclude every solution. Takes up to 20 seconds.",
        input: none,
        answer: |t, _, _| {
            let blame = insight::blame(&t.app, &*t.app.state()?)?;
            if blame.fits {
                return Ok(ToolOutput::text("Something fits; there is no conflict."));
            }
            let names = |list: &[insight::Culprit]| {
                list.iter()
                    .map(|c| format!("{} {}", c.id.as_ref().map_or("", |i| i.as_str()), c.text.en))
                    .collect::<Vec<_>>()
                    .join("; ")
            };
            let mut out = String::new();
            if !blame.alone.is_empty() {
                out.push_str(&format!("Without any one of these something fits: {}\n", names(&blame.alone)));
            }
            for group in &blame.together {
                out.push_str(&format!("Without all of these together something fits: {}\n", names(group)));
            }
            if !blame.core.is_empty() {
                out.push_str(&format!("These exclude each other: {}\n", names(&blame.core)));
            }
            for pair in &blame.atoms {
                out.push_str(&format!("Something fits and every entry stays with: {}\n", names(pair)));
            }
            if blame.atoms.is_empty() {
                let which = if blame.all_atoms { "No" } else { "Not all were tried, but so far no" };
                out.push_str(&format!("{which} pair of atoms with other hydrogens or hybridisation helps.\n"));
            } else if !blame.all_atoms {
                out.push_str(
                    "Not every atom and pair of atoms was tried; there may be more of these, also simpler ones.\n",
                );
            }
            if out.is_empty() {
                out.push_str("No entry could be made out.\n");
            }
            if !blame.complete {
                out.push_str("The time was not enough for every question; there may be other causes.");
            }
            Ok(ToolOutput::text(out))
        },
    },
    Question {
        name: "rounds.look",
        text: "The searches made so far: what was added, removed or changed since the one before, how many structures dropped out or were new, and whether the first candidate stayed the same. Shows which entry did what. `rounds.restore` goes back to the entries of one of them.",
        input: none,
        answer: |t, _, _| Ok(ToolOutput::text(describe::rounds(&crate::rounds::list(&t.app)?))),
    },
    Question {
        name: "stability.look",
        text: "Whether the first candidate stays first if one or two correlations span four bonds. Shows the searches made with `search.start {long_range: 1}` and `{long_range: 2}` for the present entries; start those that are missing.",
        input: none,
        answer: |t, _, _| Ok(ToolOutput::text(describe::stability(&crate::stability::look(&t.app, &*t.app.state()?)?))),
    },
    Question {
        name: "hypothesis",
        text: "Tests a structure of your own against the entries as they are now, whether or not it is among the candidates: does it satisfy them, on which place does it stand, and if not, which entries exclude it and how many bonds each of these correlations spans in it. Also gives its deviation from the 13C shifts. Changes nothing. That a structure is excluded says that it or an entry is wrong, not which of the two.",
        input: || {
            json!({ "type": "object", "required": ["structure"], "properties": {
            "structure": { "type": "string", "description": "SMILES, with the hydrogens and charges of the formula." } } })
        },
        answer: |t, input, _| {
            #[derive(Deserialize)]
            struct P {
                structure: String,
            }
            let p: P = take(input)?;
            // With the search switched off there would be no list to look it up in.
            t.app.live.once(&t.app);
            let state = t.app.state()?;
            let idea = crate::idea::test(&t.app, &state, &crate::idea::Drawn::Text(p.structure))?;
            Ok(ToolOutput::text(describe::idea(&state, &idea)))
        },
    },
    Question {
        name: "record.look",
        text: "Steps taken so far, with who took them and why.",
        input: || {
            json!({ "type": "object", "properties": {
            "after": { "type": "integer", "description": "Only steps after this number. Without it the last 40." } } })
        },
        answer: |t, input, _| {
            #[derive(Deserialize)]
            struct P {
                after: Option<u64>,
            }
            let p: P = take(input)?;
            t.app.with_desk(|desk| {
                let journal = desk.journal();
                let after = p.after.unwrap_or_else(|| journal.last_step().saturating_sub(40));
                Ok(ToolOutput::text(describe::steps(journal.entries().iter().filter(|e| e.step > after).take(200))))
            })
        },
    },
];

/// Names of the tools that only look.
pub fn questions() -> impl Iterator<Item = &'static str> {
    QUESTIONS.iter().map(|q| q.name)
}

fn take<T: DeserializeOwned>(input: Value) -> Result<T, Refusal> {
    serde_json::from_value(input).map_err(|e| {
        Refusal::invalid(text!("The input does not fit ({}).", "Die Eingabe passt nicht ({})."; e.to_string()))
    })
}

/// Everything about a picture except what the app decides itself.
fn picture_schema() -> Value {
    let mut schema = with_definitions(&schemars::schema_for!(PictureWish).to_value(), None);
    if let Some(properties) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        for name in ["names", "black", "width", "height", "language"] {
            properties.remove(name);
        }
    }
    schema["required"] = json!(["spectrum"]);
    schema
}

/// A part of a schema with only those definitions it refers to.
fn with_definitions(whole: &Value, part: Option<&Value>) -> Value {
    let mut schema = part.unwrap_or(whole).clone();
    let Some(all) = whole.get("$defs").and_then(Value::as_object) else { return schema };
    if let Some(map) = schema.as_object_mut() {
        map.remove("$defs");
        map.remove("$schema");
        map.remove("title");
    }
    let mut needed: Map<String, Value> = Map::new();
    let mut open = vec![schema.clone()];
    while let Some(value) = open.pop() {
        match value {
            Value::Object(map) => {
                if let Some(name) = map.get("$ref").and_then(Value::as_str).and_then(|r| r.strip_prefix("#/$defs/"))
                    && !needed.contains_key(name)
                    && let Some(definition) = all.get(name)
                {
                    needed.insert(name.to_owned(), definition.clone());
                    open.push(definition.clone());
                }
                open.extend(map.into_values());
            }
            Value::Array(list) => open.extend(list),
            _ => {}
        }
    }
    if !needed.is_empty() {
        schema["$defs"] = Value::Object(needed);
    }
    schema
}

/// Input of a command: its arguments and the reason.
fn command_schema(whole: &Value, name: &str, needs_why: bool) -> Option<Value> {
    let variant = whole
        .get("oneOf")?
        .as_array()?
        .iter()
        .find(|v| v.pointer("/properties/cmd/const").and_then(Value::as_str) == Some(name))?;
    let mut schema = with_definitions(whole, Some(variant.pointer("/properties/args").unwrap_or(&json!({}))));
    schema["type"] = json!("object");
    let properties = schema.as_object_mut()?.entry("properties").or_insert_with(|| json!({}));
    if name == "search.set" {
        properties.as_object_mut()?.remove("extra_lsd");
    }
    properties["why"] = json!({
        "type": "string",
        "description": "Your reason in one or two sentences, in the language of the user. It becomes part of the record: name what you saw in the spectra."
    });
    if needs_why {
        let required = schema.as_object_mut()?.entry("required").or_insert_with(|| json!([]));
        required.as_array_mut()?.push(json!("why"));
    }
    Some(schema)
}

struct Found {
    state: Arc<State>,
    outcome: SearchOutcome,
    stored: Arc<StoredCandidates>,
    ranked: Arc<CandidateList>,
}

impl CaseTools {
    pub fn new(app: Arc<App>, actor: Actor, access: Access) -> Self {
        Self { app, actor, access, ask: None }
    }

    /// With somebody who can be asked before a decision of a person is changed.
    pub fn asking(self, ask: AskPerson) -> Self {
        Self { ask: Some(ask), ..self }
    }

    /// Which commands may be given.
    fn may(&self, name: &str) -> bool {
        match self.access {
            Access::Review => name == "review.record",
            Access::Solve | Access::Visitor => name != "review.record",
        }
    }

    /// Which questions may be asked. The record tells a reviewer how somebody arrived at the conclusion.
    fn may_ask(&self, name: &str) -> bool {
        self.access != Access::Review || name != "record.look"
    }

    /// The case as this AI may see it.
    fn state(&self) -> Result<Arc<State>, Refusal> {
        self.app.state().map(|state| self.shown(state))
    }

    fn shown(&self, state: Arc<State>) -> Arc<State> {
        if self.access == Access::Review { Arc::new(super::blind::without_reasons(&state)) } else { state }
    }

    /// The result for the present entries, waited for if the search is still going on, or that of a run.
    fn found(&self, run: Option<&Id>, call: &Call) -> Result<Found, Refusal> {
        let nothing = || {
            Refusal::invalid(text!(
                "There is no result yet: no atoms, or no search.",
                "Es gibt noch kein Ergebnis: keine Atome oder keine Suche."
            ))
        };
        if let Some(id) = run {
            let state = self.app.state()?;
            let run = state.get::<EngineRun>(id).ok_or_else(|| Refusal::not_found(id))?;
            let bytes = self.app.with_desk(|desk| Ok(desk.store().artefact(id.as_str(), CANDIDATES)?))?;
            let stored: StoredCandidates = bytes.and_then(|b| serde_json::from_slice(&b).ok()).ok_or_else(nothing)?;
            let ranked = self.ranked(id.as_str(), &stored, &state);
            return Ok(Found { outcome: run.outcome, state: self.shown(state), stored: Arc::new(stored), ranked });
        }
        crate::engines::admit(&self.actor, &pose(&*self.app.state()?))?;
        // Whoever switched off the search that follows every change still gets an answer when asking for one.
        self.app.live.once(&self.app);
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            let state = self.app.state()?;
            let posed = pose(&state);
            if posed.atoms.is_empty() {
                return Err(nothing());
            }
            if let Some(text) = posed.unlike() {
                return Err(Refusal { code: "first".into(), text });
            }
            if let Some((live, stored)) = self.app.live.now()
                && live.problem == posed.fingerprint()
                && let LiveState::Done { outcome, .. } = live.state
            {
                let ranked = self.ranked(&live.problem, &stored, &state);
                return Ok(Found { state: self.shown(state), outcome, stored, ranked });
            }
            if call.is_cancelled() || Instant::now() > end {
                return Err(nothing());
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    /// The candidates in order. Without the chemistry service there is no order, but still a result.
    fn ranked(&self, name: &str, stored: &StoredCandidates, state: &State) -> Arc<CandidateList> {
        candidates::list(&self.app, name, stored, state, checks::LOOKED_AT).unwrap_or_else(|refusal| {
            Arc::new(CandidateList {
                total: u32::try_from(stored.candidates.len()).unwrap_or(u32::MAX),
                predictor: None,
                solvent: None,
                unranked: Some(refusal.text),
                usual_mean: None,
                usual_outside: None,
                items: Vec::new(),
            })
        })
    }

    fn report(&self, found: &Found, most: usize) -> String {
        let list = checks::list(
            &self.app,
            &found.state,
            &checks::Result { outcome: found.outcome, stored: &found.stored, ranked: &found.ranked, about: None },
        );
        format!("{}\n{}", describe::result(&found.state, found.outcome, &found.ranked, most), describe::checks(&list))
    }

    /// One line about what is left after a change, if that is known soon.
    fn left(&self, call: &Call) -> Option<String> {
        if !self.app.live.is_on() {
            return None;
        }
        let end = Instant::now() + SETTLE;
        loop {
            let wanted = pose(&*self.app.state().ok()?);
            if wanted.atoms.is_empty() || wanted.by_hand.is_some() {
                return None;
            }
            if let Some(text) = wanted.unlike() {
                return Some(format!("Nothing is searched at the moment. {}", text.en));
            }
            if let Some((live, _)) = self.app.live.now()
                && live.problem == wanted.fingerprint()
                && let LiveState::Done { outcome, structures, .. } = live.state
            {
                let how = if outcome.is_complete() { "complete" } else { "INCOMPLETE, a lower bound" };
                return Some(format!("Structures that satisfy the entries now: {structures} ({how})."));
            }
            if call.is_cancelled() || Instant::now() > end {
                return Some("The search for the present entries is still going on.".into());
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    /// What was refused just now, for the person who decided it.
    fn wish(&self, command: &Command, text: &Text, why: Option<String>) -> Wish {
        let told = self.app.with_desk(|desk| {
            Ok(desk.objected().map(|refused| (refused.step, super::wish::changes(desk.state(), refused))))
        });
        let (step, (changes, more)) = match told {
            Ok(Some((step, words))) => (Some(step), words),
            _ => (None, (Vec::new(), 0)),
        };
        Wish { command: command.clone(), text: text.clone(), changes, more, why, step }
    }

    fn give(&self, name: &str, input: Value, call: &Call) -> Outcome {
        let Value::Object(mut arguments) = input else {
            return Err(Refusal::invalid(text!("The input has to be an object.", "Die Eingabe muss ein Objekt sein.")));
        };
        let why = arguments.remove("why").and_then(|w| w.as_str().map(str::to_owned));
        let whole = schemars::schema_for!(Command).to_value();
        let known = command_schema(&whole, name, false).unwrap_or_default();
        if let Some(properties) = known.get("properties").and_then(Value::as_object)
            && let Some(odd) = arguments.keys().find(|k| !properties.contains_key(*k))
        {
            let names = properties.keys().map(String::as_str).collect::<Vec<_>>().join(", ");
            return Err(Refusal::invalid(text!(
                "{} has no field “{}”. It has: {}.", "{} hat kein Feld „{}“. Es gibt: {}."; name, odd, names
            )));
        }
        let command: Command = take(json!({ "cmd": name, "args": arguments }))?;
        let mut done = self.app.run(&self.actor, command.clone(), why.clone());
        if let Err(refusal) = &done
            && refusal.code == "human_decision"
            && let Some(ask) = &self.ask
        {
            match ask(self.wish(&command, &refusal.text, why.clone()), call) {
                Answer::Yes => {
                    self.app.with_desk(|desk| {
                        desk.guard().agree(Some((self.actor.clone(), command.clone())));
                        Ok(())
                    })?;
                    done = self.app.run(&self.actor, command.clone(), why);
                    self.app.with_desk(|desk| {
                        desk.guard().agree(None);
                        Ok(())
                    })?;
                }
                Answer::No(remark) => {
                    let remark = remark.map(|r| format!(" They said: {r}")).unwrap_or_default();
                    return Ok(ToolOutput::error(format!("The user does not want this changed.{remark}")));
                }
                Answer::Nobody => {}
            }
        }
        let receipt = done?;
        let mut words = receipt.text.en.clone();
        if !receipt.created.is_empty() {
            let ids: Vec<&str> = receipt.created.iter().take(60).map(|i| i.as_str()).collect();
            words.push_str(&format!("\nNew: {}", ids.join(", ")));
        }
        if let (Command::SearchStart { .. }, Some(run)) = (&command, receipt.created.first()) {
            return self.wait_for(run, call);
        }
        if receipt.step.is_none() {
            words.push_str("\nNothing was changed.");
        } else if let Some(left) = self.left(call) {
            words.push_str(&format!("\n{left}"));
        }
        Ok(ToolOutput::text(words))
    }

    /// For an AI a search is one call that ends with the result.
    fn wait_for(&self, run: &Id, call: &Call) -> Outcome {
        let started = Instant::now();
        loop {
            // The run is done when its job is: after the outcome comes the order of the candidates.
            if !self.app.is_busy_with(run) {
                let found = self.found(Some(run), call)?;
                return Ok(ToolOutput::text(format!("Search {run}\n{}", self.report(&found, 10))));
            }
            if call.is_cancelled() {
                self.app.cancel_about(run);
                return Ok(ToolOutput::error("The search was stopped."));
            }
            call.progress(started.elapsed().as_secs_f64(), None, "searching");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// A drawing of a candidate with the names of its atoms.
fn drawing(state: &State, c: &candidates::Candidate) -> Option<Vec<u8>> {
    let atoms = c
        .atoms
        .iter()
        .map(|a| molecule::Atom {
            element: a.element.clone(),
            hydrogens: a.h,
            charge: a.charge,
            x: a.x,
            y: a.y,
            name: a.id.as_ref().and_then(|id| state.get::<desk_core::model::Atom>(id)).map(|a| a.label.clone()),
            deviation: a.deviation.map(|d| format!("{d:+.1}")),
            outside: a.outside,
            chosen: false,
        })
        .collect();
    let bonds = c.bonds.iter().map(|b| molecule::Bond { a: b.a as usize, b: b.b as usize, order: b.order }).collect();
    let drawing = molecule::draw(&molecule::Molecule {
        title: c.smiles.clone(),
        atoms,
        bonds,
        palette: desk_render::Palette::CHART,
        bond: 42.0,
    });
    desk_render::png(&drawing, 2.0).ok()
}

/// What others changed since an AI was last told, in words for it.
pub fn news(app: &App, actor: &Actor) -> Option<(String, u64)> {
    app.with_desk(|desk| {
        let news = desk.news(actor);
        let last = desk.journal().last_step();
        Ok((!news.is_empty()).then(|| (describe::steps(news), last)))
    })
    .ok()
    .flatten()
}

impl Tools for CaseTools {
    fn list(&self) -> Vec<ToolSpec> {
        let whole = schemars::schema_for!(Command).to_value();
        let questions = QUESTIONS.iter().filter(|q| self.may_ask(q.name)).map(|q| ToolSpec {
            name: q.name.into(),
            description: q.text.into(),
            input: (q.input)(),
            output: None,
            nature: Nature { read_only: true, destructive: false, idempotent: true },
        });
        let commands =
            Command::ALL.iter().filter(|(name, _, spec)| spec.ai && self.may(name)).filter_map(|(name, text, spec)| {
                let text = text.lines().map(str::trim).collect::<Vec<_>>().join(" ");
                Some(ToolSpec {
                    name: (*name).into(),
                    description: text.trim().into(),
                    input: command_schema(&whole, name, spec.why)?,
                    output: None,
                    // Everything can be taken back; nothing outside the project is touched.
                    nature: Nature { read_only: false, destructive: false, idempotent: false },
                })
            });
        questions.chain(commands).collect()
    }

    fn call(&self, name: &str, input: Value, call: &Call) -> ToolOutput {
        let result = match QUESTIONS.iter().find(|q| q.name == name && self.may_ask(name)) {
            Some(question) => (question.answer)(self, input, call),
            None if Command::ALL.iter().any(|(n, _, spec)| *n == name && spec.ai) && self.may(name) => {
                self.give(name, input, call)
            }
            None => Err(Refusal::not_allowed(text!("There is no tool {}.", "Es gibt kein Werkzeug {}."; name))),
        };
        result.unwrap_or_else(|refusal| {
            // The sentence of the core names the last step, which may contain the name of a file. Whoever runs the AI adds
            // the news to every answer.
            if refusal.code == "outdated" {
                return ToolOutput::error(
                    "Not done (outdated): the user changed the project since you last looked. Read the news, think about what follows and decide again.",
                );
            }
            // What a reader says about a file may quote it.
            if refusal.code == "not_readable" {
                return ToolOutput::error(
                    "Not done (not_readable): the data of this spectrum cannot be read. The user sees why; you can go on with the others.",
                );
            }
            ToolOutput::error(format!("Not done ({}): {}", refusal.code, refusal.text.en))
        })
    }

    /// The wish to look the compound up is recorded and answered; every other unknown name is a mistake like any other.
    fn unknown(&self, name: &str) -> Option<ToolOutput> {
        crate::lookup::asked_by_ai(&self.app, &self.actor, name).map(|refusal| ToolOutput::error(refusal.text.en))
    }
}
