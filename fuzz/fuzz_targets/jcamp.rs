#![no_main]
//! A single JCAMP-DX file.

use ailsa_desk_fuzz::exercise;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| exercise([("spectrum.dx", data.to_vec())]));
