//! The readers of measured data.

use spectro_io::Format;
use spectro_io::formats::{mzml, nmredata};
use spectro_io::source::{Limits, MemorySource};

/// Scans and reads everything in the given files and checks what must hold for any content.
fn exercise(files: impl IntoIterator<Item = (&'static str, Vec<u8>)>) {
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
fn split(data: &[u8], names: &[&'static str]) -> Vec<(&'static str, Vec<u8>)> {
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

const BRUKER_FILES: &[&str] = &["1/acqus", "1/acqu2s", "1/pdata/1/procs", "1/pdata/1/proc2s", "1/nuslist"];

/// Bruker folder: parameter files as text, then raw and processed data.
pub fn bruker(data: &[u8]) {
    // The binary files are taken from the end, because random bytes rarely contain a separator.
    let (head, tail) = data.split_at(data.len() - data.len().min(256));
    let mut files = split(head, BRUKER_FILES);
    for name in ["1/fid", "1/ser", "1/pdata/1/1r", "1/pdata/1/1i", "1/pdata/1/2rr", "1/pdata/1/2ir"] {
        files.push((name, tail.to_vec()));
    }
    exercise(files);
}

/// A single JCAMP-DX file.
pub fn jcamp(data: &[u8]) {
    exercise([("spectrum.dx", data.to_vec())]);
}

/// A single JEOL Delta file.
pub fn jeol(data: &[u8]) {
    // The reader looks at nothing without the magic number.
    let mut file = b"JEOL.NMR".to_vec();
    file.extend(data.strip_prefix(b"JEOL.NMR").unwrap_or(data));
    exercise([("spectrum.jdf", file)]);
}

/// A single mzML file, plain or packed with gzip.
pub fn mzml(data: &[u8]) {
    exercise([("run.mzML", data.to_vec())]);
}

/// A single SD file with NMReDATA tags; what can be written has to come back the same.
pub fn nmredata(data: &[u8]) {
    exercise([("record.nmredata.sdf", data.to_vec())]);
}

/// A single nmrML file.
pub fn nmrml(data: &[u8]) {
    exercise([("spectrum.nmrML", data.to_vec())]);
}

/// A single NMRPipe file.
pub fn nmrpipe(data: &[u8]) {
    // The reader looks at nothing without the mark of the byte order in the third number.
    let mut file = data.to_vec();
    if let Some(start) = file.first_chunk_mut::<12>() {
        let mark = if start[1] & 1 == 0 { 2.345f32.to_le_bytes() } else { 2.345f32.to_be_bytes() };
        start[..4].fill(0);
        start[8..].copy_from_slice(&mark);
    }
    exercise([("spectrum.ft2", file)]);
}

/// Varian folder: parameters as text, then the raw data.
pub fn varian(data: &[u8]) {
    let mut files = split(data, &["a.fid/procpar", "a.fid/fid"]);
    // Heads whose numbers fit together are too rare among random bytes: derive the dependent ones.
    if let Some((_, fid)) = files.get_mut(1)
        && let Some(head) = fid.first_chunk_mut::<32>()
        && head[24] & 1 == 0
    {
        let number = |at: usize| i32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let bytes = if number(12) & 1 == 0 { 2 } else { 4 };
        let trace = number(8).wrapping_mul(bytes);
        let block = trace.wrapping_mul(number(4)).wrapping_add(28);
        for (at, value) in [(12, bytes), (16, trace), (20, block)] {
            head[at..at + 4].copy_from_slice(&value.to_be_bytes());
        }
        head[27] &= !2;
    }
    exercise(files);
}

const VENDOR_NAMES: &[&str] = &[
    "a.mnova",
    "a.esp",
    "a.raw",
    "a.wiff",
    "a.lcd",
    "a.tnt",
    "a.0",
    "a.spa",
    "a.sp",
    "a.spc",
    "a.jws",
    "a.dsw",
    "a.zip",
    "a",
    "a.raw/_FUNC001.DAT",
    "a.d/AcqData/MSScan.bin",
    "a.d/analysis.tdf",
    "a/acqu.par",
];

/// Recognising files of other programs: the first byte chooses the name, the rest is the content.
pub fn vendor(data: &[u8]) {
    let Some((first, content)) = data.split_first() else { return };
    exercise([(VENDOR_NAMES[usize::from(*first) % VENDOR_NAMES.len()], content.to_vec())]);
}

/// A ZIP archive: names, sizes and contents may say anything.
pub fn archive(data: &[u8]) {
    let limits = Limits { points: 1 << 16, file_bytes: 1 << 20, total_bytes: 1 << 22, entries: 1000, depth: 8 };
    let file = tempfile::NamedTempFile::new().expect("a temporary file");
    std::fs::write(file.path(), data).expect("room for it");
    let Ok(source) = spectro_io::source::open_with(file.path(), limits) else { return };
    for entry in source.entries() {
        assert!(!entry.path.starts_with('/') && entry.path.split('/').all(|p| p != ".." && !p.is_empty()));
        assert!(source.head(&entry.path, 100).is_ok_and(|b| b.len() <= 100) || source.read(&entry.path).is_err());
        if let Ok(bytes) = source.read(&entry.path) {
            assert!(bytes.len() as u64 <= limits.file_bytes);
        }
    }
    for find in spectro_io::scan(&*source).finds {
        let _ = spectro_io::read(&*source, &find);
    }
}
