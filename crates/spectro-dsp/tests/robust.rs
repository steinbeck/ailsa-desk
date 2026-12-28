//! Damaged, empty and tiny data end in an error or an empty answer, never in a panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use spectro_dsp::cross_peaks::{self, CrossOptions, Guide, Known};
use spectro_dsp::integrals::{Correction, integrate};
use spectro_dsp::multiplets::{MultipletOptions, analyse};
use spectro_dsp::peaks::{PeakOptions, pick, ranges};
use spectro_dsp::slices::{Projection, column, projection, row};
use spectro_dsp::{Baseline, DimRecipe, Recipe, Unphased, Window};
use spectro_dsp::{autophase, baseline, contours, noise, process, reference, resolution, view};
use spectro_io::{Axis, Block, Dataset, Domain, Encoding2D, Experiment, Unit};

fn axis(size: usize, domain: Domain, encoding: Option<Encoding2D>, delay: Option<f64>, known: bool) -> Axis {
    let time = domain == Domain::Time;
    let mut axis = if time {
        Axis::new(size, domain, Unit::Seconds, 0.0, 0.001)
    } else {
        Axis::new(size, domain, Unit::Ppm, 10.0, -0.01)
    };
    axis.nucleus = known.then(|| "1H".into());
    axis.reference_mhz = known.then_some(300.0);
    axis.width_hz = known.then_some(1000.0);
    axis.centre_ppm = known.then_some(5.0);
    axis.group_delay = delay;
    axis.encoding = encoding;
    axis
}

/// Ordinary numbers with a few that are none.
fn value() -> impl Strategy<Value = f64> {
    prop_oneof![
        12 => -1e3..1e3f64,
        3 => Just(0.0),
        1 => Just(f64::NAN),
        1 => Just(f64::INFINITY),
        1 => Just(1e300),
        1 => Just(-1e-300),
    ]
}

fn window() -> impl Strategy<Value = Window> {
    prop_oneof![
        Just(Window::None),
        (-50.0..50.0f64).prop_map(|hz| Window::Exponential { hz }),
        (-50.0..50.0f64, 0.0..1.0f64).prop_map(|(lb, gb)| Window::Gaussian { lb, gb }),
        (0.0..9.0f64).prop_map(|ssb| Window::Sine { ssb }),
        (0.0..9.0f64).prop_map(|ssb| Window::SineSquared { ssb }),
    ]
}

fn correction() -> impl Strategy<Value = Baseline> {
    prop_oneof![
        Just(Baseline::None),
        (0..30u8).prop_map(|order| Baseline::Polynomial { order }),
        (-1.0..1e9f64).prop_map(|stiffness| Baseline::Smooth { stiffness }),
    ]
}

fn dim() -> impl Strategy<Value = DimRecipe> {
    (
        window(),
        0..70usize,
        -400.0..400.0f64,
        -400.0..400.0f64,
        any::<bool>(),
        proptest::option::of(0..90usize),
        any::<bool>(),
    )
        .prop_map(|(window, size, phase0, phase1, magnitude, points, reverse)| DimRecipe {
            window,
            size,
            phase0,
            phase1,
            pivot: 0.3,
            magnitude,
            first_point: None,
            points,
            predict: None,
            reverse,
        })
}

fn encoding() -> impl Strategy<Value = Option<Encoding2D>> {
    prop_oneof![
        Just(None),
        Just(Some(Encoding2D::Qf)),
        Just(Some(Encoding2D::Qsec)),
        Just(Some(Encoding2D::Tppi)),
        Just(Some(Encoding2D::States)),
        Just(Some(Encoding2D::StatesTppi)),
        Just(Some(Encoding2D::EchoAntiecho)),
    ]
}

fn dataset(axes: Vec<Axis>, re: Vec<f64>, im: Option<Vec<f64>>) -> Dataset {
    Dataset::new(axes, Block { re, im }, Experiment::unknown())
}

fn finite(d: &Dataset) -> bool {
    d.is_consistent() && d.block.re.iter().all(|v| v.is_finite())
}

/// Everything that measures, on whatever spectrum.
fn measure(d: &Dataset) {
    let _ = noise::overall(d);
    if d.axes.len() == 1 {
        let peaks = pick(d, &PeakOptions { min_snr: 1.0, min_rise: 0.1, ..PeakOptions::default() }).unwrap_or_default();
        let _ = ranges(d, &peaks, 5.0);
        let _ = analyse(d, 11.0, 0.0, &MultipletOptions::default());
        for c in [Correction::None, Correction::Ends, Correction::Line { offset: 1.0, slope: f64::NAN }] {
            let _ = integrate(d, 9.99, 9.0, c);
        }
        let _ = view::envelope(&d.block.re, -3.0, 40.0, 17);
    } else {
        let options = CrossOptions { min_snr: 0.5, ..CrossOptions::default() };
        let _ = cross_peaks::pick(d, &options);
        let known: Vec<Known> = (0..8).map(|k| Known::multiplet(10.0 - 0.07 * f64::from(k), 0.01)).collect();
        for one_bond in [vec![], vec![(0, 1), (99, 99)]] {
            let _ = cross_peaks::guided(d, &Guide { f1: known.clone(), f2: known.clone(), one_bond }, &options);
        }
        let _ = cross_peaks::guided_pairs(d, &known, &options);
        let _ = (row(d, 9.95), column(d, 9.95));
        for onto in 0..3 {
            let _ = projection(d, onto, Projection::Largest, None);
        }
        let _ = contours::of(d, &[-1.0, 0.0, 1.0, f64::NAN]);
        let _ = view::pyramid(&d.block.re, d.axes[0].size, d.axes[1].size, 2);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn raw_1d(values in proptest::collection::vec((value(), value()), 0..90), quad in any::<bool>(), sequential in encoding(),
              delay in proptest::option::of(-5.0..120.0f64), known in any::<bool>(), dim in dim(), baseline in correction()) {
        let (re, im): (Vec<f64>, Vec<f64>) = values.into_iter().unzip();
        let d = dataset(vec![axis(re.len(), Domain::Time, sequential, delay, known)], re, quad.then_some(im));
        let recipe = Recipe { dims: vec![dim], baseline };
        let _ = resolution::measured(&d);
        if let Ok(s) = process(&d, &recipe) {
            // sums of values near the limit of the number format may still overflow
            if d.block.re.iter().all(|v| v.abs() < 1e200 || !v.is_finite()) && d.block.im.iter().flatten().all(|v| v.abs() < 1e200 || !v.is_finite()) {
                prop_assert!(finite(&s));
            }
            measure(&s);
        }
        if let Ok(u) = Unphased::new(&d, &recipe) {
            let _ = autophase::find(&u, &recipe);
        }
    }

    #[test]
    fn raw_2d(rows in 0..12usize, columns in 0..12usize, pool in proptest::collection::vec((value(), value()), 144), quad in any::<bool>(),
              encoding in encoding(), d1 in dim(), d2 in dim(), baseline in correction(), predict in proptest::option::of(0..60usize)) {
        let (re, im): (Vec<f64>, Vec<f64>) = pool.into_iter().take(rows * columns).unzip();
        let axes = vec![axis(rows, Domain::Time, encoding, None, true), axis(columns, Domain::Time, None, None, true)];
        let d = dataset(axes, re, quad.then_some(im));
        let recipe = Recipe { dims: vec![DimRecipe { predict, ..d1 }, d2], baseline };
        let _ = resolution::measured(&d);
        if let Ok(s) = process(&d, &recipe) {
            prop_assert!(s.is_consistent());
            measure(&s);
        }
        if let Ok(u) = Unphased::new(&d, &recipe) {
            let _ = autophase::find(&u, &recipe);
            let _ = u.phased(&recipe);
        }
    }

    #[test]
    fn spectra(values in proptest::collection::vec(value(), 0..200), two in any::<bool>(), columns in 1..14usize, with_im in any::<bool>(), method in correction()) {
        let n = values.len();
        let axes = if two {
            vec![axis(n / columns, Domain::Frequency, None, None, true), axis(columns, Domain::Frequency, None, None, true)]
        } else {
            vec![axis(n, Domain::Frequency, None, None, true)]
        };
        let re = if two { values[..n / columns * columns].to_vec() } else { values };
        let im = (with_im && !two).then(|| re.iter().rev().copied().collect());
        let mut d = dataset(axes, re, im);
        measure(&d);
        let _ = baseline::subtract(&mut d.block.re.clone(), method);
        let _ = reference::rephase(&mut d.clone(), 0, 20.0, 30.0, 0.5);
        let _ = reference::rephase(&mut d.clone(), 1, 20.0, 30.0, 0.5);
        let _ = reference::shift(&mut d, 0, 0.3);
    }
}
