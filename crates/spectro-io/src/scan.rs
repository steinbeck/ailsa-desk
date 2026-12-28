//! Finding out what a source contains.

use crate::data::{Dataset, Domain};
use crate::error::{Error, Result};
use crate::experiment::Experiment;
use crate::source::Source;
use serde::{Deserialize, Serialize};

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
    /// Folder or file inside the source.
    pub path: String,
    /// Which part of it: `pdata/1`, `fid`, `block 2`, `scan 17`; empty if there is only one.
    pub part: String,
    /// Finds with the same group are versions of the same measurement (raw data, processed data 1, 2, ...).
    pub group: String,
    pub domain: Domain,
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

/// Lists everything recognisable in a source. Never fails as a whole: damaged parts appear as [`FindStatus::Damaged`].
pub fn scan(source: &dyn Source) -> Scan {
    let ignored = source.entries().iter().map(|e| e.path.clone()).collect();
    Scan { finds: Vec::new(), ignored }
}

/// Reads one find completely.
pub fn read(_source: &dyn Source, find: &Find) -> Result<Dataset> {
    Err(Error::unsupported(&find.path, "no reader for this format yet"))
}
