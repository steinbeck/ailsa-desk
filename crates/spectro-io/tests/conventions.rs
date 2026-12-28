//! Signs, sense of rotation and order of rows of raw data are the same for all formats (see `Block` and `Encoding2D`).
//!
//! First the rule itself, on made-up signals; then readers, on short pieces of real data whose vendor's spectrum is known.
//! Other formats join by a line in `real_data_have_their_signals_where_the_vendor_shows_them`.

#![allow(clippy::unwrap_used, clippy::panic, clippy::cast_precision_loss, clippy::indexing_slicing)]

mod common;

use common::{intensity, magnitude, mirrored, phase, strongest};
use spectro_io::{Axis, Block, Dataset, Domain, Encoding2D, Experiment, Sampling, Unit};
use std::f64::consts::{PI, TAU};
use std::path::Path;

/// 13C, 200 ppm wide around 100 ppm, against 1H, 10 ppm wide around 5 ppm.
fn axes(rows: usize, points: usize, encoding: Encoding2D, sequential: bool) -> (Axis, Axis) {
    let axis = |size, mhz: f64, centre, width: f64, step| {
        let mut axis = Axis::new(size, Domain::Time, Unit::Seconds, 0.0, step);
        axis.reference_mhz = Some(mhz);
        axis.centre_ppm = Some(centre);
        axis.width_hz = Some(width);
        axis
    };
    let single = encoding == Encoding2D::Qf;
    let mut indirect = axis(rows, 100.0, 100.0, 20_000.0, if single { 1.0 } else { 0.5 } / 20_000.0);
    indirect.encoding = Some(encoding);
    (indirect, axis(points, 400.0, 5.0, 4000.0, if sequential { 0.5 } else { 1.0 } / 4000.0))
}

/// A decaying signal at the given shifts, recorded as the documentation of the encoding describes it.
fn signal(at: (f64, f64), encoding: Encoding2D, sequential: bool, delay: f64, sampling: Option<Sampling>) -> Dataset {
    let (rows, points) = (sampling.as_ref().map_or(32, |s| 2 * s.positions.len()), 128);
    let (mut indirect, mut direct) = axes(rows, points, encoding, sequential);
    let (nu1, nu2) = ((at.0 - 100.0) * 100.0, (at.1 - 5.0) * 400.0);
    let (mut re, mut im) = (Vec::new(), Vec::new());
    for row in 0..rows {
        let k = sampling.as_ref().map_or(row / 2, |s| s.positions[row / 2]);
        let t1 = k as f64 / 20_000.0;
        // Amplitude and phase that the evolution time gives to the whole row.
        let (amplitude, phase) = match encoding {
            Encoding2D::Qf => (1.0, -TAU * nu1 * row as f64 / 20_000.0),
            Encoding2D::Tppi => ((TAU * (10_000.0 - nu1) * row as f64 / 40_000.0).cos(), 0.0),
            Encoding2D::States | Encoding2D::StatesTppi => {
                let angle = TAU * nu1 * t1 + if encoding == Encoding2D::StatesTppi { PI * k as f64 } else { 0.0 };
                // Both rows change sign, which a half turn of the angle does as well.
                (if row % 2 == 0 { angle.cos() } else { angle.sin() }, 0.0)
            }
            Encoding2D::EchoAntiecho => (1.0, if row % 2 == 0 { -TAU * nu1 * t1 } else { TAU * nu1 * t1 }),
            Encoding2D::Qsec => unreachable!(),
        };
        for point in 0..points {
            let t2 = (point as f64 - delay) * direct.step;
            let height = if t2 < 0.0 { 0.0 } else { amplitude * (-t2 * 60.0).exp() };
            let angle = TAU * nu2 * t2 + phase;
            if sequential {
                re.push(height * if point % 2 == 0 { angle.cos() } else { angle.sin() });
            } else {
                re.push(height * angle.cos());
                im.push(height * angle.sin());
            }
        }
    }
    direct.group_delay = (delay > 0.0).then_some(delay);
    indirect.sampling = sampling;
    let block = if sequential { Block::real(re) } else { Block::complex(re, im) };
    Dataset::new(vec![indirect, direct], block, Experiment::unknown())
}

fn assert_near(found: (f64, f64), expected: (f64, f64), tolerance: (f64, f64), what: &str) {
    let near = (found.0 - expected.0).abs() <= tolerance.0 && (found.1 - expected.1).abs() <= tolerance.1;
    assert!(near, "{what}: signal at {found:.2?} instead of {expected:?}");
}

#[test]
fn a_signal_lies_where_its_shift_says_for_every_encoding() {
    use Encoding2D::{EchoAntiecho, Qf, States, StatesTppi, Tppi};
    let at = (148.0, 7.3);
    for encoding in [Qf, Tppi, States, StatesTppi, EchoAntiecho] {
        for sequential in [false, true] {
            let data = signal(at, encoding, sequential, 0.0, None);
            assert!(data.is_consistent());
            let what = format!("{encoding:?}, sequential {sequential}");
            // One point as measured: 200 ppm / 16 increments (32 rows for magnitude data), 10 ppm / 64 pairs.
            assert_near(strongest(&data), at, (12.5, 0.16), &what);
            assert!(intensity(&data, mirrored(&data, at)) < 0.1 * intensity(&data, at), "{what}: mirrored");
        }
    }
}

#[test]
fn a_filter_delay_is_undone_by_its_statement() {
    for shift in [2.2, 4.0, 7.3] {
        let mut data = signal((100.0, shift), Encoding2D::EchoAntiecho, false, 40.5, None);
        assert!(phase(&data, shift).abs() < 0.03, "{shift}: {}", phase(&data, shift));
        // Half a point too little turns the phase by up to a quarter of a turn, depending on the shift.
        data.axes[1].group_delay = Some(40.0);
        let expected = -0.5 * (shift - 5.0) / 10.0;
        assert!((phase(&data, shift) - expected).abs() < 0.03, "{shift}: {}", phase(&data, shift));
    }
}

#[test]
fn non_uniform_sampling_does_not_move_a_signal() {
    let at = (31.0, 2.2);
    let sampling = Sampling { grid: 64, positions: vec![0, 22, 58, 5, 19, 37, 3, 11, 45, 8, 1, 30, 52, 14, 26, 40] };
    let sampled = signal(at, Encoding2D::EchoAntiecho, false, 0.0, Some(sampling));
    assert_near(strongest(&sampled), at, (3.2, 0.16), "non-uniform sampling");
}

/// All cross-peaks of limonene that reach a tenth of the strongest one in the spectrum processed with MestReNova. The two
/// lines of a CH2 group merge in a short piece and may then be the strongest signal.
const LIMONENE: &[(f64, f64)] = &[(108.03, 4.68), (23.06, 1.64), (20.07, 1.69), (120.33, 5.38), (30.21, 1.86)];

/// All that reaches a tenth of the strongest signal in the spectrum processed with MestReNova.
const CAFFEIC_ACID: &[(f64, f64)] =
    &[(114.96, 6.98), (116.04, 6.72), (121.44, 6.92), (115.46, 6.14), (144.96, 7.39), (39.92, 2.46)];

/// Sample, its encoding, strong signals of the vendor's spectrum, tolerance.
type Case = (&'static str, Encoding2D, &'static [(f64, f64)], (f64, f64));

#[test]
fn real_data_have_their_signals_where_the_vendor_shows_them() {
    // Sample, encoding, the strongest signals in the vendor's spectrum of the complete measurement, and one point of the
    // shortened measurement in each dimension. In so short a piece any of them may be the strongest.
    let echo = Encoding2D::EchoAntiecho;
    let cases: [Case; 10] = [
        ("bruker/noesy-states-tppi", Encoding2D::StatesTppi, &[(3.22, 3.20), (3.88, 3.87)], (0.63, 0.06)),
        ("bruker/hmqc-magnitude", Encoding2D::Qf, &[(45.15, 2.44), (129.45, 7.12), (22.42, 0.90)], (6.3, 0.05)),
        ("bruker/hmqc-tppi-sequential", Encoding2D::Tppi, &[(28.67, 1.42), (128.46, 7.30), (104.39, 6.31)], (6.3, 0.1)),
        ("bruker/nus-hsqc", echo, &[(25.70, 1.70), (19.42, 0.93), (17.65, 1.63), (21.03, 2.06)], (2.6, 0.27)),
        // No processed version of these two exists. The places are those of methyl groups in the 1D spectra.
        ("varian/coprisamide-noesy", Encoding2D::States, &[(1.16, 1.16), (0.79, 0.79), (1.25, 1.25)], (0.46, 0.12)),
        ("varian/coprisamide-hsqc", echo, &[(14.29, 0.79), (19.24, 1.25)], (4.2, 0.25)),
        // The processing parameters say that the indirect axis has to be turned round.
        ("bruker/hsqc-reversed", echo, &[(19.86, 1.05), (28.00, 1.30), (20.29, 1.40), (25.86, 1.61)], (6.9, 0.13)),
        ("jeol/limonene-hsqc-nus", Encoding2D::States, LIMONENE, (1.4, 0.3)),
        ("jeol/hsqc-echo-antiecho", echo, CAFFEIC_ACID, (5.4, 0.22)),
        ("jeol/quercetin-cosy", Encoding2D::Qf, &[(3.30, 3.31), (7.64, 7.63), (6.14, 6.14)], (0.18, 0.15)),
    ];
    for (sample, encoding, signals, tolerance) in cases {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(sample);
        let source = spectro_io::source::open(&path).unwrap();
        let find = spectro_io::scan(source.as_ref()).finds.remove(0);
        let data = spectro_io::read(source.as_ref(), &find).unwrap();
        assert_eq!(data.axes[0].encoding, Some(encoding), "{sample}");
        let found = strongest(&data);
        let distance =
            |s: &&(f64, f64)| ((s.0 - found.0) / tolerance.0).abs().max(((s.1 - found.1) / tolerance.1).abs());
        let nearest = signals.iter().min_by(|a, b| distance(a).total_cmp(&distance(b))).unwrap();
        assert_near(found, *nearest, tolerance, sample);
        let ratio = intensity(&data, mirrored(&data, found)) / intensity(&data, found);
        assert!(ratio < 0.5, "{sample}: {ratio:.2} at the mirrored place");
    }
}

#[test]
fn one_dimensional_data_have_their_signals_where_the_vendor_shows_them() {
    // The strongest lines of the vendor's spectrum of the complete measurement, and one point of the shortened one.
    let cases: [(&str, &[f64], f64); 2] = [
        // spectrum.1d, which Spinsolve writes beside the JCAMP-DX file.
        ("jcamp/magritek-fid", &[6.61, 1.69, 4.13, 0.10], 0.07),
        // From a Varian console, converted by TopSpin, which then sets REVERSE. The solvent, seven carbons.
        ("bruker/curcumin-converted", &[39.51, 55.67, 183.18, 149.33, 126.31, 147.97, 115.68, 121.07], 0.25),
    ];
    for (sample, lines, tolerance) in cases {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(sample);
        let source = spectro_io::source::open(&path).unwrap();
        let find = spectro_io::scan(source.as_ref()).finds.remove(0);
        let data = spectro_io::read(source.as_ref(), &find).unwrap();
        let centre = data.axes[0].centre_ppm.unwrap();
        // The highest point within the tolerance, for the line itself and for its mirror image.
        let height = |shift: f64| {
            let near = (-10..=10).map(|step| shift + tolerance * f64::from(step) / 10.0);
            near.map(|shift| magnitude(&data, shift)).fold(0.0, f64::max)
        };
        for line in lines {
            let ratio = height(2.0 * centre - line) / height(*line);
            assert!(ratio < 0.5, "{sample}: at {line} ppm the mirror image is {ratio:.2} times as high");
        }
    }
}
