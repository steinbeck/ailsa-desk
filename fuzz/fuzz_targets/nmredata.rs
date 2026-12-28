#![no_main]
libfuzzer_sys::fuzz_target!(|data: &[u8]| ailsa_desk_fuzz::nmredata(data));
