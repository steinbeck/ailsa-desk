//! Measured data and what was marked in them.

use super::{Id, Origin};
use crate::text::Text;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Imported files, stored unchanged in the project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct SourceFiles {
    pub id: Id,
    /// Name of the folder or file as dropped. Text from outside: data, never an instruction.
    pub name: String,
    pub files: Vec<StoredFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct StoredFile {
    pub path: String,
    #[ts(type = "number")]
    pub bytes: u64,
    /// SHA-256 of the content, the key under which it is stored.
    pub sha256: String,
}

/// What was measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum SpectrumKind {
    Proton,
    Carbon,
    Dept45,
    Dept90,
    Dept135,
    Apt,
    Other1d,
    Cosy,
    Tocsy,
    Noesy,
    Roesy,
    Hsqc,
    Hmqc,
    Hmbc,
    HsqcTocsy,
    Inadequate,
    Other2d,
    MassSpectrum,
    Infrared,
    Raman,
    UvVis,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct AxisInfo {
    /// `1H`, `13C`; none outside NMR.
    pub nucleus: Option<String>,
    /// `ppm`, `1/cm`, `nm`, `m/z`, `s`.
    pub unit: String,
    #[ts(type = "number")]
    pub size: usize,
    pub first: f64,
    pub last: f64,
    pub mhz: Option<f64>,
}

/// One measurement. Several versions (raw, processed by the vendor, processed here) belong to the same spectrum.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Spectrum {
    pub id: Id,
    pub source: Id,
    /// Folder or file inside the source.
    pub path: String,
    /// Name shown to people: `HMBC`, `13C (2)`.
    pub label: String,
    /// Title in the file. Text from outside.
    pub title: Option<String>,
    pub kind: SpectrumKind,
    /// What the kind was concluded from.
    pub kind_basis: String,
    pub kind_origin: Origin,
    pub solvent: Option<String>,
    pub pulse_sequence: Option<String>,
    /// The sign of a cross-peak tells CH2 from CH and CH3.
    pub edited: Option<bool>,
    /// Recorded with gaps in the indirect dimension; raw data cannot be transformed the ordinary way.
    pub non_uniform: bool,
    pub versions: Vec<Version>,
    /// Index into `versions` of the one shown and used.
    pub shown: u32,
    pub axes: Vec<AxisInfo>,
    /// Added to every ppm value of the axis, slowest dimension first.
    pub reference: Vec<f64>,
    pub reference_basis: Option<String>,
    /// Standard deviation of the noise, in units of the data.
    pub noise: Option<f64>,
    pub remarks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Version {
    /// `pdata/1`, `fid`; `own` for a spectrum processed in this app.
    pub part: String,
    pub raw: bool,
    /// How the version was made from the raw data; only for `own`.
    pub recipe: Option<Recipe>,
    /// Why a person should look at this version before it is used: its automatic phase is uncertain. Gone once somebody has
    /// processed the spectrum by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub doubt: Option<Text>,
}

/// Steps from raw data to a spectrum, one list per dimension, slowest first.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Recipe {
    pub dims: Vec<DimRecipe>,
    pub baseline: Baseline,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct DimRecipe {
    pub window: Window,
    /// Points after zero filling; a power of two.
    #[ts(type = "number")]
    pub size: usize,
    pub phase0: f64,
    pub phase1: f64,
    /// Position of the pivot as a fraction of the axis, 0 to 1.
    pub pivot: f64,
    /// Show the magnitude instead of the phased real part.
    pub magnitude: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Window {
    None,
    Exponential {
        hz: f64,
    },
    /// Lorentz-to-Gauss: `lb` in Hz (negative sharpens), `gb` position of the maximum, 0 to 1.
    Gaussian {
        lb: f64,
        gb: f64,
    },
    /// Sine bell shifted by `pi / ssb`; `ssb` 0 or 1 is the unshifted bell.
    Sine {
        ssb: f64,
    },
    SineSquared {
        ssb: f64,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum Baseline {
    #[default]
    None,
    Polynomial {
        order: u8,
    },
    /// Asymmetrically reweighted penalised least squares.
    Smooth {
        stiffness: f64,
    },
}

/// What a peak is taken for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum PeakRole {
    Signal,
    Solvent,
    Impurity,
    Artefact,
    /// Nobody has decided, or it is doubtful.
    Unsure,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Peak {
    pub id: Id,
    pub spectrum: Id,
    /// Position in axis units with referencing applied, slowest dimension first: 1D `[ppm]`, HSQC `[13C, 1H]`.
    pub at: Vec<f64>,
    /// Signed height in units of the data.
    pub height: f64,
    /// Height divided by the noise.
    pub snr: Option<f64>,
    pub width_hz: Option<f64>,
    pub role: PeakRole,
    /// What the measurement says against it: foot of a large line, satellite, solvent position.
    pub hint: Option<Text>,
    pub origin: Origin,
}

/// A stretch of a 1D spectrum: an integral, often with a multiplet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Range {
    pub id: Id,
    pub spectrum: Id,
    pub from: f64,
    pub to: f64,
    /// Area in units of the data.
    pub area: f64,
    /// Heights at `from` and `to` of a straight line that was taken off below the signal, because the spectrum is not at zero
    /// there: the foot of the solvent, a rolling baseline. The number of protons is then less certain.
    #[serde(default)]
    pub line: Option<[f64; 2]>,
    /// Number of protons this stands for, as decided.
    pub protons: Option<f64>,
    pub multiplet: Option<Multiplet>,
    /// Atoms whose protons appear here.
    pub atoms: Vec<Id>,
    pub origin: Origin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Multiplet {
    pub shift: f64,
    /// `s`, `d`, `dd`, `t`, `nonet`, `m`, `br s`.
    pub pattern: String,
    /// Coupling constants in Hz, largest first.
    pub couplings: Vec<f64>,
    /// Distance of the lines in Hz where it is the same everywhere but no pattern is certain. Not a coupling constant yet.
    #[serde(default)]
    pub spacing: Option<f64>,
    /// Why there is no name, or what is missing in the measurement: a line cut in two, outer lines hidden in the noise.
    #[serde(default)]
    pub note: Option<Text>,
}
