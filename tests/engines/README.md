# Checks of the structure engines

`check_engines.py` runs LSD, `outlsd` and Surge from an unpacked engine archive and compares what they do with documented
values. `compare_results.py` then requires every fact to be the same on macOS, Windows and Linux. Both run in every CI
run (`.github/workflows/engines.yml`); the same programs then serve the tests of the application.

```
pip install --require-hashes -r tests/engines/requirements.txt
python tests/engines/check_engines.py --bin <archive>/bin --results results-here.json
```

- `lsd/`: inputs written for this project from the known constitution of common compounds (ideal 2J/3J HMBC and vicinal
  COSY correlations, then thinned out). `artemisinin-open.lsd` has more than 100000 solutions and serves the tests of
  limits, stopping, killing and large files.
- `cases.json`: return code, closing line and known structure for each input.
- `expected/`: the canonical SMILES of all solutions. They come from LSD 3.5.3 built with the unchanged upstream Makefile
  (no optimisation) on macOS arm64, and a second upstream build with GCC 15 on Linux x86_64 gives the same sets. Rewrite
  them only from such a build, with `--write-expected`.

Independent references: the known structure must be among the solutions; the ring filter must keep exactly the isomers in
which RDKit finds no ring smaller than five; Surge must list the same C8H14O isomers as LSD for the same atom types; the
isomer counts of Surge are compared with OEIS A000602 (alkanes), with values derived from A000598 (alcohols and ethers) and
with the counts in the Surge article.
