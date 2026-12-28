//! Everything the fuzzers found worth keeping, with an ordinary compiler and on every system: no input may bring a target
//! down, and none may take long.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ailsa_desk_fuzz::TARGETS;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

/// Generous, because the computers that test are busy and the build is not optimised.
const LONGEST: Duration = Duration::from_secs(60);

#[test]
fn nothing_in_the_corpus_does_harm() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus");
    for (name, target) in TARGETS {
        let file = std::fs::File::open(folder.join(format!("{name}.zip"))).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut archive = zip::ZipArchive::new(file).unwrap();
        assert!(archive.len() > 10, "{name}: a corpus of {} files", archive.len());
        let began = Instant::now();
        for i in 0..archive.len() {
            let mut input = Vec::new();
            let mut item = archive.by_index(i).unwrap();
            let which = format!("{name}: {}", item.name().unwrap());
            item.read_to_end(&mut input).unwrap();
            let one = Instant::now();
            if std::panic::catch_unwind(|| target(&input)).is_err() {
                panic!("{which} brings the target down");
            }
            assert!(one.elapsed() < LONGEST, "{which} takes {:?}", one.elapsed());
        }
        println!("{name}: {} inputs in {:?}", archive.len(), began.elapsed());
    }
}
