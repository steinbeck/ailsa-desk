//! What was measured, and how sure the program is about it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExperimentKind {
    Proton,
    Carbon,
    Dept45,
    Dept90,
    Dept135,
    Apt,
    /// Another 1D spectrum (31P, 19F, 15N, NOE difference, ...).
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

/// Description of a measurement as found in the file. Free text comes from the file and must be treated as data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Experiment {
    pub kind: ExperimentKind,
    /// What the kind was concluded from, for people: `pulse sequence hsqcedetgpsisp2.3`.
    pub basis: String,
    /// The sign of cross-peaks tells CH2 from CH and CH3, as far as the pulse sequence says so.
    pub edited: Option<bool>,
    /// Not every increment of the indirect dimension was recorded.
    pub non_uniform: bool,
    pub title: Option<String>,
    pub solvent: Option<String>,
    pub temperature_k: Option<f64>,
    pub pulse_sequence: Option<String>,
    /// Proton frequency of the magnet, whatever nucleus was observed (`400` for a 13C spectrum at 100.6 MHz).
    pub spectrometer_mhz: Option<f64>,
    pub scans: Option<u32>,
    pub instrument: Option<String>,
    /// ISO 8601 if the file gives a time stamp, otherwise as written in the file.
    pub date: Option<String>,
}

impl Experiment {
    pub fn unknown() -> Self {
        Self {
            kind: ExperimentKind::Unknown,
            basis: String::new(),
            edited: None,
            non_uniform: false,
            title: None,
            solvent: None,
            temperature_k: None,
            pulse_sequence: None,
            spectrometer_mhz: None,
            scans: None,
            instrument: None,
            date: None,
        }
    }
}
