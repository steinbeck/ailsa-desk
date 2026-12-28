#![no_main]
//! A single NMRPipe file.

use ailsa_desk_fuzz::exercise;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // The reader looks at nothing without the mark of the byte order in the third number.
    let mut file = data.to_vec();
    if let Some(start) = file.first_chunk_mut::<12>() {
        let mark = if start[1] & 1 == 0 { 2.345f32.to_le_bytes() } else { 2.345f32.to_be_bytes() };
        start[..4].fill(0);
        start[8..].copy_from_slice(&mark);
    }
    exercise([("spectrum.ft2", file)]);
});
