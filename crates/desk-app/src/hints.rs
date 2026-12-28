//! What mass, infrared and UV spectra say about the case. Marked peaks are hints for the person and the AI; none of them
//! is used by the search.

use case_engine::formula::Formula;
use case_engine::mass::Ion;
use desk_core::model::{Id, Peak, PeakRole, Spectrum, SpectrumKind};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;
use serde::Serialize;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Hint {
    pub peak: Id,
    pub spectrum: Id,
    pub kind: SpectrumKind,
    pub at: f64,
    /// `1/cm`, `nm`, `m/z`.
    pub unit: String,
    /// What the position fits, if there is something general to say. Never more than a possibility.
    pub fits: Option<Text>,
}

/// Regions of the infrared spectrum in which bonds usually absorb, in 1/cm. Broad on purpose; taken together from the article
/// "Infrared spectroscopy correlation table" in Wikipedia (read on 2026-12-28).
const BANDS: &[(f64, f64, &str, &str)] = &[
    (3200.0, 3670.0, "O–H or N–H absorbs", "O–H oder N–H absorbiert"),
    (2190.0, 2260.0, "C≡N or C≡C absorbs", "C≡N oder C≡C absorbiert"),
    (2100.0, 2190.0, "a terminal C≡C or an isocyanide absorbs", "ein endständiges C≡C oder ein Isocyanid absorbiert"),
    (1680.0, 1820.0, "C=O absorbs", "C=O absorbiert"),
    (1600.0, 1680.0, "C=C, C=N or a conjugated C=O absorbs", "C=C, C=N oder ein konjugiertes C=O absorbiert"),
];

/// Largest deviation at which a mass is said to fit the formula.
const PPM: f64 = 10.0;

fn band(at: f64) -> Option<Text> {
    let (_, _, en, de) = BANDS.iter().find(|(from, to, _, _)| (*from..=*to).contains(&at))?;
    Some(Text::new(format!("where {en}"), format!("wo {de}")))
}

/// An ion of the molecule with this mass, the closest first.
fn ion(formula: &Formula, mz: f64) -> Option<Text> {
    let molecule = formula.mass();
    let near = Ion::COMMON.iter().filter_map(|text| {
        let calculated = Ion::parse(text).ok()?.mz(molecule);
        Some((*text, (mz - calculated) / calculated * 1e6))
    });
    let (name, by) = near.filter(|(_, by)| by.abs() <= PPM).min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
    Some(text!("{} of {}, {:+.1} ppm", "{} von {}, {:+.1} ppm"; name, formula, by))
}

/// Kinds of spectrum whose marked peaks are hints.
fn speaks(kind: SpectrumKind) -> bool {
    matches!(kind, SpectrumKind::MassSpectrum | SpectrumKind::Infrared | SpectrumKind::UvVis)
}

/// Marked peaks of all spectra that are not NMR, spectrum by spectrum.
pub fn of(state: &State) -> Vec<Hint> {
    state.all::<Spectrum>().flat_map(|s| in_spectrum(state, s)).collect()
}

pub fn in_spectrum(state: &State, spectrum: &Spectrum) -> Vec<Hint> {
    let kind = spectrum.kind;
    let mut hints = Vec::new();
    if speaks(kind) {
        let formula = Formula::parse(&state.sample().formula).ok();
        let unit = spectrum.axes.first().map(|a| a.unit.clone()).unwrap_or_default();
        let mut peaks: Vec<&Peak> = state
            .all::<Peak>()
            .filter(|p| p.spectrum == spectrum.id && matches!(p.role, PeakRole::Signal | PeakRole::Unsure))
            .collect();
        peaks.sort_by(|a, b| b.at.first().unwrap_or(&0.0).total_cmp(a.at.first().unwrap_or(&0.0)));
        for peak in peaks {
            let at = peak.at.first().copied().unwrap_or(0.0);
            let fits = match kind {
                SpectrumKind::Infrared => band(at),
                SpectrumKind::MassSpectrum => formula.as_ref().and_then(|f| ion(f, at)),
                _ => None,
            };
            let (peak, spectrum, unit) = (peak.id.clone(), spectrum.id.clone(), unit.clone());
            hints.push(Hint { peak, spectrum, kind, at, unit, fits });
        }
    }
    hints
}
