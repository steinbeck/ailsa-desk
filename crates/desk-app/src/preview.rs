//! What other settings would make of raw data, while somebody turns the knobs. Nothing here touches the project: only
//! `spectrum.process` does, once the person is content.

use crate::app::{App, lock};
use crate::phase::phase;
use crate::spectra::{Loaded, from_dsp, to_dsp, usual_recipe};
use desk_core::exec::Refusal;
use desk_core::model::{Id, Recipe, Spectrum};
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use spectro_dsp::{Unphased, window};
use spectro_io::{Axis, Block, Dataset, Encoding2D};
use std::sync::{Arc, Mutex};
use ts_rs::TS;

/// What is wanted of the settings tried out.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "show", rename_all = "snake_case")]
pub enum Want {
    /// The whole spectrum, in the form of `spectrum.data`.
    Spectrum,
    /// Single rows (`along` 1) or columns (`along` 0) of a matrix with their phases turned.
    Traces { traces: Vec<TraceAt> },
    /// The recorded signal of a dimension before and after weighting, condensed to so many columns of the screen.
    Signal { dimension: usize, columns: usize },
}

/// A line through a matrix: along dimension 0 or 1, at a position of the other one in ppm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
pub struct TraceAt {
    #[ts(type = "number")]
    pub along: usize,
    pub at: f64,
}

/// Settings to start from.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Suggestion {
    pub recipe: Recipe,
    /// Position of the strongest signal on each axis as a fraction, where the pivot is best put.
    pub pivots: Vec<f64>,
    /// Lines through strong signals far apart in each dimension, to phase a matrix by. Empty where there is no phase.
    pub traces: Vec<TraceAt>,
    /// The indirect dimension was recorded without telling the sign of frequencies, so only the magnitude makes sense.
    pub magnitude_only: bool,
    /// Why a person should look at the phase before using it, and where it comes from if not from the lines.
    pub doubt: Option<Text>,
    pub note: Option<Text>,
}

/// Raw data on the bench and their last transform, so that turning a phase does not begin with reading a file.
#[derive(Default)]
pub struct Bench {
    raw: Mutex<Option<(String, Arc<Dataset>)>>,
    transformed: Mutex<Option<(String, Arc<Unphased>)>>,
}

impl Bench {
    pub fn clear(&self) {
        *lock(&self.raw) = None;
        *lock(&self.transformed) = None;
    }
}

/// The part of the settings that needs a new transform. How the first point counts depends on whether the phase says that
/// the signal began half a step late, see [`spectro_dsp::DimRecipe`].
fn transform_key(recipe: &Recipe) -> String {
    let dims: Vec<String> =
        recipe.dims.iter().map(|d| format!("{:?} {} {}", d.window, d.size, d.phase1.abs() > 90.0)).collect();
    dims.join(" / ")
}

fn impossible(spectrum: &Spectrum, e: &spectro_dsp::Error) -> Refusal {
    Refusal { code: "not_possible".into(), text: text!("{}: {}.", "{}: {}."; spectrum.label, e) }
}

fn find(app: &App, id: &Id) -> Result<Spectrum, Refusal> {
    app.state()?.get::<Spectrum>(id).cloned().ok_or_else(|| Refusal::not_found(id))
}

pub(crate) fn raw_of(app: &App, spectrum: &Spectrum) -> Result<(String, Arc<Dataset>), Refusal> {
    let name = format!("{} {}", spectrum.source, spectrum.path);
    let mut kept = lock(&app.bench.raw);
    if let Some((n, raw)) = kept.as_ref()
        && *n == name
    {
        return Ok((name, Arc::clone(raw)));
    }
    let raw = Arc::new(app.raw_version(spectrum)?);
    *kept = Some((name.clone(), Arc::clone(&raw)));
    Ok((name, raw))
}

fn transformed(app: &App, spectrum: &Spectrum, recipe: &Recipe) -> Result<Arc<Unphased>, Refusal> {
    let (name, raw) = raw_of(app, spectrum)?;
    let key = format!("{name} {}", transform_key(recipe));
    let mut kept = lock(&app.bench.transformed);
    if let Some((k, unphased)) = kept.as_ref()
        && *k == key
    {
        return Ok(Arc::clone(unphased));
    }
    // The old one goes first: two of them may be some hundred megabytes.
    *kept = None;
    let unphased = Arc::new(Unphased::new(&raw, &to_dsp(recipe)).map_err(|e| impossible(spectrum, &e))?);
    *kept = Some((key, Arc::clone(&unphased)));
    Ok(unphased)
}

fn referenced(spectrum: &Spectrum, mut data: Dataset) -> Dataset {
    for (axis, offset) in data.axes.iter_mut().zip(&spectrum.reference) {
        axis.first += offset;
    }
    data
}

fn floats(values: impl Iterator<Item = f64>, bytes: &mut Vec<u8>) {
    #[allow(clippy::cast_possible_truncation)] // drawing needs no more than single precision
    bytes.extend(values.flat_map(|v| (v as f32).to_le_bytes()));
}

pub fn preview(app: &App, id: &Id, recipe: &Recipe, want: &Want) -> Result<(Value, Vec<u8>), Refusal> {
    let spectrum = find(app, id)?;
    match want {
        Want::Spectrum => {
            let unphased = transformed(app, &spectrum, recipe)?;
            let data = unphased.phased(&to_dsp(recipe)).map_err(|e| impossible(&spectrum, &e))?;
            Ok(Loaded::new(referenced(&spectrum, data)).describe(id))
        }
        Want::Traces { traces } => {
            let unphased = transformed(app, &spectrum, recipe)?;
            let recipe = to_dsp(recipe);
            let mut bytes = Vec::new();
            let mut heads = Vec::new();
            for t in traces.iter().take(16) {
                let offset = |d: usize| spectrum.reference.get(d).copied().unwrap_or(0.0);
                let across = 1 - t.along.min(1);
                let trace =
                    unphased.trace(&recipe, t.along, t.at - offset(across)).map_err(|e| impossible(&spectrum, &e))?;
                let Some(axis) = trace.axes.first() else { continue };
                heads.push(json!({
                    "along": t.along, "at": t.at, "size": axis.size, "first": axis.first + offset(t.along),
                    "step": axis.step,
                }));
                floats(trace.block.re.iter().copied(), &mut bytes);
            }
            Ok((json!({ "traces": heads }), bytes))
        }
        Want::Signal { dimension, columns } => signal(app, &spectrum, recipe, *dimension, (*columns).clamp(16, 4096)),
    }
}

/// How often per second points of a dimension were taken, counting real points where the receiver took them singly.
fn rate(axis: &Axis, real: bool) -> f64 {
    let width = axis.width_hz.filter(|w| w.is_finite() && *w > 0.0).unwrap_or(1.0 / axis.step.abs().max(1e-12));
    if real { 2.0 * width } else { width }
}

fn signal(
    app: &App,
    spectrum: &Spectrum,
    recipe: &Recipe,
    dimension: usize,
    columns: usize,
) -> Result<(Value, Vec<u8>), Refusal> {
    let (_, raw) = raw_of(app, spectrum)?;
    let settings = to_dsp(recipe);
    let (Some(axis), Some(dim)) = (raw.axes.get(dimension), settings.dims.get(dimension)) else {
        return Err(Refusal::invalid(text!("There is no such dimension.", "Diese Dimension gibt es nicht.")));
    };
    let direct = dimension + 1 == raw.axes.len();
    let (values, rate, start) = if direct {
        let real = raw.block.im.is_none();
        (strongest_row(&raw), rate(axis, real), axis.group_delay.unwrap_or(0.0))
    } else {
        let unphased = transformed(app, spectrum, recipe)?;
        let strongest = unphased.landmarks(1, 1).first().and_then(|l| l.get(1).copied()).unwrap_or(0.5);
        let real = matches!(axis.encoding, Some(Encoding2D::Tppi | Encoding2D::Qsec));
        let values = interferogram(&raw, &settings, strongest).map_err(|e| impossible(spectrum, &e))?;
        (values, rate(axis, real), 0.0)
    };
    let weights = window::weights(dim.window, values.len(), rate, start);
    let weighted: Vec<f64> = values.iter().zip(&weights).map(|(v, w)| v * w).collect();
    let top = |v: &[f64]| v.iter().filter(|x| x.is_finite()).fold(0.0f64, |a, x| a.max(x.abs()));
    let (whole, most) = (top(&values).max(1e-300), top(&weighted).max(1e-300));
    let mut bytes = Vec::with_capacity(columns * 20);
    let last = values.len().saturating_sub(1) as f64;
    for (list, scale) in [(&values, whole), (&weighted, most)] {
        let shown = spectro_dsp::view::envelope(list, 0.0, last, columns);
        floats(shown.into_iter().flat_map(|e| e.unwrap_or_default().map(f64::from)).map(|v| v / scale), &mut bytes);
    }
    let heaviest = top(&weights).max(1e-300);
    let at = |c: usize| (c as f64 / (columns - 1) as f64 * last).round() as usize;
    floats((0..columns).map(|c| weights.get(at(c)).copied().unwrap_or(0.0) / heaviest), &mut bytes);
    let head = json!({
        "columns": columns, "points": values.len(), "seconds": values.len() as f64 / rate, "delay": start / rate,
    });
    Ok((head, bytes))
}

/// The recorded signal of the direct dimension; in 2D that of the row that holds most.
fn strongest_row(raw: &Dataset) -> Vec<f64> {
    let points = raw.axes.last().map_or(1, |a| a.size.max(1));
    let size = |row: &&[f64]| row.iter().filter(|v| v.is_finite()).map(|v| v * v).sum::<f64>();
    let rows = raw.block.re.chunks(points).take(64);
    rows.max_by(|a, b| size(a).total_cmp(&size(b))).map(<[f64]>::to_vec).unwrap_or_default()
}

/// How the strongest signal changes from one increment to the next: the transform along the direct dimension at one place.
fn interferogram(raw: &Dataset, recipe: &spectro_dsp::Recipe, place: f64) -> spectro_dsp::Result<Vec<f64>> {
    let [indirect, direct] = raw.axes.as_slice() else { return Err(spectro_dsp::Error::Dimensions(raw.axes.len())) };
    let paired =
        matches!(indirect.encoding, Some(Encoding2D::States | Encoding2D::StatesTppi | Encoding2D::EchoAntiecho));
    let dims = recipe.dims.get(1).cloned().unwrap_or_default();
    let dims = spectro_dsp::DimRecipe { phase0: 0.0, phase1: 0.0, magnitude: false, ..dims };
    let one = spectro_dsp::Recipe { dims: vec![dims], baseline: spectro_dsp::Baseline::None };
    let n = direct.size;
    let mut values = Vec::new();
    let mut first: Option<(f64, f64)> = None;
    for row in (0..indirect.size).step_by(if paired { 2 } else { 1 }) {
        let part = |v: &Vec<f64>| v.get(row * n..(row + 1) * n).map(<[f64]>::to_vec).unwrap_or_default();
        let line = Dataset {
            axes: vec![direct.clone()],
            block: Block { re: part(&raw.block.re), im: raw.block.im.as_ref().map(part) },
            experiment: raw.experiment.clone(),
            remarks: Vec::new(),
            x: None,
        };
        let spectrum = spectro_dsp::process(&line, &one)?;
        let size = spectrum.block.re.len();
        let k = ((place * size as f64).round() as usize).min(size.saturating_sub(1));
        let re = spectrum.block.re.get(k).copied().unwrap_or(0.0);
        let im = spectrum.block.im.as_ref().and_then(|v| v.get(k)).copied().unwrap_or(0.0);
        // seen in the phase of the first increment, so that the curve starts at its largest value
        let (a, b) = *first.get_or_insert_with(|| {
            let length = re.hypot(im).max(1e-300);
            (re / length, im / length)
        });
        values.push(re * a + im * b);
    }
    Ok(values)
}

/// Usual settings for the raw data of a spectrum, phases included; with a recipe only the phases are looked for.
pub fn suggest(app: &App, id: &Id, recipe: Option<&Recipe>) -> Result<Suggestion, Refusal> {
    let spectrum = find(app, id)?;
    let (_, raw) = raw_of(app, &spectrum)?;
    let vendor = || app.vendor_of(&spectrum);
    let (recipe, phased) = match recipe {
        None => usual_recipe(&raw, &vendor).map_err(|e| impossible(&spectrum, &e))?,
        Some(recipe) => {
            let mut recipe = to_dsp(recipe);
            let unphased = transformed(app, &spectrum, &from_dsp(&recipe))?;
            let phased = phase(&unphased, &mut recipe, &vendor);
            if let Some(e) = &phased.failure {
                return Err(impossible(&spectrum, e));
            }
            (recipe, phased)
        }
    };
    let unphased = transformed(app, &spectrum, &from_dsp(&recipe))?;
    let axes = unphased.axes();
    let place = |landmark: &[f64], d: usize| -> Option<f64> {
        let (a, f) = (axes.get(d)?, landmark.get(d)?);
        Some(a.value(f * a.size as f64) + spectrum.reference.get(d).copied().unwrap_or(0.0))
    };
    let mut traces = Vec::new();
    let magnitude_only =
        matches!(raw.axes.as_slice(), [indirect, _] if matches!(indirect.encoding, None | Some(Encoding2D::Qf)));
    if axes.len() == 2 && !magnitude_only {
        for along in [1, 0] {
            for landmark in unphased.landmarks(along, 3) {
                let Some(at) = place(&landmark, 1 - along) else { continue };
                // Two strong signals may lie on the same line; it is wanted once.
                if !traces.iter().any(|t: &TraceAt| t.along == along && t.at == at) {
                    traces.push(TraceAt { along, at });
                }
            }
        }
    }
    let pivots = unphased.landmarks(1, 1).into_iter().next().unwrap_or_else(|| vec![0.0; axes.len()]);
    // A dimension without a size of its own shows the size that was chosen for it.
    let mut recipe = from_dsp(&recipe);
    for (d, a) in recipe.dims.iter_mut().zip(axes) {
        d.size = a.size;
    }
    Ok(Suggestion { recipe, pivots, traces, magnitude_only, doubt: phased.doubt, note: phased.note })
}
