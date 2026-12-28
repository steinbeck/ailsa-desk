//! Prints NMReDATA records as JSON and writes them again, for comparison with an independent reader
//! (`tools/verify/check_nmredata.py`).
//!
//! `nmredata <file, folder or archive> [<output folder>]`: one line of JSON per record; the records are written to the
//! folder as `<n>.nmredata.sdf`.

use serde_json::json;
use spectro_io::formats::nmredata;
use spectro_io::{FindStatus, Format};
use std::io::Write;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("usage: nmredata <file, folder or archive> [<output folder>]")?;
    let target = args.next();
    let source = spectro_io::source::open(Path::new(&path))?;
    let mut out = std::io::stdout().lock();
    let finds = spectro_io::scan(source.as_ref()).finds.into_iter().filter(|f| f.format == Format::NmreData);
    for (n, find) in finds.enumerate() {
        if let FindStatus::Damaged { error } = &find.status {
            writeln!(out, "{}", json!({ "path": find.path, "part": find.part, "error": error }))?;
            continue;
        }
        let record = nmredata::open(source.as_ref(), &find)?;
        let spectra: Vec<_> = record.spectra.iter().map(|s| s.find_spectrum(source.as_ref(), &find.path)).collect();
        let written = record.to_sdf();
        if let (Some(target), Ok(text)) = (&target, &written) {
            std::fs::create_dir_all(target)?;
            std::fs::write(Path::new(target).join(format!("{n}.nmredata.sdf")), text)?;
        }
        let line = json!({
            "path": find.path,
            "part": find.part,
            "record": record,
            "level": record.level(),
            "heavy_atoms": record.heavy_atoms(),
            "correlations": record.correlations(),
            "found_spectra": spectra,
            "not_writable": written.err().map(|e| e.to_string()),
        });
        writeln!(out, "{line}")?;
    }
    Ok(())
}
