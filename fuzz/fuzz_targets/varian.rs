#![no_main]
//! Varian folder: parameters as text, then the raw data.

use ailsa_desk_fuzz::{exercise, split};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut files = split(data, &["a.fid/procpar", "a.fid/fid"]);
    // Heads whose numbers fit together are too rare among random bytes: derive the dependent ones.
    if let Some((_, fid)) = files.get_mut(1)
        && let Some(head) = fid.first_chunk_mut::<32>()
        && head[24] & 1 == 0
    {
        let number = |at: usize| i32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let bytes = if number(12) & 1 == 0 { 2 } else { 4 };
        let trace = number(8).wrapping_mul(bytes);
        let block = trace.wrapping_mul(number(4)).wrapping_add(28);
        for (at, value) in [(12, bytes), (16, trace), (20, block)] {
            head[at..at + 4].copy_from_slice(&value.to_be_bytes());
        }
        head[27] &= !2;
    }
    exercise(files);
});
