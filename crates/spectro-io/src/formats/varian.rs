//! Varian and Agilent folders (`fid`, `procpar`).

use crate::data::Dataset;
use crate::error::{Error, Result};
use crate::scan::Find;
use crate::source::Source;

pub fn scan(_source: &dyn Source) -> Vec<Find> {
    Vec::new()
}

pub fn read(_source: &dyn Source, find: &Find) -> Result<Dataset> {
    Err(Error::unsupported(&find.path, "Varian folders cannot be read yet"))
}
