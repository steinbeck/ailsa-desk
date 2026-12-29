//! Real spectra for the tests: where they are, and what happens where they are not.
//!
//! The files are named in `testdata/manifest.json` and fetched by `tools/testdata/fetch.py`; `$AILSA_DESK_TESTDATA` says where they
//! lie. What is missing is skipped with a note. With `AILSA_DESK_REQUIRE_TESTDATA=1` a missing dataset of the subset `measuring` is an
//! error, so that a run that compared nothing cannot look like a success.
#![allow(dead_code)]

use spectro_dsp::{Recipe, Unphased, autophase};
use spectro_io::source::Source;
use spectro_io::{Dataset, Domain};
use std::path::{Path, PathBuf};

fn in_repository(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)
}

/// The example that comes with the app is one of the measurements. It lacks the 2D spectra of the vendor.
const EXAMPLE: &str = "porella-07";

/// Whether a run without this dataset may pass.
fn is_required(id: &str) -> bool {
    let asked = std::env::var_os("AILSA_DESK_REQUIRE_TESTDATA").is_some_and(|v| v == "1");
    asked && {
        let manifest = std::fs::read_to_string(in_repository("testdata/manifest.json")).unwrap();
        let manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        let sets = manifest["datasets"].as_array().unwrap();
        sets.iter().any(|d| d["id"] == id && d["subsets"].as_array().unwrap().iter().any(|s| s == "measuring"))
    }
}

/// Folder of a dataset.
pub fn folder(id: &str) -> Option<PathBuf> {
    let root = std::env::var_os("AILSA_DESK_TESTDATA").map(PathBuf::from);
    let found = root.and_then(|root| [root.join(id), root.join("full").join(id)].into_iter().find(|p| p.is_dir()));
    if found.is_none() && id != EXAMPLE {
        assert!(!is_required(id), "{id} is missing: tools/testdata/fetch.py --subset measuring");
        eprintln!("skipped: no test data {id}");
    }
    found
}

/// A dataset, and the path of an experiment in it.
pub fn open(id: &str, experiment: &str) -> Option<(Box<dyn Source>, String)> {
    match folder(id) {
        Some(folder) => Some((spectro_io::source::open(&folder).unwrap(), experiment.to_owned())),
        None if id == EXAMPLE => {
            let archive = in_repository("resources/example/example-1.zip");
            Some((spectro_io::source::open(&archive).unwrap(), format!("Example 1/{experiment}")))
        }
        None => None,
    }
}

/// One part of an experiment: its raw data or its first processed spectrum. Files are named by themselves. None if the dataset is
/// missing, or if it is the example that comes with the app and lacks this part.
pub fn read(id: &str, experiment: &str, domain: Domain) -> Option<Dataset> {
    let (source, path) = open(id, experiment)?;
    let scan = spectro_io::scan(source.as_ref());
    // beside a 2D measurement may lie the last 1D scan of its set-up
    let find = scan.finds.iter().filter(|f| f.path == path && f.domain == domain).max_by_key(|f| f.dimensions);
    let Some(find) = find else {
        assert!(id == EXAMPLE, "{id}/{experiment}: no {domain:?} data in a dataset that should have them");
        eprintln!("skipped: the example that comes with the app has no processed {experiment}");
        return None;
    };
    Some(spectro_io::read(source.as_ref(), find).unwrap_or_else(|e| panic!("{id}/{experiment}: {e}")))
}

/// Raw data and the vendor's spectrum of one experiment.
pub fn both(id: &str, experiment: &str) -> Option<(Dataset, Dataset)> {
    read(id, experiment, Domain::Time).zip(read(id, experiment, Domain::Frequency))
}

/// Own spectrum with the usual settings and automatic phases, as the app makes it. None if no signal stands out.
pub fn usual(raw: &Dataset) -> Option<(Dataset, autophase::AutoPhase)> {
    let mut recipe = Recipe::suggest(raw).unwrap();
    let spectrum = Unphased::new(raw, &recipe).unwrap();
    let phases = match autophase::find(&spectrum, &recipe) {
        Err(spectro_dsp::Error::NoSignal) => return None,
        found => found.unwrap(),
    };
    phases.apply(&mut recipe);
    Some((spectrum.phased(&recipe).unwrap(), phases))
}
