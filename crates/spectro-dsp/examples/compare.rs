//! Compares an own spectrum with one another program made from the same measurement.
//!
//! ```text
//! compare <raw file or folder> <processed file or folder> [windows of TopSpin's kind are not known here: usual settings]
//! ```
//!
//! Prints the encoding, the phases found and, for the strongest lines of the other spectrum, the distance to the nearest line of the
//! own one in measured points.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use spectro_dsp::cross_peaks::{self, CrossOptions};
use spectro_dsp::peaks::{self, PeakOptions};
use spectro_dsp::{Recipe, Unphased, autophase, resolution};
use spectro_io::{Dataset, Domain};

fn read(path: &str, domain: Domain) -> Dataset {
    let source = spectro_io::source::open(path.as_ref()).unwrap();
    let scan = spectro_io::scan(source.as_ref());
    let find = scan.finds.iter().find(|f| f.domain == domain).unwrap_or_else(|| panic!("nothing in {path}"));
    spectro_io::read(source.as_ref(), find).unwrap()
}

/// Lines of the strongest peaks as positions, slowest dimension first.
fn lines(d: &Dataset, min_snr: f64, count: usize) -> Vec<Vec<f64>> {
    if d.axes.len() == 1 {
        let mut p = peaks::pick(d, &PeakOptions { min_snr, ..PeakOptions::default() }).unwrap();
        p.sort_by(|a, b| b.height.abs().total_cmp(&a.height.abs()));
        return p.iter().take(count).map(|p| vec![p.position]).collect();
    }
    let options = CrossOptions { min_snr, limit: count, ..CrossOptions::default() };
    let found = cross_peaks::pick(d, &options).unwrap();
    found.peaks.iter().map(|p| p.lines[0].at.to_vec()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [raw, other] = args.as_slice() else { panic!("usage: compare <raw> <processed>") };
    let (raw, other) = (read(raw, Domain::Time), read(other, Domain::Frequency));
    let mut recipe = Recipe::suggest(&raw).unwrap();
    println!("shape {:?}, encoding {:?}, {:?}", raw.shape(), raw.axes[0].encoding, raw.experiment.kind);
    let spectrum = Unphased::new(&raw, &recipe).unwrap();
    let phases = autophase::find(&spectrum, &recipe).unwrap();
    println!("{phases:?}");
    phases.apply(&mut recipe);
    let own = spectrum.phased(&recipe).unwrap();
    let measured: Vec<f64> = resolution::measured(&raw).unwrap().iter().map(|r| r.ppm.unwrap_or(r.hz)).collect();
    for (a, b) in own.axes.iter().zip(&other.axes) {
        println!(
            "own {:.3}..{:.3} {:?}, other {:.3}..{:.3}",
            a.first,
            a.value(a.size as f64),
            a.nucleus,
            b.first,
            b.value(b.size as f64)
        );
    }
    let found = lines(&own, 8.0, 400);
    for l in lines(&other, 20.0, 15) {
        let away = |f: &Vec<f64>| f.iter().zip(&l).zip(&measured).map(|((a, b), m)| (a - b) / m).collect::<Vec<f64>>();
        let size = |v: &Vec<f64>| v.iter().map(|x| x * x).sum::<f64>();
        let best = found.iter().map(away).min_by(|a, b| size(a).total_cmp(&size(b)));
        let text = |v: &[f64]| v.iter().map(|x| format!("{x:8.3}")).collect::<String>();
        println!("{}   off by {}", text(&l), best.map_or("-".into(), |b| text(&b)));
    }
}
