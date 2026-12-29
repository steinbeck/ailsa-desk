//! The automatic phase as the app uses it, with a second opinion where it is uncertain.
//!
//! `spectro-dsp` finds a phase and tells how sure it is. If it is not, the phase stored by the vendor's software takes its place,
//! provided it suits the lines about as well. If there is none, the version of the spectrum carries the doubt, and a person is asked to look.
//! Where both signs are expected and nothing tells which way is up, as in an APT, the vendor's spectrum decides.

use desk_core::text;
use desk_core::text::{Text, ppm};
use spectro_dsp::{Recipe, Unphased, autophase};
use spectro_io::formats::bruker;
use spectro_io::source::Source;
use spectro_io::{Axis, Dataset, Domain, ExperimentKind, Find};

/// How much worse than the automatic phase that of the vendor may suit the lines and still be believed. A quarter turn makes a
/// difference of about 0.4.
const SLACK: f64 = 0.06;

/// Degrees a strong line may be away from the vendor's phase without a word: the limit of `docs/dev/tolerances.md`.
const LIMIT: f64 = 5.0;

/// What the vendor's software made of the same measurement.
#[derive(Default)]
pub struct Vendor {
    phases: Option<Vec<[f64; 2]>>,
    picture: Option<Dataset>,
}

impl Vendor {
    /// `raw` is the measurement, `finds` everything found with it.
    pub fn of(source: &dyn Source, finds: &[Find], raw: &Find) -> Self {
        // the software of the nineties stored phases without saying that it used them
        let settings = bruker::processing(source, raw);
        let phases: Vec<[f64; 2]> = settings
            .iter()
            .filter(|p| p.ph_mod.is_none_or(|m| m == 1))
            .filter_map(|p| Some([p.phc0?, p.phc1?]))
            .collect();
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

/// Phases a spectrum. `vendor` tells what the vendor's software made of it.
pub fn phase(unphased: &Unphased, recipe: &mut Recipe, vendor: &dyn Fn() -> Vendor) -> Outcome {
    let found = autophase::find(unphased, recipe);
    let doubtful = found.as_ref().map_or(true, autophase::AutoPhase::is_doubtful);
    if let Ok(found) = &found {
        found.apply(recipe);
    }
    let both_signs = matches!(unphased.experiment().kind, ExperimentKind::Apt | ExperimentKind::Dept135)
        || (unphased.experiment().kind == ExperimentKind::Hsqc && unphased.experiment().edited == Some(true));
    let undecided = both_signs && found.as_ref().is_ok_and(|f| f.sign == autophase::SignBasis::Unsure);
    let theirs = vendor();
    // A phase that looks certain may still miss single lines. Where another one is known, both can be compared.
    let differs = furthest(recipe, unphased.axes(), &theirs).filter(|(away, _)| !doubtful && *away > LIMIT);
    let differs = differs.map(|(away, at)| {
        let place = at.iter().map(|v| ppm(*v)).collect::<Vec<_>>().join("/");
        text!(
            "At the signal at {} this phase is {:.0}° away from that of the vendor's spectrum. Please look at it.",
            "Beim Signal bei {} weicht diese Phase um {:.0}° von der im Spektrum des Herstellers ab. Bitte ansehen."; place, away
        )
    });
    if !doubtful && !undecided {
        return Outcome { doubt: differs, ..Outcome::default() };
    }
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
            Outcome { doubt: differs, ..Outcome::default() }
        }
        Some(_) => Outcome { doubt: differs, ..Outcome::default() },
        None => Outcome {
            doubt: Some(text!(
                "The spectrum may be upside down: nothing tells which lines belong up. Please look at it.",
                "Das Spektrum kann auf dem Kopf stehen: Nichts sagt, welche Linien nach oben gehören. Bitte ansehen."
            )),
            ..Outcome::default()
        },
    }
}

/// Whether phases from elsewhere can be believed: they have to suit the lines wherever these ask clearly for one phase. In a dimension
/// where they do not, every phase looks alike and only the vendor can tell.
fn suits(unphased: &Unphased, recipe: &Recipe, own: Option<&autophase::AutoPhase>, phases: &[[f64; 2]]) -> bool {
    match (autophase::misfit(unphased, recipe, phases), own) {
        (Ok(theirs), Some(own)) => {
            theirs.iter().zip(&own.dims).all(|(t, o)| o.contrast < autophase::CLEAR || *t <= o.misfit + SLACK)
        }
        // without lines to go by it can only be believed
        (Err(_), None) => phases.len() == recipe.dims.len(),
        _ => false,
    }
}

/// Where the recipe's phase is furthest from that of the vendor, of the strongest signals of the vendor's spectrum: degrees and
/// place. A half turn is no difference; which way is up is another question. None if there is nothing to compare.
fn furthest(recipe: &Recipe, axes: &[Axis], vendor: &Vendor) -> Option<(f64, Vec<f64>)> {
    let (phases, picture) = (vendor.phases.as_ref()?, vendor.picture.as_ref()?);
    if phases.len() != recipe.dims.len() || axes.len() != phases.len() {
        return None;
    }
    // Each phase acts on its own dimension: a turn too far in one does not make up for one in the other, so nothing is added up.
    let away = |at: &[f64]| -> f64 {
        let dims = recipe.dims.iter().zip(phases).zip(axes).zip(at);
        let each = dims.filter(|(((d, _), _), _)| !d.magnitude).map(|(((d, [p0, p1]), axis), ppm)| {
            let x = axis.index(*ppm) / axis.size.max(1) as f64;
            let turn = d.phase0 + d.phase1 * (x - d.pivot) - p0 - p1 * x;
            ((turn + 90.0).rem_euclid(180.0) - 90.0).abs()
        });
        each.fold(0.0, f64::max)
    };
    let places = strongest(picture, 5).into_iter().map(|(at, _)| (away(&at), at));
    places.max_by(|a, b| a.0.total_cmp(&b.0))
}

/// Half the room a signal takes.
fn width(axis: &Axis) -> f64 {
    if axis.nucleus.as_deref() == Some("1H") { 0.03 } else { 0.4 }
}

/// How far apart two signals have to be to count as two. The indirect dimension is measured with few points, and the side lobes of a
/// tall signal reach far there.
fn apart(axes: &[Axis]) -> Vec<f64> {
    let indirect = |i: usize| i + 1 < axes.len();
    axes.iter().enumerate().map(|(i, a)| width(a) * if indirect(i) { 6.0 } else { 2.0 }).collect()
}

fn columns(d: &Dataset) -> usize {
    d.axes.last().map_or(1, |a| a.size.max(1))
}

/// Shifts and height of the strongest separate signals, highest first, none below a fiftieth of the highest.
fn strongest(d: &Dataset, most: usize) -> Vec<(Vec<f64>, f64)> {
    let mut places: Vec<(usize, f64)> = d.block.re.iter().copied().enumerate().collect();
    let count = places.len().min(4000);
    if count == 0 {
        return Vec::new();
    }
    places.select_nth_unstable_by(count - 1, |a, b| b.1.abs().total_cmp(&a.1.abs()));
    places.truncate(count);
    places.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    let least = places.first().map_or(0.0, |p| 0.02 * p.1.abs());
    let apart = apart(&d.axes);
    let mut found: Vec<(Vec<f64>, f64)> = Vec::new();
    for (k, value) in places.into_iter().filter(|p| p.1.abs() >= least) {
        let index = if d.axes.len() == 2 { vec![k / columns(d), k % columns(d)] } else { vec![k] };
        let at: Vec<f64> = index.iter().zip(&d.axes).map(|(i, a)| a.value(*i as f64)).collect();
        let near = |t: &(Vec<f64>, f64)| t.0.iter().zip(&at).zip(&apart).all(|((a, b), gap)| (a - b).abs() < *gap);
        if !found.iter().any(near) {
            found.push((at, value));
        }
        if found.len() == most {
            break;
        }
    }
    found
}

/// Sum over the strongest places of the vendor's spectrum: positive if ours points the same way there. None if the two do not cover
/// each other.
fn agreement(own: &Dataset, theirs: &Dataset) -> Option<f64> {
    let highest = |values: &[f64]| values.iter().fold(0.0f64, |m, v| if v.abs() > m.abs() { *v } else { m });
    let mut sum = 0.0;
    for (at, value) in strongest(theirs, 12) {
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
    }
    (sum != 0.0).then_some(sum)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use spectro_dsp::DimRecipe;
    use spectro_io::data::{Block, Unit};
    use spectro_io::experiment::Experiment;

    fn axis(nucleus: &str) -> Axis {
        Axis {
            size: 16,
            domain: Domain::Frequency,
            unit: Unit::Ppm,
            first: if nucleus == "1H" { 8.0 } else { 160.0 },
            step: if nucleus == "1H" { -0.5 } else { -10.0 },
            nucleus: Some(nucleus.into()),
            reference_mhz: None,
            width_hz: None,
            centre_ppm: None,
            group_delay: None,
            encoding: None,
            sampling: None,
        }
    }

    #[test]
    fn errors_of_two_dimensions_do_not_make_up_for_each_other() {
        let axes = vec![axis("13C"), axis("1H")];
        let mut re = vec![0.0; 256];
        re[5 * 16 + 4] = 1.0;
        let picture = Dataset {
            axes: axes.clone(),
            block: Block::real(re),
            experiment: Experiment::unknown(),
            remarks: Vec::new(),
            x: None,
            vertical: None,
        };
        let vendor = Vendor { phases: Some(vec![[0.0, 0.0]; 2]), picture: Some(picture) };
        let dim = |phase0: f64| DimRecipe { phase0, ..DimRecipe::default() };
        let away = |a: f64, b: f64| {
            let recipe = Recipe { dims: vec![dim(a), dim(b)], ..Recipe::default() };
            furthest(&recipe, &axes, &vendor).unwrap()
        };
        let (most, at) = away(9.0, -9.0);
        assert!((most - 9.0).abs() < 1e-9 && at == [110.0, 6.0], "{most} {at:?}");
        // turned over is another question
        assert!(away(181.0, -2.0).0 < 2.1);
    }
}
