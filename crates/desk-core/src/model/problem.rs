//! What is supposed about the molecule: atoms, links between them, and rules.

use super::{Id, Origin};
use crate::text::Text;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Number of double bonds an atom takes part in, as LSD counts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "lowercase")]
pub enum Hybrid {
    Sp,
    Sp2,
    Sp3,
}

/// A value that may still be open between named alternatives.
///
/// One entry means decided. The order carries no preference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Choice<T> {
    pub allowed: Vec<T>,
    /// Why these and no others: `points down in DEPT-135, like CH2`.
    pub basis: Text,
    pub origin: Origin,
}

impl<T: Copy + PartialEq> Choice<T> {
    pub fn one(value: T, basis: Text, origin: Origin) -> Self {
        Self { allowed: vec![value], basis, origin }
    }

    pub fn decided(&self) -> Option<T> {
        match self.allowed.as_slice() {
            [one] => Some(*one),
            _ => None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.allowed.len() > 1
    }
}

/// Projects from before the question could stay open hold a plain number.
fn number_or_choice<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<Choice<u8>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        Number(u8),
        Choice(Choice<u8>),
    }
    Ok(Option::<Either>::deserialize(from)?.map(|either| match either {
        Either::Number(n) => Choice::one(n, Text::default(), Origin::computed("earlier version", "")),
        Either::Choice(choice) => choice,
    }))
}

/// A non-hydrogen atom of the molecule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Atom {
    pub id: Id,
    /// Element symbol, `C`, `N`, `Cl`.
    pub element: String,
    /// Name shown to people: `C7`, `O2`, `C7'` for the second of two equivalent atoms.
    pub label: String,
    /// Measured shift of the atom itself in ppm.
    pub shift: Option<f64>,
    /// The peak the shift was taken from.
    pub peak: Option<Id>,
    /// Shifts of the attached protons in ppm; two for a CH2 with inequivalent protons.
    pub proton_shifts: Vec<f64>,
    pub hydrogens: Choice<u8>,
    pub hybrid: Choice<Hybrid>,
    pub charge: i8,
    /// Number of bonds: 2 for sulfur, 4 in a sulfoxide, 6 in a sulfone; 3 for nitrogen, 5 in a nitro group or an N-oxide; 3 or 5
    /// for phosphorus. More than one leaves the question open. `None`: the usual number, and nobody has said so.
    #[serde(default, deserialize_with = "number_or_choice")]
    pub valence: Option<Choice<u8>>,
    /// Atoms with the same value here are equivalent by symmetry and share their signal.
    pub equivalent: Option<String>,
    /// The label was given by somebody, such as the position in the literature, and stays when atoms are numbered anew.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub named: bool,
    pub origin: Origin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// Carbon and its own proton.
    OneBond,
    /// Atom and a proton two or three bonds away.
    Hmbc,
    /// Two protons on neighbouring atoms.
    Cosy,
}

impl LinkKind {
    /// Bonds between the coupled nuclei in an ordinary correlation of this kind.
    pub fn usual_reach(self) -> [u8; 2] {
        match self {
            Self::OneBond => [1, 1],
            Self::Hmbc => [2, 3],
            Self::Cosy => [3, 3],
        }
    }
}

/// Whether a link takes part in the search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum LinkStatus {
    /// Every candidate has to satisfy it.
    Used,
    /// Believed or doubted, but not imposed; checked against the finished candidates.
    Held,
    /// Not a correlation: artefact, noise, one-bond leak.
    Rejected,
}

/// A correlation between two atoms, taken from a cross-peak or stated by hand.
///
/// More than one atom on a side means "one of these".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Link {
    pub id: Id,
    pub kind: LinkKind,
    pub peak: Option<Id>,
    /// HMBC and one-bond: the atom observed in the indirect dimension. COSY: the atom carrying the first proton.
    pub a: Vec<Id>,
    /// The atom carrying the (second) proton.
    pub b: Vec<Id>,
    pub status: LinkStatus,
    /// Bonds between the coupled nuclei if they are others than the usual `[2, 3]` for HMBC and `[3, 3]` for COSY. The usual
    /// ones are never written here: "an ordinary correlation" is no promise that it cannot be a long one.
    pub reach: Option<[u8; 2]>,
    /// Why the status is what it is.
    pub basis: Text,
    /// What was measured, while `basis` is a reason somebody gave: a reason does not make the measurement untrue. Empty as long
    /// as `basis` says it itself.
    #[serde(default, skip_serializing_if = "Text::is_empty")]
    #[ts(as = "Option<Text>", optional)]
    pub measured: Text,
    pub origin: Origin,
}

/// A bond known in advance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Bond {
    pub id: Id,
    pub a: Id,
    pub b: Id,
    pub basis: Text,
    pub origin: Origin,
}

/// Which atoms count as neighbours in a rule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "among", rename_all = "snake_case")]
pub enum AtomSet {
    Atoms {
        ids: Vec<Id>,
    },
    Element {
        symbol: String,
    },
    Hybrid {
        value: Hybrid,
    },
    /// Carbon atoms with this number of hydrogens.
    CarbonWithHydrogens {
        count: u8,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum Count {
    Exactly,
    AtLeast,
    AtMost,
}

/// "Each of these atoms has exactly/at least/at most n neighbours among ...".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct NeighbourRule {
    pub id: Id,
    pub atoms: Vec<Id>,
    pub count: Count,
    pub n: u8,
    pub of: AtomSet,
    pub basis: Text,
    pub origin: Origin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum FragmentUse {
    Required,
    Forbidden,
    /// Drawn, but not imposed.
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Fragment {
    pub id: Id,
    pub name: String,
    pub mode: FragmentUse,
    pub atoms: Vec<FragmentAtom>,
    pub bonds: Vec<FragmentBond>,
    pub basis: Text,
    pub origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct FragmentAtom {
    /// Element symbol, or `*` for any.
    pub element: String,
    /// Empty: any.
    pub hybrid: Vec<Hybrid>,
    /// Allowed numbers of attached hydrogens; empty: any.
    pub hydrogens: Vec<u8>,
    /// The atom of the problem this one is, if known.
    pub is: Option<Id>,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct FragmentBond {
    pub a: u32,
    pub b: u32,
    /// 1, 2, 3; 4: part of an aromatic ring; 0: any.
    pub order: u8,
}

/// How to search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct SearchSettings {
    pub id: Id,
    /// `lsd` or `surge`.
    pub engine: String,
    pub time_limit_s: u32,
    pub max_solutions: u32,
    /// How many used links may span more bonds than their reach.
    pub long_range: u8,
    /// Ring sizes no candidate may contain.
    pub forbidden_rings: Vec<u8>,
    /// Refuse double bonds at bridgeheads.
    pub bredt: bool,
    /// Most combinations of open alternatives searched in one run.
    pub max_combinations: u32,
    /// Lines added to the LSD input unchanged.
    pub extra_lsd: String,
    /// A complete LSD input written by hand; used instead of the generated one while present.
    pub manual_lsd: Option<String>,
}

impl SearchSettings {
    pub const ID: &str = "search";
}

impl Default for SearchSettings {
    fn default() -> Self {
        Self {
            id: Self::ID.into(),
            engine: "lsd".into(),
            time_limit_s: 60,
            max_solutions: 20_000,
            long_range: 0,
            // An assumption like any other: made visibly by whoever makes it, never by default.
            forbidden_rings: Vec::new(),
            bredt: true,
            max_combinations: 1000,
            extra_lsd: String::new(),
            manual_lsd: None,
        }
    }
}
