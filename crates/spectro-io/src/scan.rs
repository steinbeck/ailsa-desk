//! Finding out what a source contains.

use crate::bytes::{file_name, natural};
use crate::data::{Dataset, Domain};
use crate::error::{Error, ErrorKind, Result};
use crate::experiment::Experiment;
use crate::formats;
use crate::source::Source;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Bruker,
    JcampDx,
    Varian,
    Jeol,
    NmrPipe,
    NmrMl,
    NmreData,
    MzMl,
    /// Recognised, not readable: Mestrelab Mnova.
    Mnova,
    /// Recognised, not readable: ACD/Labs.
    AcdLabs,
    /// Recognised, not readable: vendor raw data of mass spectrometers.
    MassVendor,
    /// Recognised, not readable: other vendor files.
    OtherVendor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum FindStatus {
    Readable,
    /// A known format without a free reader. `product` names the program that wrote it.
    Recognised {
        product: String,
    },
    Damaged {
        error: Error,
    },
}

/// One spectrum (or one version of it) in a source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Find {
    pub format: Format,
    /// Folder or file inside the source; empty if the source itself is the folder.
    pub path: String,
    /// Which part of it: `pdata/1`, `fid`, `block 2`; empty if there is only one. Of a mass spectrometry run only the
    /// overviews are listed; any single spectrum can be read as `spectrum 17` ([`crate::formats::mzml::Run::part`]).
    pub part: String,
    /// Finds with the same group are versions of the same measurement (raw data, processed data 1, 2, ...).
    pub group: String,
    pub domain: Domain,
    /// Zero if there are no points to show: records of assignments (NMReDATA) and files that are only recognised.
    pub dimensions: u8,
    pub experiment: Experiment,
    pub status: FindStatus,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Scan {
    pub finds: Vec<Find>,
    /// Files that belong to no find, for the message "nothing usable in ...".
    pub ignored: Vec<String>,
}

/// How a format takes part. Adding a format means adding its module to [`crate::formats`] and a line here.
struct Reader {
    formats: &'static [Format],
    scan: fn(&dyn Source) -> Vec<Find>,
    read: fn(&dyn Source, &Find) -> Result<Dataset>,
}

macro_rules! reader {
    ($module:ident: $($format:ident),+) => {
        Reader { formats: &[$(Format::$format),+], scan: formats::$module::scan, read: formats::$module::read }
    };
}

const READERS: &[Reader] = &[
    reader!(bruker: Bruker),
    reader!(varian: Varian),
    reader!(jeol: Jeol),
    reader!(nmrpipe: NmrPipe),
    reader!(jcamp: JcampDx),
    reader!(nmrml: NmrMl),
    reader!(nmredata: NmreData),
    reader!(mzml: MzMl),
    reader!(vendor: Mnova, AcdLabs, MassVendor, OtherVendor),
];

/// Lists everything recognisable in a source. Never fails as a whole: damaged parts appear as [`FindStatus::Damaged`].
pub fn scan(source: &dyn Source) -> Scan {
    let mut finds: Vec<Find> = READERS.iter().flat_map(|reader| (reader.scan)(source)).collect();
    // What is empty has no content to be recognised by; its name still says what it was meant to be.
    for entry in source.entries().iter().filter(|e| e.bytes == 0) {
        let Some(format) = by_name(&entry.path) else { continue };
        finds.retain(|f| f.path != entry.path);
        finds.push(empty_file(&entry.path, format));
    }
    // Stable, so that each reader decides the order of the parts of one measurement.
    finds.sort_by(|a, b| natural(&a.path, &b.path));
    let known: HashSet<&str> = finds.iter().map(|f| f.path.as_str()).collect();
    let covered = |path: &str| {
        let folders = path.match_indices('/').map(|(i, _)| path.split_at(i).0);
        known.contains("") || known.contains(path) || folders.into_iter().any(|dir| known.contains(dir))
    };
    let ignored = source.entries().iter().filter(|e| !covered(&e.path)).map(|e| e.path.clone()).collect();
    Scan { finds, ignored }
}

/// The format of a file that is a measurement by itself, by its extension.
fn by_name(path: &str) -> Option<Format> {
    let (_, extension) = file_name(path).rsplit_once('.')?;
    Some(match extension.to_ascii_lowercase().as_str() {
        "dx" | "jdx" | "jcamp" | "jcm" | "jcampdx" => Format::JcampDx,
        "jdf" => Format::Jeol,
        "nmrml" => Format::NmrMl,
        "mzml" => Format::MzMl,
        "sdf" | "nmredata" => Format::NmreData,
        "ft" | "ft1" | "ft2" | "ft3" | "pipe" => Format::NmrPipe,
        _ => return None,
    })
}

fn empty_file(path: &str, format: Format) -> Find {
    Find {
        format,
        path: path.to_owned(),
        part: String::new(),
        group: path.to_owned(),
        domain: Domain::Frequency,
        dimensions: 1,
        experiment: Experiment::unknown(),
        status: FindStatus::Damaged { error: Error::new(ErrorKind::Truncated, path, "the file is empty") },
    }
}

/// Reads one find completely.
pub fn read(source: &dyn Source, find: &Find) -> Result<Dataset> {
    let Some(reader) = READERS.iter().find(|r| r.formats.contains(&find.format)) else {
        return Err(Error::unsupported(&find.path, "there is no reader for this format"));
    };
    let data = (reader.read)(source, find)?;
    if !data.is_consistent() {
        return Err(Error::malformed(&find.path, "the number of values does not fit the axes stated in the file"));
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_format_has_exactly_one_reader() {
        use Format::*;
        for format in
            [Bruker, JcampDx, Varian, Jeol, NmrPipe, NmrMl, NmreData, MzMl, Mnova, AcdLabs, MassVendor, OtherVendor]
        {
            assert_eq!(READERS.iter().filter(|r| r.formats.contains(&format)).count(), 1, "{format:?}");
        }
    }
}
