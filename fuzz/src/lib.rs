//! What all fuzz targets have in common.

use spectro_io::Format;
use spectro_io::formats::{mzml, nmredata};
use spectro_io::source::{Limits, MemorySource};

/// Scans and reads everything in the given files and checks what must hold for any content.
pub fn exercise(files: impl IntoIterator<Item = (&'static str, Vec<u8>)>) {
    let limits = Limits { points: 1 << 16, ..Limits::default() };
    let files = files.into_iter().map(|(name, bytes)| (name.to_owned(), bytes));
    let source = MemorySource::new("fuzz", files).with_limits(limits);
    for find in spectro_io::scan(&source).finds {
        if find.format == Format::NmreData
            && let Ok(record) = nmredata::open(&source, &find)
        {
            exercise_record(&record);
            record.spectra.iter().for_each(|s| drop(s.find_spectrum(&source, &find.path)));
        }
        if find.format == Format::MzMl
            && let Ok(run) = mzml::Run::open(&source, &find.path)
        {
            (0..run.spectra.len().min(4)).for_each(|index| drop(run.spectrum(&source, index)));
        }
        if let Ok(data) = spectro_io::read(&source, &find) {
            assert!(data.is_consistent());
            assert!(data.block.re.len() <= limits.points);
        }
    }
}

/// What the app asks of a record; if it can be written, it has to be readable again with the same content.
fn exercise_record(record: &nmredata::Record) {
    let _ = (record.heavy_atoms(), record.correlations());
    let Ok(text) = record.to_sdf() else { return };
    let again = nmredata::parse(&text).expect("a written record is readable");
    assert_eq!(again.assignment.len(), record.assignment.len());
    assert_eq!(again.structure.atoms.len(), record.structure.atoms.len());
    assert_eq!(again.spectra.len(), record.spectra.len());
    // Numbers are rounded once; the second time nothing may change.
    assert_eq!(again.to_sdf().expect("writable again"), text);
}

/// Splits one input into several files at the separator `\n--\n`, for formats that consist of several files. Missing parts
/// are left out.
pub fn split(data: &[u8], names: &[&'static str]) -> Vec<(&'static str, Vec<u8>)> {
    const SEPARATOR: &[u8] = b"\n--\n";
    let mut rest = Some(data);
    let mut files = Vec::new();
    for &name in names {
        let Some(bytes) = rest else { break };
        let cut = bytes.windows(SEPARATOR.len()).position(|w| w == SEPARATOR);
        let (part, tail) = match cut {
            Some(at) => (&bytes[..at], Some(&bytes[at + SEPARATOR.len()..])),
            None => (bytes, None),
        };
        if !part.is_empty() {
            files.push((name, part.to_vec()));
        }
        rest = tail;
    }
    files
}
