//! What all fuzz targets have in common.

use spectro_io::source::{Limits, MemorySource};

/// Scans and reads everything in the given files and checks what must hold for any content.
pub fn exercise(files: impl IntoIterator<Item = (&'static str, Vec<u8>)>) {
    let limits = Limits { points: 1 << 20, ..Limits::default() };
    let files = files.into_iter().map(|(name, bytes)| (name.to_owned(), bytes));
    let source = MemorySource::new("fuzz", files).with_limits(limits);
    for find in spectro_io::scan(&source).finds {
        if let Ok(data) = spectro_io::read(&source, &find) {
            assert!(data.is_consistent());
            assert!(data.block.re.len() <= limits.points);
        }
    }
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
