# Test data of the search for known compounds

- `compounds.tsv`: 296 compounds of COCONUT 2.0, December 2026 release (<https://coconut.naturalproducts.net>), released under
  [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/); Chandrasekhar et al., Nucleic Acids Res. 53, D634 (2025),
  doi:10.1093/nar/gkae1063. Their 13C shifts are **predicted** with shiftpred 1.2.0 and taken from the reference database of
  AILSA, doi:10.6084/m9.figshare.31073554, version 6. The last four compounds, marked as measured, are **invented**.
  Columns: row, name, SMILES, formula, formula as searched, InChI, InChIKey, carbon atoms, source, and the shifts as
  `atom:ppm:hydrogens:u`, where `u` marks an unsure prediction.
- `queries.json`: signals derived from these compounds, with noise, gaps and impurities.
- `expected.json`: what AILSA (<https://github.com/steinbeck/ailsa>, MIT) answers to them.

Made by `tools/lookup/against_ailsa.py`.
