//! Runs parts of the crate on plain numbers, for comparisons with other programs.
//!
//! ```text
//! arrays dump <file or folder> <time|frequency> <case>   read with spectro-io, write as a case
//! arrays process <case> <recipe.json> <out>   transform, write the spectrum
//! arrays auto <case> <recipe.json> <out>      the same with automatic phases, printed as JSON
//! arrays peaks <case>                         peaks of a 1D spectrum as JSON
//! arrays multiplets <case> <gap in Hz>        ranges, areas and patterns of a 1D spectrum, one JSON line each
//! arrays svg <case> <first level> <out.svg>   contour lines, first level in standard deviations of the noise
//! arrays free <case> <options>                cross-peaks of a 2D spectrum as JSON
//! arrays guided <case> <guide.json>           cross-peaks at known positions; the file holds [guide, options]
//! ```
//!
//! A case is a folder with `meta.json` (`axes`, `experiment`) and `re.f64`, optionally `im.f64` (little-endian).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde::{Deserialize, Serialize};
use spectro_dsp::cross_peaks::{self, CrossOptions, Guide};
use spectro_dsp::integrals;
use spectro_dsp::multiplets::{self, MultipletOptions};
use spectro_dsp::peaks::{self, PeakOptions};
use spectro_dsp::{Recipe, Unphased, autophase, contours, noise, process};
use spectro_io::{Axis, Block, Dataset, Domain, Experiment};
use std::path::Path;
use std::time::Instant;

#[derive(Serialize, Deserialize)]
struct Meta {
    axes: Vec<Axis>,
    experiment: Experiment,
}

fn numbers(path: &Path) -> Vec<f64> {
    let bytes = std::fs::read(path).unwrap();
    bytes.as_chunks().0.iter().map(|b| f64::from_le_bytes(*b)).collect()
}

fn store(path: &Path, values: &[f64]) {
    std::fs::write(path, values.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
}

fn load(folder: &Path) -> Dataset {
    let meta: Meta = serde_json::from_slice(&std::fs::read(folder.join("meta.json")).unwrap()).unwrap();
    let im = folder.join("im.f64");
    let block = Block { re: numbers(&folder.join("re.f64")), im: im.exists().then(|| numbers(&im)) };
    Dataset::new(meta.axes, block, meta.experiment)
}

fn save(folder: &Path, data: &Dataset) {
    std::fs::create_dir_all(folder).unwrap();
    store(&folder.join("re.f64"), &data.block.re);
    if let Some(im) = &data.block.im {
        store(&folder.join("im.f64"), im);
    }
    let meta = Meta { axes: data.axes.clone(), experiment: data.experiment.clone() };
    std::fs::write(folder.join("meta.json"), serde_json::to_vec_pretty(&meta).unwrap()).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["dump", path, domain, out] => {
            let source = spectro_io::source::open(path.as_ref()).unwrap();
            let wanted = if *domain == "time" { Domain::Time } else { Domain::Frequency };
            let scan = spectro_io::scan(source.as_ref());
            let find = scan.finds.iter().find(|f| f.domain == wanted).expect("nothing of this kind in the source");
            save(Path::new(out), &spectro_io::read(source.as_ref(), find).unwrap());
        }
        ["process", case, recipe, out] => {
            let data = load(Path::new(case));
            let recipe: Recipe = serde_json::from_slice(&std::fs::read(recipe).unwrap()).unwrap();
            let start = Instant::now();
            let result = process(&data, &recipe).unwrap();
            eprintln!("{:.1} ms", start.elapsed().as_secs_f64() * 1e3);
            save(Path::new(out), &result);
        }
        ["auto", case, recipe, out] => {
            let data = load(Path::new(case));
            let mut recipe: Recipe = serde_json::from_slice(&std::fs::read(recipe).unwrap()).unwrap();
            let spectrum = Unphased::new(&data, &recipe).unwrap();
            let start = Instant::now();
            let phases = autophase::find(&spectrum, &recipe).unwrap();
            eprintln!("{:.1} ms", start.elapsed().as_secs_f64() * 1e3);
            println!("{}", serde_json::to_string(&phases).unwrap());
            phases.apply(&mut recipe);
            save(Path::new(out), &spectrum.phased(&recipe).unwrap());
        }
        ["peaks", case] => {
            let found = peaks::pick(&load(Path::new(case)), &PeakOptions::default()).unwrap();
            println!("{}", serde_json::to_string(&found).unwrap());
        }
        ["multiplets", case, gap] => {
            let data = load(Path::new(case));
            let found = peaks::pick(&data, &PeakOptions { min_snr: 20.0, ..PeakOptions::default() }).unwrap();
            for (from, to) in peaks::ranges(&data, &found, gap.parse().unwrap()).unwrap() {
                let area = integrals::integrate(&data, from, to, integrals::Correction::None).unwrap().area;
                let start = Instant::now();
                let m = multiplets::analyse(&data, from, to, &MultipletOptions::default()).unwrap();
                let ms = start.elapsed().as_secs_f64() * 1e3;
                println!("{}", serde_json::to_string(&(from, to, area, ms, m)).unwrap());
            }
        }
        ["guided", case, guide] => {
            let (guide, options): (Guide, CrossOptions) =
                serde_json::from_slice(&std::fs::read(guide).unwrap()).unwrap();
            let data = load(Path::new(case));
            let start = Instant::now();
            let found = cross_peaks::guided(&data, &guide, &options).unwrap();
            eprintln!("{:.1} ms", start.elapsed().as_secs_f64() * 1e3);
            println!("{}", serde_json::to_string(&found).unwrap());
        }
        ["free", case, options] => {
            let options: CrossOptions = serde_json::from_str(options).unwrap();
            let found = cross_peaks::pick(&load(Path::new(case)), &options).unwrap();
            println!("{}", serde_json::to_string(&found).unwrap());
        }
        ["svg", case, first, out] => {
            let data = load(Path::new(case));
            let start = Instant::now();
            let noise = noise::matrix(&data).unwrap().overall;
            let levels = contours::levels(&noise, first.parse().unwrap(), 1.6, 12, true);
            let found = contours::of(&data, &levels).unwrap();
            let (rows, columns) = (data.axes[0].size as f32, data.axes[1].size as f32);
            let place = |p: [f32; 2]| [p[0] / columns * 1200.0, p[1] / rows * 900.0];
            let mut svg = String::from(
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1200 900'><rect width='1200' height='900' fill='white'/>",
            );
            for level in &found.levels {
                let colour = if level.value > noise.offset { "#1b4f8f" } else { "#b3261e" };
                let d = contours::svg_path(&level.lines, 0.2, place);
                svg += &format!("<path d='{d}' fill='none' stroke='{colour}' stroke-width='0.7'/>");
            }
            svg += "</svg>";
            eprintln!("{:.1} ms, {} kB", start.elapsed().as_secs_f64() * 1e3, svg.len() / 1024);
            std::fs::write(out, svg).unwrap();
        }
        _ => {
            eprintln!(
                "usage: arrays process|auto|peaks|multiplets|free|guided|svg <case> ... (see the head of the source)"
            );
            std::process::exit(2);
        }
    }
}
