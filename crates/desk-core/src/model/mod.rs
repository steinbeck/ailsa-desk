//! The content of a project: entities with short ids.
//!
//! Every entity says where it came from ([`Origin`]). Entities are only changed through transactions, see
//! [`crate::journal`].

mod evidence;
pub mod named;
mod problem;
mod run;
mod spectra;

pub use evidence::*;
pub use problem::*;
pub use run::*;
pub use spectra::*;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// Short, readable, never reused within a project: `s3` a spectrum, `p41` a peak, `a7` an atom.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, TS)]
#[serde(transparent)]
pub struct Id(pub String);

impl Id {
    pub fn new(kind: Kind, number: u64) -> Self {
        Self(format!("{}{number}", kind.prefix()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Letters and number apart: `("a", 12)`.
    pub fn split(&self) -> (&str, u64) {
        let cut = self.0.find(|c: char| c.is_ascii_digit()).unwrap_or(self.0.len());
        let (letters, digits) = self.0.split_at(cut);
        (letters, digits.parse().unwrap_or(0))
    }
}

/// `a2` comes before `a10`.
impl Ord for Id {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.split().cmp(&other.split()).then_with(|| self.0.cmp(&other.0))
    }
}

impl PartialOrd for Id {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for Id {
    fn from(s: &str) -> Self {
        Self(s.to_owned())
    }
}

/// Who acts. The same commands are open to all of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "who", rename_all = "snake_case")]
pub enum Actor {
    Human,
    /// An AI run of this project (`ai1`), or a client connected from outside (`mcp:<client name>`).
    Ai {
        run: String,
        model: String,
    },
    /// The app itself: the outcome of a job, an upgrade of the file.
    App,
}

impl Actor {
    /// The same person or run. A run may go on with another model.
    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Ai { run: a, .. }, Self::Ai { run: b, .. }) => a == b,
            _ => self == other,
        }
    }
}

/// Where a value comes from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum Origin {
    /// Read from a file.
    Measured,
    /// Result of a named routine; `with` describes its settings for people.
    Computed {
        by: String,
        with: String,
    },
    Human,
    Ai {
        run: String,
        model: String,
    },
    /// Taken over from another program's record.
    Imported {
        by: String,
    },
}

impl Origin {
    pub fn of(actor: &Actor) -> Self {
        match actor {
            Actor::Human => Self::Human,
            Actor::Ai { run, model } => Self::Ai { run: run.clone(), model: model.clone() },
            Actor::App => Self::Computed { by: "app".into(), with: String::new() },
        }
    }

    pub fn computed(by: &str, with: impl Into<String>) -> Self {
        Self::Computed { by: by.to_owned(), with: with.into() }
    }

    pub fn is_from_ai(&self) -> bool {
        matches!(self, Self::Ai { .. })
    }

    /// A person or an AI decided this, as opposed to a file or a routine.
    pub fn is_decision(&self) -> bool {
        matches!(self, Self::Human | Self::Ai { .. })
    }
}

macro_rules! entities {
    ($( $(#[$doc:meta])* $variant:ident($type:ty) = $prefix:literal ),+ $(,)?) => {
        /// Anything a project contains.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
        #[serde(tag = "type", rename_all = "snake_case")]
        #[allow(clippy::large_enum_variant)] // an atom is the largest, and a project has thousands of entities at most
        pub enum Entity { $( $(#[$doc])* $variant($type) ),+ }

        /// The kinds of [`Entity`].
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
        #[serde(rename_all = "snake_case")]
        pub enum Kind { $( $variant ),+ }

        impl Kind {
            /// First letters of the ids of this kind.
            pub fn prefix(self) -> &'static str { match self { $( Self::$variant => $prefix ),+ } }
            pub const ALL: &[Self] = &[ $( Self::$variant ),+ ];
        }

        impl Entity {
            pub fn id(&self) -> &Id { match self { $( Self::$variant(e) => &e.id ),+ } }
            pub fn kind(&self) -> Kind { match self { $( Self::$variant(_) => Kind::$variant ),+ } }
        }

        $(
            impl From<$type> for Entity { fn from(e: $type) -> Self { Self::$variant(e) } }
            impl Stored for $type {
                const KIND: Kind = Kind::$variant;
                fn of(entity: &Entity) -> Option<&Self> {
                    match entity { Entity::$variant(e) => Some(e), _ => None }
                }
            }
        )+
    };
}

/// Implemented by every entity type, so that the state can be asked for "all atoms".
pub trait Stored: Sized + Clone + Into<Entity> {
    const KIND: Kind;
    fn of(entity: &Entity) -> Option<&Self>;
}

entities! {
    /// Title and remarks of the project; there is exactly one, `project`.
    Project(Project) = "project",
    /// The substance; there is exactly one, `sample`.
    Sample(Sample) = "sample",
    Source(SourceFiles) = "src",
    Spectrum(Spectrum) = "s",
    Peak(Peak) = "p",
    Range(Range) = "i",
    Atom(Atom) = "a",
    Link(Link) = "l",
    Bond(Bond) = "b",
    Rule(NeighbourRule) = "n",
    Fragment(Fragment) = "f",
    /// Settings of the search; there is exactly one, `search`.
    Search(SearchSettings) = "search",
    Run(EngineRun) = "r",
    Ranking(Ranking) = "k",
    Judgement(Judgement) = "j",
    Outcome(Conclusion) = "o",
    Review(Review) = "v",
    Note(Note) = "t",
    AiRun(AiRun) = "ai",
    /// Agreement to send data of this project to a service.
    Consent(Consent) = "c",
    /// A look into the database of known compounds.
    Lookup(Lookup) = "q",
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Project {
    pub id: Id,
    pub title: String,
    pub remarks: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Sample {
    pub id: Id,
    /// Molecular formula in Hill order, `C10H14O`; empty while unknown.
    pub formula: String,
    pub formula_origin: Option<Origin>,
    /// Name of the file the formula is from, if it was not typed. Whether the app or a person took it, `formula_origin` says.
    #[serde(default)]
    pub formula_file: Option<String>,
    /// Formulas of files that a person turned down: `f1#0` is the first one the import `f1` found.
    #[serde(default)]
    pub formulas_declined: Vec<String>,
    pub charge: i8,
    /// Solvent as written by the user or the data, `CDCl3`.
    pub solvent: Option<String>,
    /// Who said so. What a person or an AI said counts more than what the files of the spectra say; projects written before
    /// this field existed have none.
    #[serde(default)]
    pub solvent_origin: Option<Origin>,
    /// Exact mass measured by HRMS with its ion, if known: `[M+H]+ 151.1117`.
    pub exact_mass: Option<ExactMass>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct ExactMass {
    pub mz: f64,
    pub ion: String,
    pub tolerance_ppm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Note {
    pub id: Id,
    /// What the note is about; none for a note on the whole project.
    pub about: Option<Id>,
    pub text: String,
    pub origin: Origin,
}
