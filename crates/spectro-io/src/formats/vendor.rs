//! Formats that are recognised but have no free reader: the find names the program that can export them.

use crate::data::Dataset;
use crate::error::{Error, Result};
use crate::scan::Find;
use crate::source::Source;

pub fn scan(_source: &dyn Source) -> Vec<Find> {
    Vec::new()
}

pub fn read(_source: &dyn Source, find: &Find) -> Result<Dataset> {
    Err(Error::unsupported(
        &find.path,
        "this vendor format has no free reader; export the data from the program that wrote it, for example as JCAMP-DX",
    ))
}
