//! The automatic phase as the app uses it, with a second opinion where it is uncertain.
//!
//! `spectro-dsp` finds a phase and tells how sure it is. If it is not, the phase stored by the vendor's software takes its place,
//! provided it suits the lines about as well. If there is none, the version of the spectrum carries the doubt, and a person is asked to look.
//! Where both signs are expected and nothing tells which way is up, as in an APT, the vendor's spectrum decides.

use desk_core::text;
use desk_core::text::Text;
use spectro_dsp::{Recipe, Unphased, autophase};
use spectro_io::formats::bruker;
use spectro_io::source::Source;
use spectro_io::{Axis, Dataset, Domain, ExperimentKind, Find};

/// How much worse than the automatic phase that of the vendor may suit the lines and still be believed. A quarter turn makes a
/// difference of about 0.4.
const SLACK: f64 = 0.06;

/// What the vendor's software made of the same measurement.
#[derive(Default)]
pub struct Vendor {
    phases: Option<Vec<[f64; 2]>>,
    picture: Option<Dataset>,
}

impl Vendor {
    /// `raw` is the measurement, `finds` everything found with it.
    pub fn of(source: &dyn Source, finds: &[Find], raw: &Find) -> Self {
        let settings = bruker::processing(source, raw);
        let phases: Vec<[f64; 2]> =
            settings.iter().filter(|p| p.ph_mod == Some(1)).filter_map(|p| Some([p.phc0?, p.phc1?])).collect();
        // settings nobody has touched are all zero
        let used = phases.len() == settings.len() && phases.iter().flatten().any(|p| *p != 0.0);
        let same = |f: &&Find| f.path == raw.path && f.domain == Domain::Frequency && f.dimensions == raw.dimensions;
        let picture = finds.iter().find(same).and_then(|f| spectro_io::read(source, f).ok());
        Self { phases: used.then_some(phases), picture }
    }
}

/// What came of it, besides the phases in the recipe.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    /// Why a person should look.
    pub doubt: Option<Text>,
    /// Where the phase comes from, if not from the lines.
    pub note: Option<Text>,
    /// No phase at all was found, neither here nor in the files.
    pub failure: Option<spectro_dsp::Error>,
}

/// Phases a spectrum. `vendor` is asked only if the lines leave something open.
pub fn phase(unphased: &Unphased, recipe: &mut Recipe, vendor: &dyn Fn() -> Vendor) -> Outcome {
    let found = autophase::find(unphased, recipe);
    let doubtful = found.as_ref().map_or(true, autophase::AutoPhase::is_doubtful);
    if let Ok(found) = &found {
        found.apply(recipe);
    }
    let both_signs = matches!(unphased.experiment().kind, ExperimentKind::Apt | ExperimentKind::Dept135)
        || (unphased.experiment().kind == ExperimentKind::Hsqc && unphased.experiment().edited == Some(true));
    let undecided = both_signs && found.as_ref().is_ok_and(|f| f.sign == autophase::SignBasis::Unsure);
    if !doubtful && !undecided {
        return Outcome::default();
    }
    let theirs = vendor();
    if doubtful {
        if let Some(phases) = theirs.phases.filter(|p| suits(unphased, recipe, found.as_ref().ok(), p)) {
            for (d, [phase0, phase1]) in recipe.dims.iter_mut().zip(phases) {
                (d.phase0, d.phase1, d.pivot) = (phase0, phase1, 0.0);
            }
            let note = text!(
                "the automatic phase was uncertain, so that of the vendor's spectrum was taken",
                "die automatische Phase war unsicher, deshalb gilt die aus dem Spektrum des Herstellers"
            );
            return Outcome { note: Some(note), ..Outcome::default() };
        }
        let doubt = if found.is_ok() {
            text!(
                "This phase is uncertain: none was found that suits all lines. Please look at it.",
                "Diese Phase ist unsicher: Keine passt zu allen Linien. Bitte ansehen."
            )
        } else {
            text!(
                "Not phased: hardly anything stands out from the noise. Please look at it.",
                "Nicht phasiert: Kaum etwas ragt aus dem Rauschen. Bitte ansehen."
            )
        };
        return Outcome { doubt: Some(doubt), note: None, failure: found.err() };
    }
    let same_way = theirs.picture.and_then(|p| agreement(&unphased.phased(recipe).ok()?, &p));
    match same_way {
        Some(sum) if sum < 0.0 => {
            if let Some(d) = recipe.dims.iter_mut().rev().find(|d| !d.magnitude) {
                d.phase0 = (d.phase0 + 360.0).rem_euclid(360.0) - 180.0;
            }
            Outcome::default()
        }
        Some(_) => Outcome::default(),
        None => Outcome {
            doubt: Some(text!(
                "The spectrum may be upside down: nothing tells which lines belong up. Please look at it.",
                "Das Spektrum kann auf dem Kopf stehen: Nichts sagt, welche Linien nach oben gehören. Bitte ansehen."
            )),
            ..Outcome::default()
        },
    }
}

fn suits(unphased: &Unphased, recipe: &Recipe, own: Option<&autophase::AutoPhase>, phases: &[[f64; 2]]) -> bool {
    match (autophase::misfit(unphased, recipe, phases), own) {
        (Ok(theirs), Some(own)) => theirs.iter().zip(&own.dims).all(|(t, o)| *t <= o.misfit + SLACK),
        // without lines to go by it can only be believed
        (Err(_), None) => phases.len() == recipe.dims.len(),
        _ => false,
    }
}

/// Sum over the strongest places of the vendor's spectrum: positive if ours points the same way there. None if the two do not cover
/// each other.
fn agreement(own: &Dataset, theirs: &Dataset) -> Option<f64> {
    let width = |a: &Axis| if a.nucleus.as_deref() == Some("1H") { 0.03 } else { 0.4 };
    let columns = |d: &Dataset| d.axes.last().map_or(1, |a| a.size.max(1));
    let highest = |values: &[f64]| values.iter().fold(0.0f64, |m, v| if v.abs() > m.abs() { *v } else { m });
    let mut places: Vec<(usize, f64)> = theirs.block.re.iter().copied().enumerate().collect();
    let count = places.len().min(4000);
    if count == 0 {
        return None;
    }
    places.select_nth_unstable_by(count - 1, |a, b| b.1.abs().total_cmp(&a.1.abs()));
    places.truncate(count);
    places.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    let (mut sum, mut taken): (f64, Vec<Vec<f64>>) = (0.0, Vec::new());
    for (k, value) in places {
        let index = if theirs.axes.len() == 2 { vec![k / columns(theirs), k % columns(theirs)] } else { vec![k] };
        let at: Vec<f64> = index.iter().zip(&theirs.axes).map(|(i, a)| a.value(*i as f64)).collect();
        let near = |t: &Vec<f64>| t.iter().zip(&at).zip(&theirs.axes).all(|((a, b), x)| (a - b).abs() < 2.0 * width(x));
        if taken.iter().any(near) {
            continue;
        }
        let ranges: Option<Vec<(usize, usize)>> = at
            .iter()
            .zip(&own.axes)
            .map(|(ppm, a)| {
                let (one, other) = (a.index(ppm - width(a)), a.index(ppm + width(a)));
                let (from, to) = (one.min(other).max(0.0), one.max(other).min(a.size as f64 - 1.0));
                (from <= to).then_some((from.floor() as usize, to.ceil() as usize))
            })
            .collect();
        let here = match ranges.as_deref() {
            Some([(a, b)]) => own.block.re.get(*a..=*b).map(highest),
            Some([(a, b), (c, d)]) => {
                let row = |i: usize| own.block.re.get(i * columns(own) + c..=i * columns(own) + d).map(highest);
                Some(highest(&(*a..=*b).filter_map(row).collect::<Vec<f64>>()))
            }
            _ => None,
        };
        // each place has one vote, or one tall line would decide
        sum += here.map_or(0.0, |v| (v * value).signum());
        taken.push(at);
        if taken.len() == 12 {
            break;
        }
    }
    (sum != 0.0).then_some(sum)
}
