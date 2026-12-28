#![no_main]
//! A single SD file with NMReDATA tags; what can be written has to come back the same.

use ailsa_desk_fuzz::exercise;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| exercise([("record.nmredata.sdf", data.to_vec())]));
