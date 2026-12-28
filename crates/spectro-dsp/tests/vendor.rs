//! Comparison with the spectra the spectrometer software left beside the raw data, and with an evaluation by hand.
//!
//! Needs the test data (see `testdata/README.md`) below `$AILSA_DESK_TESTDATA`; what is missing is skipped with a note. The
//! limits are those of `docs/dev/tolerances.md`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde::Deserialize;
use spectro_dsp::cross_peaks::{CrossHint, CrossOptions, Guide, Known, Side, guided, guided_pairs};
use spectro_dsp::peaks::{Hint, PeakOptions, pick};
use spectro_dsp::{Baseline, DimRecipe, Recipe, Unphased, Window, autophase, process, resolution};
use spectro_io::{Dataset, Domain};
use std::path::PathBuf;

fn folder(id: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os("AILSA_DESK_TESTDATA")?);
    [root.join(id), root.join("full").join(id)].into_iter().find(|p| p.is_dir())
}

/// Raw data and the vendor's spectrum of one experiment.
fn load(id: &str, experiment: &str) -> Option<(Dataset, Dataset)> {
    let Some(folder) = folder(id) else {
        eprintln!("skipped: no test data {id}");
        return None;
    };
    let source = spectro_io::source::open(&folder.join(experiment)).unwrap();
    let scan = spectro_io::scan(source.as_ref());
    let read = |domain: Domain| {
        let find = scan.finds.iter().find(|f| f.domain == domain)?;
        Some(spectro_io::read(source.as_ref(), find).unwrap_or_else(|e| panic!("{id}/{experiment}: {e}")))
    };
    let both = read(Domain::Time).zip(read(Domain::Frequency));
    if both.is_none() {
        eprintln!("skipped: {id}/{experiment} is not complete, or there is no reader yet");
    }
    both
}

fn em(hz: f64, size: usize) -> DimRecipe {
    DimRecipe { window: Window::Exponential { hz }, size, ..DimRecipe::default() }
}

fn bell(squared: bool, ssb: f64, size: usize, magnitude: bool) -> DimRecipe {
    let window = if squared { Window::SineSquared { ssb } } else { Window::Sine { ssb } };
    DimRecipe { window, size, magnitude, ..DimRecipe::default() }
}

/// The same with the signal continued by linear prediction, as the vendor did.
fn predicted(to: usize, dim: DimRecipe) -> DimRecipe {
    DimRecipe { predict: Some(to), ..dim }
}

/// Position in ppm and height of the maximum of `d` nearest to a position, no further away than `reach`.
fn nearest_1d(d: &Dataset, ppm: f64, reach: f64) -> Option<(f64, f64)> {
    let axis = &d.axes[0];
    let v = &d.block.re;
    let mut best: Option<(f64, f64)> = None;
    for i in 1..v.len() - 1 {
        let x = axis.value(i as f64);
        if (x - ppm).abs() > reach || v[i].abs() < v[i - 1].abs() || v[i].abs() < v[i + 1].abs() {
            continue;
        }
        let q = v[i - 1] - 2.0 * v[i] + v[i + 1];
        let o = if q == 0.0 { 0.0 } else { 0.5 * (v[i - 1] - v[i + 1]) / q };
        let at = axis.value(i as f64 + o);
        if best.is_none_or(|b| (at - ppm).abs() < (b.0 - ppm).abs()) {
            best = Some((at, v[i]));
        }
    }
    best
}

/// Experiments with the window and size the vendor's spectrum was made with.
fn one_dimensional() -> Vec<(&'static str, &'static str, DimRecipe)> {
    vec![
        ("porella-07", "1", em(0.0, 16384)),
        ("porella-07", "2", em(2.0, 32768)),
        ("porella-07", "3", em(2.0, 32768)),
        ("bruker-caffeine-drx700", "1", em(0.3, 16384)),
        ("bruker-caffeine-drx700", "2", em(2.0, 131072)),
        ("bruker-ibuprofen-xwinnmr", "1", em(0.1, 65536)),
        ("bruker-ibuprofen-xwinnmr", "2", em(1.0, 65536)),
        ("bruker-ibuprofen-xwinnmr", "3", em(1.0, 32768)),
        ("bruker-chromene-amx500", "2", em(0.6, 65536)),
        ("bruker-nus-isoflavone", "70", em(0.3, 65536)),
        ("bruker-quinoxaline", "70", em(0.1, 131072)),
    ]
}

#[test]
fn lines_of_1d_spectra() {
    for (id, experiment, dim) in one_dimensional() {
        let Some((raw, vendor)) = load(id, experiment) else { continue };
        let name = format!("{id}/{experiment}");
        let mut recipe = Recipe { dims: vec![dim], baseline: Baseline::Polynomial { order: 5 } };
        let spectrum = Unphased::new(&raw, &recipe).unwrap();
        let phases = autophase::find(&spectrum, &recipe).unwrap();
        phases.apply(&mut recipe);
        let own = spectrum.phased(&recipe).unwrap();
        assert!((own.axes[0].first - vendor.axes[0].first).abs() <= 0.5 * vendor.axes[0].step.abs(), "{name}: axis");

        let proton = own.axes[0].nucleus.as_deref() == Some("1H");
        let tolerance = if proton { 0.002f64 } else { 0.02 }.max(vendor.axes[0].step.abs());
        let mut lines = pick(&vendor, &PeakOptions { min_snr: 20.0, ..PeakOptions::default() }).unwrap();
        lines.retain(|p| p.hints.is_empty());
        lines.sort_by(|a, b| b.height.abs().total_cmp(&a.height.abs()));
        let highest = lines[0].height.abs();
        lines.retain(|p| p.height.abs() > 0.05 * highest);
        lines.truncate(20);
        let mut ratios = Vec::new();
        for line in &lines {
            let (at, height) = nearest_1d(&own, line.position, 5.0 * tolerance)
                .unwrap_or_else(|| panic!("{name}: no line near {:.3}", line.position));
            assert!((at - line.position).abs() <= tolerance, "{name}: {at:.4} instead of {:.4}", line.position);
            ratios.push(height / line.height);
        }
        // a common factor is free; so is the sign where both occur
        let mut sorted = ratios.clone();
        sorted.sort_by(f64::total_cmp);
        let middle = sorted[sorted.len() / 2];
        for (r, line) in ratios.iter().zip(&lines) {
            assert!(
                (r / middle - 1.0).abs() < 0.10,
                "{name}: height at {:.3} off by {:.3}: {ratios:?}",
                line.position,
                r / middle
            );
        }
        eprintln!("{name}: {} lines agree", lines.len());
    }
}

/// Lines of the strongest cross-peaks of a matrix, the highest of each first.
fn strongest(d: &Dataset, min_snr: f64, count: usize) -> Vec<Vec<[f64; 2]>> {
    let options = CrossOptions { min_snr, limit: count, ..CrossOptions::default() };
    let found = spectro_dsp::cross_peaks::pick(d, &options).unwrap();
    found.peaks.into_iter().map(|p| p.lines.iter().map(|l| l.at).collect()).collect()
}

#[test]
fn cross_peaks_of_2d_spectra() {
    let cases: Vec<(&str, &str, [DimRecipe; 2], bool)> = vec![
        // QF: COSY and HMBC
        ("porella-07", "4", [predicted(256, bell(false, 0.0, 1024, true)), bell(false, 0.0, 1024, true)], false),
        ("porella-07", "6", [predicted(256, bell(false, 0.0, 1024, true)), bell(false, 0.0, 2048, true)], false),
        ("bruker-ibuprofen-xwinnmr", "6", [bell(false, 0.0, 512, true), bell(false, 0.0, 512, true)], false),
        ("bruker-ibuprofen-xwinnmr", "7", [bell(false, 0.0, 512, true), bell(false, 0.0, 512, true)], false),
        ("bruker-nus-isoflavone", "72", [bell(false, 0.0, 1024, true), bell(false, 0.0, 1024, true)], false),
        // echo/antiecho: HSQC, HMQC
        ("porella-07", "5", [predicted(256, bell(true, 2.0, 1024, false)), bell(true, 2.0, 1024, false)], true),
        ("bruker-caffeine-drx700", "4", [bell(true, 2.0, 1024, false), em(3.0, 1024)], true),
        ("bruker-caffeine-drx700", "6", [bell(true, 2.0, 1024, false), em(3.0, 1024)], true),
        // States-TPPI: NOESY, first point half a step late
        ("bruker-caffeine-drx700", "3", [bell(true, 2.0, 256, false), em(3.0, 1024)], true),
        // TPPI in F1, sequential points in F2: HMQC of 1994
        ("bruker-chromene-amx500", "5", [bell(false, 2.0, 512, false), bell(false, 2.0, 1024, false)], true),
    ];
    for (id, experiment, dims, phased) in cases {
        let Some((raw, vendor)) = load(id, experiment) else { continue };
        let name = format!("{id}/{experiment}");
        let mut recipe = Recipe { dims: dims.to_vec(), ..Recipe::default() };
        if phased {
            let spectrum = Unphased::new(&raw, &recipe).unwrap();
            autophase::find(&spectrum, &recipe).unwrap().apply(&mut recipe);
        }
        let own = process(&raw, &recipe).unwrap();
        // one measured point in each dimension
        let measured: Vec<f64> = resolution::measured(&raw).unwrap().iter().map(|r| r.ppm.unwrap()).collect();
        // Two peaks closer than the measurement resolves cannot be compared.
        let all = strongest(&vendor, 20.0, 40);
        let apart = |a: &[f64; 2], b: &[f64; 2]| {
            a == b || (a[0] - b[0]).abs() > 1.5 * measured[0] || (a[1] - b[1]).abs() > 3.0 * measured[1]
        };
        let wanted: Vec<_> = all
            .iter()
            .enumerate()
            .filter(|(k, l)| all.iter().enumerate().all(|(m, o)| m == *k || o.iter().all(|b| apart(&l[0], b))))
            .map(|l| l.1)
            .take(8)
            .collect();
        let found = strongest(&own, 8.0, 200);
        assert!(!wanted.is_empty(), "{name}");
        for [p1, p2] in wanted.iter().map(|lines| lines[0]) {
            let near = found
                .iter()
                .flatten()
                .any(|f| (f[0] - p1).abs() <= measured[0] && (f[1] - p2).abs() <= measured[1].max(0.004));
            assert!(near, "{name}: nothing near {p1:.2}/{p2:.3} within {measured:?}");
        }
        eprintln!("{name}: {} cross-peaks agree", wanted.len());
    }
}

#[derive(Deserialize)]
struct ByHand {
    carbons: Vec<f64>,
    protons: Vec<Extent>,
    one_bond: Vec<(usize, usize)>,
    /// 13C, 1H, signal-to-noise ratio read by hand.
    correlations: Vec<(f64, f64, f64)>,
    /// Pairs of protons seen in the COSY, weak long-range couplings included.
    cosy: Vec<(f64, f64)>,
    /// Carbon, position of the flaw, proton it belongs to.
    satellites: Vec<(f64, f64, f64)>,
    peaks_13c: Vec<f64>,
}

#[derive(Deserialize)]
struct Extent {
    ppm: f64,
    half_width: f64,
}

fn by_hand() -> ByHand {
    serde_json::from_str(include_str!("data/porella-07.json")).unwrap()
}

#[test]
fn an_hmbc_evaluated_by_hand() {
    let Some((raw, vendor)) = load("porella-07", "6") else { return };
    let reference = by_hand();
    let plain = [bell(false, 0.0, 1024, true), bell(false, 0.0, 2048, true)];
    let continued = [predicted(256, plain[0].clone()), plain[1].clone()];
    let own = |dims: &[DimRecipe]| process(&raw, &Recipe { dims: dims.to_vec(), ..Recipe::default() }).unwrap();
    let measured = resolution::measured(&raw).unwrap();
    let guide = Guide {
        f1: reference.carbons.iter().map(|c| Known::line(*c)).collect(),
        f2: reference.protons.iter().map(|h| Known::multiplet(h.ppm, h.half_width)).collect(),
        one_bond: reference.one_bond.clone(),
    };
    let resolution = Some([measured[0].ppm.unwrap(), measured[1].ppm.unwrap()]);
    let options = CrossOptions { resolution, ..CrossOptions::default() };
    for (name, matrix) in [("plain", &own(&plain)), ("predicted", &own(&continued)), ("vendor", &vendor)] {
        let found = guided(matrix, &guide, &options).unwrap();
        let crossing = |f1: usize, f2: usize| (guide.f1[f1].ppm, guide.f2[f2].ppm);
        let mut unused = found.proposals.len();
        for (c, h, snr) in &reference.correlations {
            // two protons lie at 2.66 ppm; either crossing is right
            let hits = found.proposals.iter().filter(|p| {
                let (a, b) = crossing(p.f1, p.f2);
                a == *c && (b - h).abs() < 0.02
            });
            let hits: Vec<_> = hits.collect();
            assert!(!hits.is_empty(), "{name}: {c}/{h} (S/N {snr}) not proposed");
            let doubted = |p: &&spectro_dsp::cross_peaks::Proposal| {
                p.peak.hints.iter().any(|h| matches!(h, CrossHint::Satellite { .. }))
            };
            assert!(!hits.iter().all(doubted), "{name}: {c}/{h} is real, not a satellite");
            unused -= hits.len();
        }
        for (c, at, of) in &reference.satellites {
            let flaw = found.proposals.iter().find(|p| {
                (guide.f1[p.f1].ppm - c).abs() < 0.01 && p.peak.lines.iter().any(|l| (l.at[1] - at).abs() < 0.01)
            });
            let flaw = flaw.unwrap_or_else(|| panic!("{name}: nothing at {c}/{at}"));
            let named = flaw.peak.hints.iter().any(
                |h| matches!(h, CrossHint::Satellite { of: o, j_hz } if (o - of).abs() < 0.01 && (110.0..140.0).contains(j_hz)),
            );
            assert!(named, "{name}: {c}/{at} is a satellite of {of}: {flaw:?}");
        }
        // the furan CH next to oxygen betrays itself by its large splitting
        let furan = found.satellites.iter().find(|s| guide.f1[s.f1].ppm == 142.8).unwrap();
        assert!((195.0..215.0).contains(&furan.j_hz), "{}", furan.j_hz);
        assert!(unused <= 50, "{name}: {unused} further proposals");
        eprintln!(
            "{name}: {} proposals, {unused} not in the list, {} maxima elsewhere",
            found.proposals.len(),
            found.elsewhere
        );
    }
}

#[test]
fn carbon_lines_counted_by_hand() {
    let Some((_, vendor)) = load("porella-07", "2") else { return };
    let found = pick(&vendor, &PeakOptions::default()).unwrap();
    for wanted in by_hand().peaks_13c {
        let near = found.iter().find(|p| (p.position - wanted).abs() < 0.02);
        assert!(near.is_some_and(|p| p.hints.is_empty()), "{wanted}: {near:?}");
    }
    // 14 carbons, three lines of the solvent, one impurity; a small line between those of the solvent is marked
    let plain = found.iter().filter(|p| p.hints.is_empty()).count();
    let feet = found.iter().filter(|p| matches!(p.hints[..], [Hint::Foot { .. }])).count();
    assert_eq!((plain, feet, found.len()), (18, 1, 19), "{found:?}");
}

#[test]
fn a_cosy_evaluated_by_hand() {
    let Some((raw, vendor)) = load("porella-07", "4") else { return };
    let reference = by_hand();
    let bells = [predicted(256, bell(false, 0.0, 1024, true)), bell(false, 0.0, 1024, true)];
    let own = process(&raw, &Recipe { dims: bells.to_vec(), ..Recipe::default() }).unwrap();
    let measured = resolution::measured(&raw).unwrap();
    let protons: Vec<Known> = reference.protons.iter().map(|h| Known::multiplet(h.ppm, h.half_width)).collect();
    let resolution = Some([measured[0].ppm.unwrap(), measured[1].ppm.unwrap()]);
    let options = CrossOptions { resolution, ..CrossOptions::default() };
    // the vendor's matrix was symmetrised, where the presence of both sides means nothing
    for (name, matrix, symmetrised) in [("own", &own, false), ("vendor", &vendor, true)] {
        let found = guided_pairs(matrix, &protons, &options).unwrap();
        assert_eq!(found.symmetrised, symmetrised, "{name}");
        let is = |p: (usize, usize), (a, b): (f64, f64)| {
            let (x, y) = (protons[p.0].ppm, protons[p.1].ppm);
            (x == a && y == b) || (x == b && y == a)
        };
        for pair in &reference.cosy {
            let hit = found.proposals.iter().find(|p| is(p.protons, *pair));
            let hit = hit.unwrap_or_else(|| panic!("{name}: {pair:?} not proposed"));
            assert!(hit.on_both_sides(), "{name}: {pair:?}: {:?}", hit.sides);
        }
        let further: Vec<_> =
            found.proposals.iter().filter(|p| !reference.cosy.iter().any(|q| is(p.protons, *q))).collect();
        let plain = |s: &Side| matches!(s, Side::Seen { peak } if peak.hints.is_empty());
        let doubted = further.iter().filter(|p| !p.sides.iter().all(plain)).count();
        let ambiguous = further.iter().filter(|p| p.sides.iter().all(plain) && !p.alternatives.is_empty()).count();
        for p in further.iter().filter(|p| p.sides.iter().all(plain) && p.alternatives.is_empty()) {
            eprintln!("{name}: {} {} S/N {:.0}", protons[p.protons.0].ppm, protons[p.protons.1].ppm, p.snr);
        }
        assert!(further.len() <= 32, "{name}: {}", further.len());
        eprintln!(
            "{name}: {} pairs, {} not in the list ({doubted} one-sided or with a warning, {ambiguous} with other readings)",
            found.proposals.len(),
            further.len()
        );
        // 1.83 and 1.76 ppm, the two protons at 2.66, two methyl groups
        assert_eq!(found.too_close.len(), 3, "{name}");
    }
}

/// First raw or processed data set in a file or folder of the test data.
fn read(id: &str, path: &str, domain: Domain) -> Option<Dataset> {
    let Some(folder) = folder(id) else {
        eprintln!("skipped: no test data {id}");
        return None;
    };
    let source = spectro_io::source::open(&folder.join(path)).unwrap();
    let scan = spectro_io::scan(source.as_ref());
    let find = scan.finds.iter().find(|f| f.domain == domain).unwrap_or_else(|| panic!("{id}/{path}: nothing found"));
    Some(spectro_io::read(source.as_ref(), find).unwrap())
}

/// Own spectrum with the usual settings and automatic phases.
fn usual(raw: &Dataset) -> (Dataset, autophase::AutoPhase) {
    let mut recipe = Recipe::suggest(raw).unwrap();
    let spectrum = Unphased::new(raw, &recipe).unwrap();
    let phases = autophase::find(&spectrum, &recipe).unwrap();
    phases.apply(&mut recipe);
    (spectrum.phased(&recipe).unwrap(), phases)
}

#[test]
fn spectra_of_varian_and_jeol_against_other_programs() {
    let limonene = "Limonene_7020ug200uL_CDCl3";
    // Raw data, spectrum of another program, and the difference of their carriers in ppm. The laboratory set the carrier of the
    // ubiquitin spectrum to 117.8 and 7.28 ppm in its script; the parameters of the raw data say 117.814 and 7.247.
    let cases = [
        (
            "varian-ubiquitin-hsqc",
            "hn_Nhsqc.fid".to_owned(),
            "nmrpipe-ubiquitin-hsqc",
            String::new(),
            vec![-0.014, 0.033],
        ),
        (
            "jeol-limonene",
            format!("{limonene}_COSY_400MHz_Jeol.jdf"),
            "jeol-limonene",
            format!("{limonene}_COSY_400MHz_JDX.jdx"),
            vec![0.0; 2],
        ),
        ("jeol-quercetin-cosy", "COSY.jdf".to_owned(), "jeol-quercetin-cosy", "COSY.jdx".to_owned(), vec![0.0; 2]),
    ];
    for (id, path, other_id, other_path, carriers) in cases {
        let Some(raw) = read(id, &path, Domain::Time) else { continue };
        let Some(other) = read(other_id, &other_path, Domain::Frequency) else { continue };
        let (mut own, phases) = usual(&raw);
        for (axis, ppm) in carriers.iter().enumerate() {
            spectro_dsp::reference::shift(&mut own, axis, *ppm).unwrap();
        }
        let measured: Vec<f64> = resolution::measured(&raw).unwrap().iter().map(|r| r.ppm.unwrap()).collect();
        let wanted = strongest(&other, 20.0, 12);
        let found = strongest(&own, 8.0, 400);
        assert!(!wanted.is_empty() && !phases.is_doubtful(), "{id}: {phases:?}");
        for [p1, p2] in wanted.iter().map(|lines| lines[0]) {
            let near =
                found.iter().flatten().any(|f| (f[0] - p1).abs() <= measured[0] && (f[1] - p2).abs() <= measured[1]);
            assert!(near, "{id}: nothing near {p1:.2}/{p2:.3} within {measured:?}");
        }
        eprintln!("{id}: {} cross-peaks agree", wanted.len());
    }
}

#[test]
fn states_put_the_diagonal_on_the_diagonal() {
    for (id, path) in [("varian-coprisamide-2d", "NOESY_01.fid"), ("jeol-synthesis-soongsil", "NOESY.jdf")] {
        let Some(raw) = read(id, path, Domain::Time) else { continue };
        let (own, phases) = usual(&raw);
        let measured: Vec<f64> = resolution::measured(&raw).unwrap().iter().map(|r| r.ppm.unwrap()).collect();
        let lines = strongest(&own, 20.0, 15);
        let centre = own.axes[0].centre_ppm.unwrap();
        let on = |mirrored: bool| {
            let first = |p: f64| if mirrored { 2.0 * centre - p } else { p };
            lines.iter().filter(|l| (first(l[0][0]) - l[0][1]).abs() <= measured[0]).count()
        };
        assert_eq!(raw.axes[0].encoding, Some(spectro_io::Encoding2D::States), "{id}");
        // what lies beside the diagonal are true cross-peaks
        assert!(on(false) >= 10 && on(true) == 0, "{id}: {} on the diagonal, {} mirrored", on(false), on(true));
        // absorption in both dimensions
        let highest = own.block.re.iter().copied().fold(0.0, f64::max);
        let lowest = own.block.re.iter().copied().fold(0.0, f64::min);
        assert!(-lowest < 0.1 * highest && !phases.is_doubtful(), "{id}: {lowest} {highest} {phases:?}");
        eprintln!("{id}: {} of {} on the diagonal", on(false), lines.len());
    }
}

#[test]
fn data_with_gaps_are_refused() {
    let Some(folder) = folder("bruker-nus-citronellol-raw") else { return };
    let source = spectro_io::source::open(&folder.join("21")).unwrap();
    let scan = spectro_io::scan(source.as_ref());
    let find = scan.finds.iter().find(|f| f.domain == Domain::Time).unwrap();
    let raw = spectro_io::read(source.as_ref(), find).unwrap();
    let recipe = Recipe::suggest(&raw).unwrap();
    assert_eq!(process(&raw, &recipe), Err(spectro_dsp::Error::NonUniform));
    assert!(spectro_dsp::Error::NonUniform.to_string().contains("gaps"));
}
