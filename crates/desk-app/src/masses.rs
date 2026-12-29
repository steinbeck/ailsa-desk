//! Mass spectra: the single spectra of a run, and molecular formulas for a measured mass.

use crate::app::App;
use case_engine::mass::{self, ElementRange, Ion, Mark, MassError, Query};
use desk_core::exec::Refusal;
use desk_core::model::{Id, Spectrum};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use spectro_io::formats::mzml::{Polarity, Run};
use ts_rs::TS;

/// One spectrum of a run.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Scan {
    /// Name of the version that shows it, for `spectrum.show_version`.
    pub part: String,
    #[ts(type = "number | null")]
    pub scan: Option<u64>,
    /// 1 for a survey spectrum, 2 for fragments of a selected ion.
    pub level: Option<u8>,
    pub minutes: Option<f64>,
    pub positive: Option<bool>,
    /// The ion that was fragmented.
    pub fragments_of: Option<f64>,
    /// m/z of the strongest peak and its intensity.
    pub base_peak: Option<(f64, f64)>,
    pub total: Option<f64>,
}

/// More than anybody scrolls through; the list says how many there are.
const MOST_SCANS: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Scans {
    pub scans: Vec<Scan>,
    #[ts(type = "number")]
    pub total: usize,
    pub remarks: Vec<Text>,
}

/// Table of contents of the run a mass spectrum was taken from; empty for files with a single spectrum.
pub fn scans(app: &App, state: &State, id: &Id) -> Result<Scans, Refusal> {
    let spectrum = state.get::<Spectrum>(id).ok_or_else(|| Refusal::not_found(id))?;
    let (source, finds) = app.stored_source(&spectrum.source)?;
    let is_run = finds.iter().any(|f| f.path == spectrum.path && f.format == spectro_io::Format::MzMl);
    if !is_run {
        return Ok(Scans { scans: Vec::new(), total: 0, remarks: Vec::new() });
    }
    let run = Run::open(&source, &spectrum.path).map_err(|e| crate::spectra::unreadable(spectrum, &e.message))?;
    let scans = run.spectra.iter().take(MOST_SCANS).map(|s| Scan {
        part: Run::part(s.index),
        scan: s.scan,
        level: s.ms_level,
        minutes: s.retention_s.map(|t| t / 60.0),
        positive: s.polarity.map(|p| p == Polarity::Positive),
        fragments_of: s.precursors.first().map(|p| p.mz),
        base_peak: s.base_peak,
        total: s.total_intensity,
    });
    Ok(Scans {
        scans: scans.collect(),
        total: run.spectra.len(),
        remarks: run.remarks.iter().map(|r| crate::words::said(r)).collect(),
    })
}

/// How many atoms of an element a formula may have; no `max` means as many as the mass allows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct Element {
    pub element: String,
    pub min: u32,
    pub max: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct FormulaCandidate {
    pub formula: String,
    /// Calculated mass-to-charge ratio of the ion.
    pub mz: f64,
    pub deviation_ppm: f64,
    /// Rings plus double bonds.
    pub unsaturation: f64,
    /// What is unusual about it.
    pub marks: Vec<Text>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Formulas {
    /// Smallest deviation first.
    pub candidates: Vec<FormulaCandidate>,
    #[ts(type = "number")]
    pub total: usize,
    /// Fit the mass, but no closed-shell molecule can have them.
    #[ts(type = "number")]
    pub impossible: usize,
    /// False if there were too many combinations to try them all.
    pub complete: bool,
    /// Elements the search allowed.
    pub elements: Vec<Element>,
}

fn refusal(e: &MassError) -> Refusal {
    Refusal::invalid(match e {
        MassError::Ion(ion) => text!(
            "“{}” is no ion the app understands. Write it like [M+H]+ or [2M+Na]+.",
            "„{}“ ist kein Ion, das die App versteht. Schreibweise: [M+H]+ oder [2M+Na]+.";
            ion
        ),
        other => text!("This does not work: {}.", "Das geht nicht: {}."; other),
    })
}

fn mark_text(mark: &Mark) -> Text {
    match mark {
        Mark::NoCarbon => text!("no carbon", "kein Kohlenstoff"),
        Mark::Ratio { element, value, from, to } => text!(
            "{}/C = {:.2}, usually {} to {}", "{}/C = {:.2}, üblich {} bis {}"; element, value, from, to
        ),
    }
}

/// Molecular formulas within a tolerance of a measured mass-to-charge ratio.
pub fn formulas(
    mz: f64,
    ion: &str,
    tolerance_ppm: f64,
    elements: Option<Vec<Element>>,
    most: usize,
) -> Result<Formulas, Refusal> {
    let mut query = Query::new(mz, Ion::parse(ion).map_err(|e| refusal(&e))?, tolerance_ppm);
    query.most = most.clamp(1, 1000);
    if let Some(list) = elements {
        query.elements =
            list.into_iter().map(|e| ElementRange { element: e.element, min: e.min, max: e.max }).collect();
    }
    let found = mass::formulas(&query).map_err(|e| refusal(&e))?;
    let candidates = found.candidates.iter().map(|c| FormulaCandidate {
        formula: c.formula.to_string(),
        mz: c.mz,
        deviation_ppm: c.deviation_ppm,
        unsaturation: c.unsaturation,
        marks: c.marks.iter().map(mark_text).collect(),
    });
    Ok(Formulas {
        candidates: candidates.collect(),
        total: found.total,
        impossible: found.impossible,
        complete: found.complete,
        elements: query
            .elements
            .iter()
            .map(|e| Element { element: e.element.clone(), min: e.min, max: e.max })
            .collect(),
    })
}
