//! Files from anywhere: whatever they contain, the readers answer with data or with an error, never with a crash, and never
//! ask for more memory than allowed.
//!
//! The samples in `tests/data/<format>/<name>/` are damaged at random. A new format takes part by adding a sample.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use proptest::prelude::*;
use spectro_io::source::{Limits, MemorySource};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

type Files = Vec<(String, Vec<u8>)>;

static SAMPLES: LazyLock<Vec<(PathBuf, Files)>> = LazyLock::new(|| {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut samples = Vec::new();
    for format in folders(&root) {
        for sample in folders(&format) {
            let source = spectro_io::source::open(&sample).expect("sample opens");
            let files = source.entries().iter().filter(|e| e.path != "SOURCE.md");
            let files = files.map(|e| (e.path.clone(), source.read(&e.path).expect("sample is readable"))).collect();
            samples.push((sample, files));
        }
    }
    samples
});

fn folders(path: &Path) -> Vec<PathBuf> {
    let mut found: Vec<_> =
        std::fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    found.sort();
    found
}

/// Scans and reads everything; checks what must hold for any content.
fn exercise(files: Files) {
    let limits = Limits { points: 1 << 20, ..Limits::default() };
    let source = MemorySource::new("sample", files).with_limits(limits);
    for find in spectro_io::scan(&source).finds {
        if find.format == spectro_io::Format::NmreData
            && let Ok(record) = spectro_io::formats::nmredata::open(&source, &find)
        {
            let _ = (record.heavy_atoms(), record.correlations(), record.to_sdf());
            record.spectra.iter().for_each(|s| drop(s.find_spectrum(&source, &find.path)));
        }
        if let Ok(data) = spectro_io::read(&source, &find) {
            assert!(data.is_consistent(), "{} {}", find.path, find.part);
            assert!(data.block.re.len() <= limits.points, "{} {}", find.path, find.part);
        }
    }
}

#[derive(Debug, Clone)]
enum Damage {
    /// Cut the file off.
    Cut(prop::sample::Index),
    /// Overwrite bytes.
    Overwrite(prop::sample::Index, Vec<u8>),
    /// Replace a run of digits: headers with absurd sizes.
    Number(prop::sample::Index, String),
    /// Remove a piece.
    Remove(prop::sample::Index, usize),
    /// Repeat a piece.
    Repeat(prop::sample::Index, usize),
    /// The file is missing.
    Missing,
}

fn damage() -> impl Strategy<Value = Damage> {
    let place = any::<prop::sample::Index>;
    let number = prop::sample::select(vec![
        "0",
        "-1",
        "1",
        "3",
        "65535",
        "65536",
        "2147483647",
        "-2147483648",
        "4294967296",
        "18446744073709551615",
        "99999999999999999999999",
        "1e308",
        "1e-308",
        "nan",
        "inf",
        "0.0",
        "",
    ]);
    prop_oneof![
        1 => place().prop_map(Damage::Cut),
        1 => (place(), prop::collection::vec(any::<u8>(), 1..12)).prop_map(|(i, b)| Damage::Overwrite(i, b)),
        6 => (place(), number).prop_map(|(i, n)| Damage::Number(i, n.to_owned())),
        1 => (place(), 1usize..200).prop_map(|(i, n)| Damage::Remove(i, n)),
        1 => (place(), 1usize..200).prop_map(|(i, n)| Damage::Repeat(i, n)),
        1 => Just(Damage::Missing),
    ]
}

fn apply(files: &mut Files, which: prop::sample::Index, damage: &Damage) {
    if files.is_empty() {
        return;
    }
    let n = which.index(files.len());
    let bytes = &mut files[n].1;
    let len = bytes.len();
    match damage {
        Damage::Missing => {
            files.remove(n);
        }
        _ if len == 0 => {}
        Damage::Cut(at) => bytes.truncate(at.index(len)),
        Damage::Overwrite(at, new) => {
            let at = at.index(len);
            for (old, new) in bytes[at..].iter_mut().zip(new) {
                *old = *new;
            }
        }
        Damage::Number(at, new) => {
            let digit = |b: &u8| b.is_ascii_digit() || matches!(b, b'-' | b'.');
            let start = at.index(len);
            let Some(start) = bytes[start..].iter().position(digit).map(|p| p + start) else { return };
            let end = bytes[start..].iter().position(|b| !digit(b)).map_or(len, |p| p + start);
            bytes.splice(start..end, new.bytes());
        }
        Damage::Remove(at, count) => {
            let at = at.index(len);
            bytes.drain(at..(at + count).min(len));
        }
        Damage::Repeat(at, count) => {
            let at = at.index(len);
            let piece = bytes[at..(at + count).min(len)].to_vec();
            bytes.splice(at..at, piece);
        }
    }
}

#[test]
fn intact_samples_are_readable() {
    for (path, files) in SAMPLES.iter().filter(|(p, _)| !p.to_string_lossy().contains("regressions")) {
        let source = MemorySource::new("sample", files.clone());
        let finds = spectro_io::scan(&source).finds;
        assert!(!finds.is_empty(), "nothing found in {}", path.display());
        // A find without dimensions is a record of assignments and has no spectrum.
        for find in finds.iter().filter(|f| f.status == spectro_io::FindStatus::Readable && f.dimensions > 0) {
            spectro_io::read(&source, find).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        }
    }
}

#[test]
fn known_troublemakers_are_harmless() {
    for (_, files) in SAMPLES.iter() {
        exercise(files.clone());
    }
}

/// `PROPTEST_CASES` sets the number of trials for longer runs.
fn trials() -> u32 {
    std::env::var("PROPTEST_CASES").ok().and_then(|n| n.parse().ok()).unwrap_or(1500)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: trials(), max_shrink_iters: 200, ..ProptestConfig::default() })]

    #[test]
    fn damaged_samples_never_crash(
        sample in any::<prop::sample::Index>(),
        damages in prop::collection::vec((any::<prop::sample::Index>(), damage()), 1..5),
    ) {
        if SAMPLES.is_empty() {
            return Ok(());
        }
        let mut files = SAMPLES[sample.index(SAMPLES.len())].1.clone();
        for (which, damage) in &damages {
            apply(&mut files, *which, damage);
        }
        exercise(files);
    }
}
