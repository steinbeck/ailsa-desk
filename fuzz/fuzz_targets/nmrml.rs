#![no_main]
//! A single nmrML file.

use ailsa_desk_fuzz::exercise;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| exercise([("spectrum.nmrML", data.to_vec())]));
