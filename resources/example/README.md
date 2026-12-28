# The example

`example-1.zip` holds NMR spectra of a natural product, C14H18O2, measured at 300 MHz in CDCl3: 1H, 13C, DEPT-135, COSY,
HSQC and HMBC as raw data from a Bruker spectrometer, with the processed 1D spectra.

- Source: nmrXiv, sample S3041, project P232, https://doi.org/10.57992/nmrxiv.p232.s3041
- Author: Miguel Gilabert, National University of Tucumán, Argentina
- Licence: CC BY 4.0, https://creativecommons.org/licenses/by/4.0/
- Changes: the selective NOE experiments, the processed 2D matrices and some auxiliary files were left out; the folder was
  renamed; in four parameter files the name of the compound was removed from a comment, so that the example does not give its
  own answer away. All other files are unchanged.

The published structure is in the record at the address above. Reference values for every step of the solution are in
`crates/case-engine/tests/example.rs` and `crates/desk-app/tests/example.rs`.
