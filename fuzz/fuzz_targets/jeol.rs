#![no_main]
//! A single JEOL Delta file.

use ailsa_desk_fuzz::exercise;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // The reader looks at nothing without the magic number.
    let mut file = b"JEOL.NMR".to_vec();
    file.extend(data.strip_prefix(b"JEOL.NMR").unwrap_or(data));
    exercise([("spectrum.jdf", file)]);
});
