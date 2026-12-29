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

## Known structures

`known/known.txt` holds 340 problems made from 170 known structures with 4 to 20 heavy atoms: 130 from PubChem, drawn by a
fixed rule, and 40 common compounds chosen for what is rare among those (nitro and ammonium groups, N-oxide, azide,
sulfoxide and sulfone, phosphate, boron, silicon, alkyne, allene, nitrile, cages, high symmetry). RDKit computes their ideal
correlations. Each structure comes once as it is and once in a variation: correlations of exchangeable protons, a coupling
over four bonds with a reach of its own or under a tolerance, protons that may sit on either of two atoms, open hydrogen
counts, rules with fragments and forbidden rings, or a third of the correlations missing.

1. `cargo test -p case-engine --test known` asks for each problem whether the structure is a solution (with all bonds given)
   and whether a complete search finds it. About 25 searches reach the limit of 5000 solutions and prove only the first.
2. `known/check_known.py` tests every solution against every condition. It uses RDKit and none of our code. CI runs it on Linux.

```
AILSA_DESK_LSD=<archive>/bin/lsd AILSA_DESK_KNOWN_OUT=$PWD/solutions.txt cargo test -p case-engine --test known
python tests/engines/known/check_known.py tests/engines/known/known.txt solutions.txt
```

`known/make_known.py` writes `known.txt` again; its first lines say where the structures come from.

## Small problems with their complete answer

`known/complete.txt` holds 1,280 problems of three to eight heavy atoms, most with several equal O, N, S or halogen atoms: correlations
(also of OH and NH, also with a proton on one of several atoms), rules, bonds, fragments with given atoms, equivalent atoms, a tolerance
for long couplings. `make_complete.py` takes every isomer from Surge, tries every numbering of its atoms against every entry with
code of its own, and writes down all isomers that fit. LSD and our code have no part in it.

`cargo test -p case-engine --test known` requires exactly these isomers, and among the assignments the one the entries were made from.

More of them, with other dice:

```
python tests/engines/known/make_complete.py <archive>/bin/surge 7 500 > more.txt
AILSA_DESK_LSD=<archive>/bin/lsd AILSA_DESK_COMPLETE=$PWD/more.txt cargo test --release -p case-engine --test known small
```

## Fragments in structures

`known/fragments.txt`: 52 structures, those with alternating double bonds in every way to draw them, and for each which of 59 fragments
with bond orders it contains. `make_fragments.py` lists the placements of the double bonds and lets RDKit look in each of them.
`cargo test -p case-engine --test fragments` needs no engine.
