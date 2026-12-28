#![no_main]
//! Bruker folder: parameter files as text, then raw and processed data.

use ailsa_desk_fuzz::{exercise, split};
use libfuzzer_sys::fuzz_target;

const FILES: &[&str] = &["1/acqus", "1/acqu2s", "1/pdata/1/procs", "1/pdata/1/proc2s", "1/nuslist"];

fuzz_target!(|data: &[u8]| {
    // The binary files are taken from the end, because random bytes rarely contain a separator.
    let (head, tail) = data.split_at(data.len() - data.len().min(256));
    let mut files = split(head, FILES);
    for name in ["1/fid", "1/ser", "1/pdata/1/1r", "1/pdata/1/1i", "1/pdata/1/2rr", "1/pdata/1/2ir"] {
        files.push((name, tail.to_vec()));
    }
    exercise(files);
});
