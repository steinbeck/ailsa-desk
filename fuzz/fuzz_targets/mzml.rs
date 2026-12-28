#![no_main]
//! A single mzML file, plain or packed with gzip.

use ailsa_desk_fuzz::exercise;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| exercise([("run.mzML", data.to_vec())]));
