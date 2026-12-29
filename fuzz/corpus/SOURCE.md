# Where these inputs come from

The archives hold small, altered fragments: inputs that a fuzzer made from the samples in `crates/*/tests/data` and from requests and
files written in `tools/fuzz.py`. They are test material for the readers, not measurements, and most of them are damaged on purpose.

- Source: the samples in `crates/*/tests/data`. Each folder there has a `SOURCE.md` with address, authors, licence and changes.
- Licence: that of the sample a fragment was made from, CC0 or CC BY 4.0. What `tools/fuzz.py` writes itself is under the MIT licence of
  this repository.
- Changes: cut, joined, reduced and altered at random by libFuzzer (`tools/fuzz.py keep`).
