#![no_main]
//! Recognising files of other programs: the first byte chooses the name, the rest is the content.

use ailsa_desk_fuzz::exercise;
use libfuzzer_sys::fuzz_target;

const NAMES: &[&str] = &[
    "a.mnova",
    "a.esp",
    "a.raw",
    "a.wiff",
    "a.lcd",
    "a.tnt",
    "a.0",
    "a.spa",
    "a.sp",
    "a.spc",
    "a.jws",
    "a.dsw",
    "a.zip",
    "a",
    "a.raw/_FUNC001.DAT",
    "a.d/AcqData/MSScan.bin",
    "a.d/analysis.tdf",
    "a/acqu.par",
];

fuzz_target!(|data: &[u8]| {
    let Some((first, content)) = data.split_first() else { return };
    exercise([(NAMES[usize::from(*first) % NAMES.len()], content.to_vec())]);
});
