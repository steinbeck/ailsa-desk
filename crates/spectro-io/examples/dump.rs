//! Prints what the readers find in a source, for comparison with independent readers (`tools/verify/compare_readers.py`).
//!
//! `dump <path>` lists the finds as JSON. `dump <path> <folder>` also reads each of them and writes `<n>.json` (axes,
//! experiment, remarks or the error) and `<n>.f64` (64-bit little-endian numbers: real part, then imaginary part, then x
//! values, as far as present) into the folder.

use serde_json::json;
use std::io::Write;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("usage: dump <folder, archive or file> [<output folder>]")?;
    let target = args.next();
    let source = spectro_io::source::open(Path::new(&path))?;
    let scan = spectro_io::scan(source.as_ref());
    writeln!(std::io::stdout(), "{}", serde_json::to_string_pretty(&scan)?)?;
    let Some(target) = target else { return Ok(()) };
    let target = Path::new(&target);
    std::fs::create_dir_all(target)?;
    for (n, find) in scan.finds.iter().enumerate() {
        let head = match spectro_io::read(source.as_ref(), find) {
            Ok(data) => {
                let mut out = std::io::BufWriter::new(std::fs::File::create(target.join(format!("{n}.f64")))?);
                let parts = [Some(&data.block.re), data.block.im.as_ref(), data.x.as_ref()];
                for value in parts.into_iter().flatten().flatten() {
                    out.write_all(&value.to_le_bytes())?;
                }
                out.flush()?;
                json!({
                    "find": find,
                    "axes": data.axes,
                    "experiment": data.experiment,
                    "remarks": data.remarks,
                    "has_im": data.block.im.is_some(),
                    "has_x": data.x.is_some(),
                })
            }
            Err(error) => json!({ "find": find, "error": error }),
        };
        std::fs::write(target.join(format!("{n}.json")), serde_json::to_string_pretty(&head)?)?;
    }
    Ok(())
}
