//! Whether bands point up or down: what the file says about its vertical axis counts, not how its values are distributed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bench;

use bench::{Bench, empty};
use desk_core::command::Command;
use desk_core::model::{Peak, Spectrum};
use std::path::{Path, PathBuf};

fn open(path: &Path) -> (Bench, Spectrum) {
    let b = empty();
    b.run(Command::DataImport { paths: vec![path.to_string_lossy().into_owned()] });
    let spectrum = b.app.state().unwrap().all::<Spectrum>().next().cloned().unwrap();
    (b, spectrum)
}

/// A file with one pair of numbers in each line.
fn made(head: &str, points: &[(f64, f64)]) -> (Bench, Spectrum) {
    let mut text = format!("##TITLE=made up\n##JCAMP-DX=4.24\n{head}##XFACTOR=1\n##YFACTOR=1\n");
    text.push_str(&format!("##NPOINTS={}\n##XYPOINTS=(XY..XY)\n", points.len()));
    points.iter().for_each(|(x, y)| text.push_str(&format!("{x:.4},{y:.5}\n")));
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("curve.dx");
    std::fs::write(&file, text + "##END=\n").unwrap();
    open(&file)
}

fn points_down(b: &Bench, spectrum: &Spectrum) -> bool {
    b.shown(&spectrum.id).0["down"].as_bool().unwrap()
}

fn assumed(spectrum: &Spectrum) -> bool {
    spectrum.remarks.iter().any(|r| r.contains("does not say whether its bands point up or down"))
}

/// What the search finds with a threshold of so many percent of the height of the spectrum.
fn searched(b: &Bench, spectrum: &Spectrum, share: f64, height: f64) -> Vec<f64> {
    let min_snr = (share * height / spectrum.noise.unwrap()).max(2.0);
    b.run(Command::PeaksPick { spectrum: spectrum.id.clone(), min_snr, region: None });
    let mut at: Vec<f64> = b.app.state().unwrap().all::<Peak>().map(|p| p.at[0]).collect();
    at.sort_by(f64::total_cmp);
    at
}

fn clicked(b: &Bench, spectrum: &Spectrum, at: f64) -> f64 {
    let add = Command::PeaksAdd { spectrum: spectrum.id.clone(), at: vec![at], snap: true, reach: None };
    let id = b.run(add).remove(0);
    b.get::<Peak>(&id).at[0]
}

/// Tops of a curve: higher than the valleys on both sides by a share of the whole height. Written for this test, and knows
/// nothing of the search in the app.
fn tops(points: &[(f64, f64)], share: f64) -> Vec<f64> {
    let low = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let high = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let need = share * (high - low);
    let falls = |way: &mut dyn Iterator<Item = &(f64, f64)>, top: f64| {
        way.take_while(|p| p.1 <= top).any(|p| p.1 <= top - need)
    };
    let mut found: Vec<f64> = Vec::new();
    for (i, (x, y)) in points.iter().enumerate() {
        let first_of_equals = i == 0 || points[i - 1].1 < *y;
        if first_of_equals && falls(&mut points[..i].iter().rev(), *y) && falls(&mut points[i..].iter(), *y) {
            // Several equal points on top, as a digitised curve has them, are one band; its place is their middle.
            let last = points[i..].iter().take_while(|p| p.1 == *y).last().unwrap();
            found.push(f64::midpoint(*x, last.0));
        }
    }
    found.sort_by(f64::total_cmp);
    found
}

/// Built like the curves of the NIST WebBook, which must not be passed on: logarithm of epsilon, high almost everywhere, with
/// narrow valleys, at uneven distances. By its distribution it looks like a transmission spectrum.
fn like_a_digitised_curve() -> Vec<(f64, f64)> {
    let valleys = [(252.0, 0.35, 1.6), (262.9, 0.12, 0.9), (273.0, 0.33, 1.2), (277.5, 0.34, 1.0), (283.0, 0.5, 1.5)];
    let mut x = 250.0f64;
    let mut points = Vec::new();
    for n in 0..320u32 {
        let depth: f64 = valleys.iter().map(|(at, deep, wide)| deep / (1.0 + ((x - at) / wide).powi(2))).sum();
        points.push((x, 3.55 - depth));
        x += 0.08 + 0.05 * f64::from(n * 7919 % 13) / 13.0;
    }
    points
}

const UV: &str = "##DATA TYPE=UV/VIS SPECTRUM\n##XUNITS=Wavelength (nm)\n";
const IR: &str = "##DATA TYPE=INFRARED SPECTRUM\n##XUNITS=1/CM\n";

fn close(found: &[f64], wanted: &[f64], by: f64) -> bool {
    found.len() == wanted.len() && found.iter().zip(wanted).all(|(a, b)| (a - b).abs() <= by)
}

#[test]
fn bands_in_the_ultraviolet_are_maxima_even_if_most_of_the_curve_is_high() {
    let points = like_a_digitised_curve();
    let wanted = tops(&points, 0.05);
    assert!(wanted.len() >= 3, "{wanted:?}");
    for (unit, says) in [("##YUNITS=Logarithm epsilon\n", true), ("##YUNITS=ABSORBANCE\n", true), ("", false)] {
        let (b, spectrum) = made(&format!("{UV}{unit}"), &points);
        assert!(!points_down(&b, &spectrum), "{unit}");
        assert_eq!(assumed(&spectrum), !says, "{unit}: {:?}", spectrum.remarks);
        let found = searched(&b, &spectrum, 0.05, 0.55);
        assert!(close(&found, &wanted, 0.15), "{unit}: {found:?} instead of {wanted:?}");
        // Halfway up the flank between a band and the valley beside it a click means the band.
        let (b, spectrum) = made(&format!("{UV}{unit}"), &points);
        let at = clicked(&b, &spectrum, wanted[1] + 0.1);
        assert!((at - wanted[1]).abs() < 0.15, "{unit}: {at} instead of {}", wanted[1]);
    }
}

/// One band at the start of a long flank, as in nitrobenzene: no stretch of the spectrum is quiet, but its shape is not noise.
#[test]
fn a_broad_band_in_the_ultraviolet_is_found() {
    let mut points = Vec::new();
    for n in 0..200u32 {
        let x: f64 = 245.0 + 0.7 * f64::from(n) + 0.3 * f64::from(n * 7919 % 13) / 13.0;
        let fall = if x < 260.0 { 0.6 * ((260.0 - x) / 15.0).powi(2) } else { 3.0 * ((x - 260.0) / 125.0).powf(1.2) };
        points.push((x, 3.85 - fall));
    }
    let wanted = tops(&points, 0.05);
    assert_eq!(wanted.len(), 1, "{wanted:?}");
    let (b, spectrum) = made(&format!("{UV}##YUNITS=Logarithm epsilon\n"), &points);
    let found = searched(&b, &spectrum, 0.05, 3.0);
    assert!(close(&found, &wanted, 1.0), "{found:?} instead of {wanted:?}");
}

/// Two bands in 1/cm on a baseline that starts at `level` and rises along the spectrum by up to `slope`.
fn infrared(level: f64, slope: f64, sign: f64) -> Vec<(f64, f64)> {
    let band = |x: f64, at: f64, high: f64| high / (1.0 + ((x - at) / 12.0).powi(2));
    (0..1701u32)
        .map(|n| {
            let x = 4000.0 - 2.0 * f64::from(n);
            let noise = 0.0005 * f64::from(n * 7919 % 13) / 13.0;
            let baseline = level + slope * ((4000.0 - x) / 3400.0).powi(3);
            (x, baseline + noise + sign * (band(x, 1715.0, 0.15) + band(x, 2950.0, 0.1)))
        })
        .collect()
}

#[test]
fn the_file_says_which_way_the_bands_of_an_infrared_spectrum_point() {
    // Scattering bends the baseline so far that the distribution of the values says the opposite.
    let (through, taken) = (infrared(0.2, 0.7, -1.0), infrared(0.8, -0.7, 1.0));
    for (unit, points, down) in [
        ("TRANSMITTANCE", &through, true),
        ("% Transmission", &through, true),
        ("%T", &through, true),
        ("REFLECTANCE", &through, true),
        ("ABSORBANCE", &taken, false),
        ("LOG(1/R)", &taken, false),
        ("Kubelka-Munk", &taken, false),
    ] {
        let (b, spectrum) = made(&format!("{IR}##YUNITS={unit}\n"), points);
        assert_eq!(points_down(&b, &spectrum), down, "{unit}");
        assert!(!assumed(&spectrum), "{unit}: {:?}", spectrum.remarks);
        let upright: Vec<(f64, f64)> = points.iter().map(|(x, y)| (*x, if down { -y } else { *y })).collect();
        let wanted = tops(&upright, 0.05);
        assert!(close(&wanted, &[1715.0, 2950.0], 4.0), "{wanted:?}");
        let found = searched(&b, &spectrum, 0.05, 0.78);
        assert!(close(&found, &wanted, 2.0), "{unit}: {found:?} instead of {wanted:?}");
        let (b, spectrum) = made(&format!("{IR}##YUNITS={unit}\n"), points);
        let at = clicked(&b, &spectrum, 1708.0);
        assert!((at - wanted[0]).abs() < 2.0, "{unit}: {at} instead of {}", wanted[0]);
    }
}

#[test]
fn an_infrared_spectrum_that_does_not_say_it_is_judged_by_its_values_and_the_app_says_so() {
    for (points, down) in [(infrared(0.95, 0.0, -1.0), true), (infrared(0.02, 0.0, 1.0), false)] {
        for unit in ["", "##YUNITS=ARBITRARY UNITS\n"] {
            let (b, spectrum) = made(&format!("{IR}{unit}"), &points);
            assert_eq!(points_down(&b, &spectrum), down);
            assert!(assumed(&spectrum), "{:?}", spectrum.remarks);
            let way = if down { "down was assumed" } else { "up was assumed" };
            assert!(spectrum.remarks.iter().any(|r| r.contains(way)), "{:?}", spectrum.remarks);
        }
    }
}

/// ChemStation writes the variance of each point as a second block, in the same words as a spectrum.
#[test]
fn the_variance_of_a_measurement_is_not_offered_as_a_spectrum() {
    let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spectro-io/tests/data/jcamp/uv-chemstation");
    let (b, spectrum) = open(&sample.join("BM_CLEAN_GLASS.TXT"));
    assert_eq!(b.app.state().unwrap().all::<Spectrum>().count(), 1);
    assert_eq!(spectrum.versions.len(), 1, "{:?}", spectrum.versions);
    assert!(spectrum.remarks.iter().any(|r| r == "vertical axis: absorbance"), "{:?}", spectrum.remarks);
    assert!(spectrum.remarks.iter().any(|r| r.contains("variance")), "{:?}", spectrum.remarks);
    assert!(!points_down(&b, &spectrum));
}

/// The four curves of the NIST WebBook themselves, where they were fetched (`uv-nist-…` in `testdata/manifest.json`).
#[test]
fn bands_of_the_curves_of_the_nist_webbook() {
    let mut failed = false;
    let Some(root) = std::env::var_os("AILSA_DESK_TESTDATA").map(PathBuf::from) else { return };
    for (name, file) in
        [("benzene", "C71432"), ("nitrobenzene", "C98953"), ("naphthalene", "C91203"), ("anthracene", "C120127")]
    {
        let name_of_file = format!("uv-nist-{name}/{file}-UVVis.jdx");
        let places = [root.join(&name_of_file), root.join("full").join(&name_of_file)];
        let found = places.into_iter().find_map(|path| Some((std::fs::read_to_string(&path).ok()?, path)));
        let Some((text, path)) = found else {
            println!("skipped, not fetched: uv-nist-{name}");
            continue;
        };
        let table = text.split("(XY..XY)").nth(1).unwrap().split("##").next().unwrap();
        let mut points: Vec<(f64, f64)> = table
            .lines()
            .filter_map(|l| l.split_once([',', ';', ' ']))
            .map(|(x, y)| (x.trim().parse().unwrap(), y.trim().parse().unwrap()))
            .collect();
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ends = |f: fn(f64, f64) -> f64, from: f64| points.iter().map(|p| p.1).fold(from, f);
        let height = ends(f64::max, f64::NEG_INFINITY) - ends(f64::min, f64::INFINITY);
        let wanted = tops(&points, 0.05);
        let (b, spectrum) = open(&path);
        assert!(!points_down(&b, &spectrum), "{name}");
        let found = searched(&b, &spectrum, 0.05, height);
        println!("{name}: {found:.1?}, wanted {wanted:.1?}, noise {:.4} of {height:.2}", spectrum.noise.unwrap());
        failed |= !close(&found, &wanted, 0.3);
        for top in &wanted {
            // Beside the marks of the search a click is refused, so each goes to a fresh project.
            let (b, spectrum) = open(&path);
            let at = clicked(&b, &spectrum, *top);
            // On a flat top any of its points will do.
            let height_at =
                |x: f64| points.iter().min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs())).unwrap().1;
            assert!(
                (at - top).abs() < 1.3 && height_at(at) >= height_at(*top),
                "{name}: a click at {top} goes to {at}"
            );
        }
    }
    assert!(!failed, "see the lists above");
}
