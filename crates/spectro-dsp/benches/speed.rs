//! Speed on synthetic data of realistic size. Goals on a laptop (Apple M2): 2D 2048 × 2048 complete below 300 ms, 1D with 64k points
//! below 20 ms, contours of 2048 × 2048 with 2 × 12 levels below 150 ms.
#![allow(clippy::unwrap_used)]

use criterion::{Criterion, criterion_group, criterion_main};
use spectro_dsp::cross_peaks::{CrossOptions, Guide, Known, guided};
use spectro_dsp::peaks::{PeakOptions, pick};
use spectro_dsp::{Baseline, DimRecipe, Recipe, Unphased, Window, autophase, contours, noise, process, view};
use spectro_io::{Axis, Block, Dataset, Domain, Encoding2D, Experiment, ExperimentKind, Unit};
use std::f64::consts::TAU;
use std::hint::black_box;

fn axis(size: usize, width: f64, mhz: f64, encoding: Option<Encoding2D>) -> Axis {
    let mut axis = Axis::new(size, Domain::Time, Unit::Seconds, 0.0, 1.0 / width);
    axis.nucleus = Some("1H".into());
    axis.reference_mhz = Some(mhz);
    axis.width_hz = Some(width);
    axis.centre_ppm = Some(5.0);
    axis.encoding = encoding;
    axis
}

fn random(state: &mut u64) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 11) as f64 / (1u64 << 53) as f64 - 0.5
}

fn signal_1d(points: usize) -> Dataset {
    let mut seed = 42;
    let lines: Vec<(f64, f64)> =
        (0..60).map(|_| (random(&mut seed) * 0.8, 1.0 + 3.0 * random(&mut seed).abs())).collect();
    let (re, im) = (0..points)
        .map(|k| {
            let t = k as f64;
            let decay = (-t / points as f64 * 5.0).exp();
            let (mut a, mut b) = (random(&mut seed), random(&mut seed));
            for (f, h) in &lines {
                let (s, c) = (TAU * f * t).sin_cos();
                a += 10.0 * h * c * decay;
                b += 10.0 * h * s * decay;
            }
            (a, b)
        })
        .unzip();
    let mut experiment = Experiment::unknown();
    experiment.kind = ExperimentKind::Proton;
    Dataset::new(vec![axis(points, 8000.0, 400.0, None)], Block::complex(re, im), experiment)
}

/// Sums of separable signals, built from tables to keep the setup short.
fn signal_2d(rows: usize, points: usize, encoding: Encoding2D) -> Dataset {
    let mut seed = 7;
    let mut re: Vec<f64> = (0..rows * points).map(|_| random(&mut seed)).collect();
    let mut im: Vec<f64> = (0..rows * points).map(|_| random(&mut seed)).collect();
    for _ in 0..40 {
        let (f1, f2) = (random(&mut seed) * 0.8, random(&mut seed) * 0.8);
        let table: Vec<(f64, f64)> = (0..points)
            .map(|k| {
                let (s, c) = (TAU * f2 * k as f64).sin_cos();
                let d = 5.0 * (-4.0 * k as f64 / points as f64).exp();
                (c * d, s * d)
            })
            .collect();
        for r in 0..rows {
            let (t, part) = if encoding == Encoding2D::Qf { (r as f64, 0) } else { ((r / 2) as f64, r % 2) };
            let (s, c) = (TAU * f1 * t).sin_cos();
            for (k, (a, b)) in table.iter().enumerate() {
                let i = r * points + k;
                if encoding == Encoding2D::Qf {
                    re[i] += a * c + b * s;
                    im[i] += b * c - a * s;
                } else {
                    let m = if part == 0 { c } else { s };
                    re[i] += a * m;
                    im[i] += b * m;
                }
            }
        }
    }
    let axes = vec![axis(rows, 4000.0, 400.0, Some(encoding)), axis(points, 4000.0, 400.0, None)];
    Dataset::new(axes, Block::complex(re, im), Experiment::unknown())
}

fn recipe_2d(magnitude: bool) -> Recipe {
    let window = if magnitude { Window::Sine { ssb: 0.0 } } else { Window::SineSquared { ssb: 2.0 } };
    let dim = DimRecipe { window, size: 2048, magnitude, ..DimRecipe::default() };
    Recipe { dims: vec![dim.clone(), dim], baseline: Baseline::None }
}

fn benches(c: &mut Criterion) {
    let fid = signal_1d(32768);
    let recipe = Recipe {
        dims: vec![DimRecipe { window: Window::Exponential { hz: 0.3 }, size: 65536, ..DimRecipe::default() }],
        baseline: Baseline::Polynomial { order: 5 },
    };
    c.bench_function("1d 64k process", |b| b.iter(|| process(black_box(&fid), &recipe).unwrap()));
    let smooth = Recipe { baseline: Baseline::Smooth { stiffness: 1e6 }, ..recipe.clone() };
    c.bench_function("1d 64k process, smooth baseline", |b| b.iter(|| process(black_box(&fid), &smooth).unwrap()));
    let raw = Unphased::new(&fid, &recipe).unwrap();
    c.bench_function("1d 64k autophase", |b| b.iter(|| autophase::find(black_box(&raw), &recipe).unwrap()));
    let spectrum = process(&fid, &recipe).unwrap();
    c.bench_function("1d 64k peaks", |b| b.iter(|| pick(black_box(&spectrum), &PeakOptions::default()).unwrap()));
    c.bench_function("1d 64k envelope 2000", |b| {
        b.iter(|| view::envelope(black_box(&spectrum.block.re), 0.0, 65535.0, 2000))
    });

    let mut group = c.benchmark_group("2d");
    group.sample_size(20);
    let magnitude = signal_2d(512, 2048, Encoding2D::Qf);
    group.bench_function("2048x2048 magnitude", |b| {
        b.iter(|| process(black_box(&magnitude), &recipe_2d(true)).unwrap())
    });
    let states = signal_2d(512, 2048, Encoding2D::States);
    group.bench_function("2048x2048 states", |b| b.iter(|| process(black_box(&states), &recipe_2d(false)).unwrap()));
    let corrected = Recipe { baseline: Baseline::Polynomial { order: 3 }, ..recipe_2d(false) };
    group.bench_function("2048x2048 states, baseline", |b| b.iter(|| process(black_box(&states), &corrected).unwrap()));
    let mut predicted = recipe_2d(false);
    predicted.dims[0].predict = Some(1024);
    group
        .bench_function("2048x2048 states, predicted", |b| b.iter(|| process(black_box(&states), &predicted).unwrap()));
    let raw = Unphased::new(&states, &recipe_2d(false)).unwrap();
    group.bench_function("2048x2048 autophase", |b| {
        b.iter(|| autophase::find(black_box(&raw), &recipe_2d(false)).unwrap())
    });
    group.bench_function("2048x2048 rephase", |b| b.iter(|| raw.phased(black_box(&recipe_2d(false))).unwrap()));

    let matrix = process(&magnitude, &recipe_2d(true)).unwrap();
    group.bench_function("2048x2048 noise", |b| b.iter(|| noise::matrix(black_box(&matrix)).unwrap()));
    let level = noise::matrix(&matrix).unwrap().overall;
    for first in [6.0, 3.0] {
        let levels = contours::levels(&level, first, 1.4, 12, true);
        let drawn = contours::of(&matrix, &levels).unwrap();
        let count = |c: &contours::Contours| c.levels.iter().flat_map(|l| &l.lines).map(Vec::len).sum::<usize>();
        eprintln!("{} points in the contours from {first} sigma", count(&drawn));
        assert!(count(&drawn) > 10_000 && drawn.left_out.is_empty());
        group.bench_function(format!("2048x2048 contours 2x12 from {first} sigma"), |b| {
            b.iter(|| contours::of(black_box(&matrix), &levels).unwrap())
        });
    }
    group.bench_function("2048x2048 pyramid", |b| {
        b.iter(|| view::pyramid(black_box(&matrix.block.re), 2048, 2048, 256))
    });
    let places: Vec<Known> = (0..15).map(|k| Known::line(1.0 + 0.55 * f64::from(k))).collect();
    let guide = Guide { f1: places.clone(), f2: places, one_bond: vec![] };
    group.bench_function("2048x2048 guided peaks", |b| {
        b.iter(|| guided(black_box(&matrix), &guide, &CrossOptions::default()).unwrap())
    });
    group.finish();
}

criterion_group!(speed, benches);
criterion_main!(speed);
