//! Reads every spectrum of an mzML file, for comparison with independent readers (`tools/verify/check_mzml.py`).
//!
//! `mzml <file> <output file>`: prints the table of contents as JSON, one line per spectrum after a first line about the
//! run, and writes the points as 64-bit little-endian numbers: for each spectrum all m/z values, then all intensities.

use serde_json::json;
use spectro_io::formats::mzml::Run;
use std::io::Write;
use std::path::Path;
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let (path, target) = (args.next(), args.next());
    let (Some(path), Some(target)) = (path, target) else { return Err("usage: mzml <file> <output file>".into()) };
    let source = spectro_io::source::open(Path::new(&path))?;
    let file = source.entries().iter().find(|e| e.path.to_lowercase().contains(".mzml")).ok_or("no mzML file")?;
    let start = Instant::now();
    let run = Run::open(source.as_ref(), &file.path)?;
    let seconds = start.elapsed().as_secs_f64();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut points = std::io::BufWriter::new(std::fs::File::create(target)?);
    let head = json!({ "spectra": run.spectra.len(), "instrument": run.instrument, "date": run.date,
        "remarks": run.remarks, "seconds": seconds });
    writeln!(out, "{head}")?;
    for (index, info) in run.spectra.iter().enumerate() {
        match run.spectrum(source.as_ref(), index) {
            Ok(spectrum) => {
                for value in spectrum.x.iter().chain(&spectrum.intensity) {
                    points.write_all(&value.to_le_bytes())?;
                }
                writeln!(out, "{}", json!({ "info": info, "points": spectrum.x.len(), "remarks": spectrum.remarks }))?;
            }
            Err(error) => writeln!(out, "{}", json!({ "info": info, "points": 0, "error": error }))?,
        }
    }
    points.flush()?;
    Ok(out.flush()?)
}
