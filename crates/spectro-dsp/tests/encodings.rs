//! Synthetic 2D data for every way of encoding the indirect dimension: a known line must appear at its place, with its phase
//! and its sign. The direction of each kind was taken from spectra of the vendor, see `docs/dev/processing.md`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rustfft::num_complex::Complex;
use spectro_dsp::autophase;
use spectro_dsp::{DimRecipe, Recipe, Unphased, Window, process};
use spectro_io::{Axis, Block, Dataset, Domain, Encoding2D, Experiment, ExperimentKind, Unit};
use std::f64::consts::TAU;

type C = Complex<f64>;

const POINTS: usize = 256;

fn time_axis(size: usize, width: f64, mhz: f64, centre: f64, nucleus: &str) -> Axis {
    let mut axis = Axis::new(size, Domain::Time, Unit::Seconds, 0.0, 1.0 / width);
    axis.nucleus = Some(nucleus.into());
    axis.reference_mhz = Some(mhz);
    axis.width_hz = Some(width);
    axis.centre_ppm = Some(centre);
    axis
}

/// Lines as (ppm in F1, ppm in F2, height); 100 MHz / 20000 Hz around 100 ppm and 400 MHz / 4000 Hz around 5 ppm.
fn data(encoding: Encoding2D, lines: &[(f64, f64, f64)], delay: f64, half_step: bool) -> Dataset {
    let (w1, w2) = (20000.0, 4000.0);
    let rows = 128;
    let mut values = vec![C::default(); rows * POINTS];
    for &(p1, p2, height) in lines {
        let (f1, f2) = ((p1 - 100.0) * 100.0 / w1, (p2 - 5.0) * 400.0 / w2);
        for r in 0..rows {
            let late = if half_step { 0.5 } else { 0.0 };
            // time in steps of the spectral width, and the modulation of this row
            let (t, modulation): (f64, Box<dyn Fn(f64) -> C>) = match encoding {
                Encoding2D::Qf => (r as f64, Box::new(|a| C::from_polar(1.0, -a))),
                // the receiver phase advances by a quarter turn with each half step: frequency 0 at the high-ppm edge
                Encoding2D::Tppi => {
                    let shift = -std::f64::consts::FRAC_PI_2 * r as f64;
                    (r as f64 / 2.0, Box::new(move |a| C::new((a + shift).cos(), 0.0)))
                }
                Encoding2D::States | Encoding2D::StatesTppi => {
                    let sign = if encoding == Encoding2D::StatesTppi && (r / 2) % 2 == 1 { -1.0 } else { 1.0 };
                    let sine = r % 2 == 1;
                    ((r / 2) as f64, Box::new(move |a| C::new(sign * if sine { a.sin() } else { a.cos() }, 0.0)))
                }
                Encoding2D::EchoAntiecho => {
                    // the first row has the same sense as data without sign discrimination
                    let echo = if r % 2 == 0 { -1.0 } else { 1.0 };
                    // a quarter turn belongs to the usual pulse sequences
                    ((r / 2) as f64, Box::new(move |a| C::new(0.0, -0.5) * C::from_polar(1.0, echo * a)))
                }
                Encoding2D::Qsec => unreachable!(),
            };
            let t1 = t + late;
            let m = modulation(TAU * f1 * t1) * height * (-3.0 * t1 / 64.0).exp();
            for k in 0..POINTS {
                let t2 = k as f64 - delay;
                if t2 >= 0.0 {
                    values[r * POINTS + k] += m * C::from_polar((-4.0 * t2 / POINTS as f64).exp(), TAU * f2 * t2 + 0.6);
                }
            }
        }
    }
    let mut axes = vec![time_axis(rows, w1, 100.0, 100.0, "13C"), time_axis(POINTS, w2, 400.0, 5.0, "1H")];
    axes[0].encoding = Some(encoding);
    axes[1].group_delay = (delay > 0.0).then_some(delay);
    let mut experiment = Experiment::unknown();
    experiment.kind = ExperimentKind::Hsqc;
    let block = Block { re: values.iter().map(|z| z.re).collect(), im: Some(values.iter().map(|z| z.im).collect()) };
    Dataset::new(axes, block, experiment)
}

fn recipe(magnitude: bool, half_step: bool) -> Recipe {
    let window = Window::SineSquared { ssb: 2.0 };
    let f2 = DimRecipe { window, magnitude, phase0: 0.6f64.to_degrees(), ..DimRecipe::default() };
    let mut f1 = DimRecipe { window, magnitude, ..DimRecipe::default() };
    if half_step {
        (f1.phase0, f1.phase1) = (90.0, -180.0);
    }
    Recipe { dims: vec![f1, f2], ..Recipe::default() }
}

/// ppm of the value furthest from zero in a window, and the value.
fn extreme(d: &Dataset, near: (f64, f64)) -> (f64, f64, f64) {
    let (f1, f2) = (&d.axes[0], &d.axes[1]);
    let mut best = (0.0, 0.0, 0.0f64);
    for i in 0..f1.size {
        for j in 0..f2.size {
            let (a, b, v) = (f1.value(i as f64), f2.value(j as f64), d.block.re[i * f2.size + j]);
            if (a - near.0).abs() < 12.0 && (b - near.1).abs() < 0.6 && v.abs() > best.2.abs() {
                best = (a, b, v);
            }
        }
    }
    best
}

const LINES: [(f64, f64, f64); 2] = [(148.0, 7.3, 1.0), (31.0, 1.2, -0.6)];

#[test]
fn lines_appear_where_they_belong() {
    use Encoding2D::{EchoAntiecho, Qf, States, StatesTppi, Tppi};
    for encoding in [Qf, States, StatesTppi, Tppi, EchoAntiecho] {
        let magnitude = encoding == Qf;
        let d = process(&data(encoding, &LINES, 0.0, false), &recipe(magnitude, false)).unwrap();
        let heights: Vec<f64> = LINES
            .iter()
            .map(|&(p1, p2, _)| {
                let (a, b, v) = extreme(&d, (p1, p2));
                assert!((a - p1).abs() < 1.2 && (b - p2).abs() < 0.03, "{encoding:?}: {a} {b} instead of {p1} {p2}");
                v
            })
            .collect();
        let ratio = heights[1] / heights[0];
        let wanted = if magnitude { 0.6 } else { -0.6 };
        assert!(heights[0] > 0.0 && (ratio - wanted).abs() < 0.05, "{encoding:?}: heights {heights:?}");
        // nothing at the mirrored place
        let mirrored = extreme(&d, (200.0 - 148.0, 7.3)).2;
        assert!(mirrored.abs() < 0.03 * heights[0], "{encoding:?}: {mirrored} at the mirrored place");
    }
}

#[test]
fn a_first_point_half_a_step_late_needs_its_usual_phase() {
    for encoding in [Encoding2D::States, Encoding2D::StatesTppi] {
        let d = process(&data(encoding, &LINES, 0.0, true), &recipe(false, true)).unwrap();
        let (a, b, v) = extreme(&d, (148.0, 7.3));
        assert!((a - 148.0).abs() < 1.2 && (b - 7.3).abs() < 0.03);
        // pure absorption: the trace along F1 has no negative side
        let j = d.axes[1].index(b).round() as usize;
        let lowest = (0..d.axes[0].size).map(|i| d.block.re[i * d.axes[1].size + j] / v).fold(0.0, f64::min);
        assert!(lowest > -0.06, "{encoding:?}: {lowest}");
    }
}

#[test]
fn the_receiver_filter_leaves_no_trace() {
    // 40.25 points late, after which phases and positions must be the same as without delay
    let straight = process(&data(Encoding2D::States, &LINES, 0.0, false), &recipe(false, false)).unwrap();
    let late = process(&data(Encoding2D::States, &LINES, 40.0, false), &recipe(false, false)).unwrap();
    for line in LINES {
        let (a, b) = (extreme(&straight, (line.0, line.1)), extreme(&late, (line.0, line.1)));
        assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 0.03);
        assert!((b.2 / a.2 - 1.0).abs() < 0.35 && a.2 * b.2 > 0.0, "{a:?} {b:?}");
    }
}

#[test]
fn automatic_phases_in_both_dimensions() {
    let lines = [(148.0, 7.3, 1.0), (125.0, 6.9, 0.8), (71.0, 3.9, 0.7), (31.0, 1.2, -0.6), (18.0, 0.9, 0.9)];
    let raw = data(Encoding2D::EchoAntiecho, &lines, 0.0, false);
    let settings = recipe(false, false);
    let spectrum = Unphased::new(&raw, &settings).unwrap();
    let found = autophase::find(&spectrum, &settings).unwrap();
    // 0.6 rad were put in along F2, nothing along F1
    for (p1, p2, _) in lines {
        let x2 = spectrum.axes()[1].index(p2) / spectrum.axes()[1].size as f64;
        let x1 = spectrum.axes()[0].index(p1) / spectrum.axes()[0].size as f64;
        let at2 = found.dims[1].phase0 + found.dims[1].phase1 * x2 - 0.6f64.to_degrees();
        let at1 = found.dims[0].phase0 + found.dims[0].phase1 * x1;
        assert!(at2.abs() < 3.0 && at1.abs() < 5.0, "{at1} {at2} {found:?}");
    }
    assert_eq!(found.sign, autophase::SignBasis::LowField);
    let mut turned = settings.clone();
    found.apply(&mut turned);
    let d = spectrum.phased(&turned).unwrap();
    assert!(extreme(&d, (31.0, 1.2)).2 < 0.0 && extreme(&d, (18.0, 0.9)).2 > 0.0);
    // keeping the parts and turning them is the same as a new transform
    let direct = process(&raw, &turned).unwrap();
    let largest = direct.block.re.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    assert!(d.block.re.iter().zip(&direct.block.re).all(|(a, b)| (a - b).abs() < 1e-5 * largest));
}

#[test]
fn a_single_detector_is_refused() {
    let mut axis = time_axis(POINTS, 4000.0, 400.0, 5.0, "1H");
    let raw = |axis: &Axis| {
        let re = (0..POINTS).map(|k| (0.3 * k as f64).cos()).collect();
        Dataset::new(vec![axis.clone()], Block::real(re), Experiment::unknown())
    };
    let settings = Recipe { dims: vec![DimRecipe::default()], ..Recipe::default() };
    axis.encoding = Some(Encoding2D::Qf);
    assert_eq!(process(&raw(&axis), &settings), Err(spectro_dsp::Error::SingleDetector));
    // sequential points of two detectors are fine
    axis.encoding = Some(Encoding2D::Qsec);
    assert!(process(&raw(&axis), &settings).is_ok());
}

#[test]
fn a_quarter_turn_in_the_indirect_dimension_is_found() {
    // the second row of each pair with the opposite sign turns both dimensions by a quarter
    let lines = [(148.0, 7.3, 1.0), (125.0, 6.9, 0.8), (71.0, 3.9, 0.7), (31.0, 1.2, 0.6), (18.0, 0.9, 0.9)];
    let mut raw = data(Encoding2D::EchoAntiecho, &lines, 0.0, false);
    for r in (1..raw.axes[0].size).step_by(2) {
        raw.block.re[r * POINTS..(r + 1) * POINTS].iter_mut().for_each(|v| *v = -*v);
        raw.block.im.as_mut().unwrap()[r * POINTS..(r + 1) * POINTS].iter_mut().for_each(|v| *v = -*v);
    }
    let settings = recipe(false, false);
    let spectrum = Unphased::new(&raw, &settings).unwrap();
    let found = autophase::find(&spectrum, &settings).unwrap();
    assert!(!found.is_doubtful());
    for (p1, _, _) in lines {
        let x = spectrum.axes()[0].index(p1) / spectrum.axes()[0].size as f64;
        // a half turn is the business of the sign
        let off = (found.dims[0].phase0 + found.dims[0].phase1 * x).rem_euclid(180.0) - 90.0;
        assert!(off.abs() < 3.0, "{off} at {p1} ppm: {found:?}");
    }
    let mut turned = settings.clone();
    found.apply(&mut turned);
    let d = spectrum.phased(&turned).unwrap();
    let highest = d.block.re.iter().copied().fold(0.0, f64::max);
    let lowest = d.block.re.iter().copied().fold(0.0, f64::min);
    assert!(-lowest < 0.1 * highest, "{lowest} {highest} {found:?}");
}

/// Signals of both signs, turned by 50 - 60 x degrees, on a baseline raised by a broken first point.
#[test]
fn a_raised_baseline_does_not_shift_the_automatic_phase() {
    let n = 8192;
    let places: [f64; 8] = [0.07, 0.21, 0.34, 0.45, 0.58, 0.71, 0.83, 0.93];
    let mut values = vec![C::default(); n];
    for (k, x) in places.iter().enumerate() {
        let phase = (50.0 - 60.0 * x).to_radians();
        let height = if k % 3 == 2 { -1.0 } else { 1.0 };
        for (t, v) in values.iter_mut().enumerate() {
            *v += height * C::from_polar((-(t as f64) / 1500.0).exp(), phase + TAU * (0.5 - x) * t as f64);
        }
    }
    // a line is about 1500 high after the transform
    values[0] += C::new(20.0, -8.0);
    let axis = time_axis(n, 4000.0, 400.0, 5.0, "1H");
    let block = Block::complex(values.iter().map(|z| z.re).collect(), values.iter().map(|z| z.im).collect());
    let raw = Dataset::new(vec![axis], block, Experiment::unknown());
    let settings = Recipe { dims: vec![DimRecipe::default()], ..Recipe::default() };
    let found = autophase::find(&Unphased::new(&raw, &settings).unwrap(), &settings).unwrap();
    for x in places {
        let off = found.dims[0].phase0 + found.dims[0].phase1 * x - (50.0 - 60.0 * x);
        assert!(off.abs() < 1.0, "{off} at {x}: {found:?}");
    }
}

/// Single spectra after growing delays: each row keeps its place and its own sign, and nothing is transformed across them.
#[test]
fn the_rows_of_a_series_stay_single_spectra() {
    let heights = [-1.0, -0.4, 0.2, 0.7, 1.0];
    let mut values = Vec::new();
    for height in heights {
        for k in 0..POINTS {
            let t = k as f64;
            values.push(C::from_polar(height * (-4.0 * t / POINTS as f64).exp(), TAU * (7.0 - 5.0) * 0.1 * t + 0.6));
        }
    }
    let block = Block::complex(values.iter().map(|z| z.re).collect(), values.iter().map(|z| z.im).collect());
    let axes = vec![Axis::rows(heights.len()), time_axis(POINTS, 4000.0, 400.0, 5.0, "1H")];
    let raw = Dataset::new(axes, block, Experiment { kind: ExperimentKind::Other2d, ..Experiment::unknown() });

    let mut recipe = Recipe::suggest(&raw).unwrap();
    let unphased = Unphased::new(&raw, &recipe).unwrap();
    autophase::find(&unphased, &recipe).unwrap().apply(&mut recipe);
    let spectrum = process(&raw, &recipe).unwrap();
    let rows = &spectrum.axes[0];
    assert_eq!((rows.unit, rows.size, rows.first, rows.step), (Unit::Rows, 5, 1.0, 1.0));
    let columns = spectrum.axes[1].size;
    let line = |row: usize| {
        let row = &spectrum.block.re[row * columns..(row + 1) * columns];
        let (at, height) = row.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap();
        (spectrum.axes[1].value(at as f64), *height)
    };
    let full = line(4).1;
    for (row, height) in heights.iter().enumerate() {
        let (at, found) = line(row);
        assert!((at - 7.0).abs() < 0.05, "row {row} at {at} ppm");
        assert!((found / full - height).abs() < 0.02, "row {row}: {} instead of {height}", found / full);
    }
    // The phase of the strongest row is that of all: nothing dips below the baseline beside the last line.
    let last = &spectrum.block.re[4 * columns..];
    let lowest = last.iter().copied().fold(0.0, f64::min);
    assert!(lowest > -0.03 * full, "{} of the height below the baseline", lowest / full);
    // The same by the way that keeps the phases open.
    let again = unphased.phased(&recipe).unwrap();
    let far = again.block.re.iter().zip(&spectrum.block.re).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(far < 1e-3 * full, "{far}");
}

/// Without the spectral width a scale would be made up, and a line broadening in Hz would wipe out the signal.
#[test]
fn a_signal_without_spectral_width_gets_no_scale() {
    let values: Vec<C> =
        (0..POINTS).map(|k| C::from_polar((-4.0 * k as f64 / POINTS as f64).exp(), TAU * 0.25 * k as f64)).collect();
    let block = Block::complex(values.iter().map(|z| z.re).collect(), values.iter().map(|z| z.im).collect());
    let mut axis = Axis::new(POINTS, Domain::Time, Unit::Points, 0.0, 1.0);
    axis.nucleus = Some("1H".into());
    let raw = Dataset::new(vec![axis], block, Experiment::unknown());
    let recipe = Recipe::suggest(&raw).unwrap();
    assert_eq!(recipe.dims[0].window, Window::None);
    let spectrum = process(&raw, &recipe).unwrap();
    let axis = &spectrum.axes[0];
    assert_eq!((axis.unit, axis.first, axis.step), (Unit::Points, 0.0, 1.0));
    let (at, _) = spectrum.block.re.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap();
    // A quarter of the width above the middle, high frequencies first.
    assert_eq!(at, axis.size / 4);
}
