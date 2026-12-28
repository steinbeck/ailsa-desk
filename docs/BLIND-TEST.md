# Blind test: protocol

Can an AI, using Ailsa-Desk, find the constitution of a compound it has not been told about? This page fixes how that is measured,
before the first run. It is not changed afterwards; a correction gets a date and a reason at the end of the page. It names no
compound, no sample and no source of a single case.

**Frozen on 2026-12-28.** No run on set A had taken place that the author of this page knew of.

## What counts as success

**At least 8 of the 10 cases in set A solved.** A case is solved if the structure on rank 1 of the final answer has the right constitution.

- One run per case. All runs are reported, with their transcripts, whatever the result.
- A run that ends early counts as not solved, whatever the reason: time or usage limit, crash, refusal by the model, lost connection.
- "No structure can be established" is an allowed answer. It counts as not solved, but is reported separately from a wrong structure.
- Reported for every case besides rank 1: the rank of the right structure if it is anywhere in the list, the length of the list, whether
  the stereochemistry was right as well, running time and usage.
- If the mark is missed, the causes are examined and reported. A second measurement uses **set B** and only that; set A is spent once
  it has been measured. Set B is used for nothing else.

## What the AI gets, and what it does not

| It gets | It does not get |
|---|---|
| the spectra of the case, raw and processed as far as the deposit has them | name, structure, or a hint at the class of compound |
| the molecular formula | the source, the sample, the laboratory, the people |
| the solvent | access to the web or to a compound or spectra database |
| the list of experiments with their type, and which are non-uniformly sampled | the keys, the grading script, this project's notes on the cases |
| the program with its engines and its 13C shift prediction | results of other runs |

The case folder contains nothing else. The computer account of the run must not be able to read the folder with the keys.

To be written into the run log **before the first run**, because this page cannot know it: version of the program, model and version, version of
the instructions given to the AI, limits for time and usage.

## How the cases were chosen

The rules were written down, and their file hashed, before a list of candidates existed. They do not ask whether a case looks solvable.

**Pool.** 1028 samples in the projects of the public repository nmrXiv that are under CC0 1.0 or CC BY 4.0.

**Stage 1, from the records.**
1. Exactly one compound with a structure that can be evaluated: one neutral molecule of C, H, N, O, S, P and halogens.
2. 10 to 25 heavy atoms.
3. In the same sample: 1H, broadband-decoupled 13C, COSY, HSQC, HMBC, and DEPT or a multiplicity-edited HSQC. The type of an
   experiment is taken from its pulse program, not from its file name.
4. 13C and all 2D spectra in the same solvent.
5. The compound occurs neither in the public test data nor in the examples of this project.

**Stage 2, from the data.**
6. All spectra can be read, and the size of the files fits their parameters.
7. Non-uniformly sampled spectra only together with the spectrum the spectrometer software reconstructed.
8. The key fits the data: the number of 13C signals lies between 0.6 and 1.6 times the number of different carbons, and the
   number of signals in the sp2 region fits the structure. Doubtful cases were looked at and decided with a written reason.

**Stage 3, by lot.** Random order with the fixed seed 20261228. A case is accepted in this order if it breaks no limit: 2 per project, 4
per depositor (8 for one collection from many laboratories), Tanimoto similarity below 0.6 to every accepted case (Morgan
fingerprint, radius 2). Those limits gave 20 cases. For the last four they were loosened in the order laid down beforehand, to a
similarity of 0.7, 3 per project and 5 per depositor. The same random generator then shuffled the 24 cases: the first ten are set A,
the next ten set B, the last four set D for development.

| | Samples |
|---|---:|
| Pool | 1028 |
| spectra missing from the set of rule 3 | 412 |
| more than 25 heavy atoms | 185 |
| structure cannot be evaluated | 76 |
| in the public test data or an example | 47 |
| salt, several molecules, or charged | 44 |
| no archive to download | 42 |
| other elements | 41 |
| neither DEPT nor edited HSQC | 39 |
| not exactly one compound | 35 |
| fewer than 10 heavy atoms | 18 |
| **left after stage 1** | **89** |
| 13C signals of the compound not distinguishable from noise | 1 |
| second compound with about a third of the intensity | 1 |
| mixture according to the depositor | 1 |
| recorded structure contradicts the spectra | 1 |
| **left after stage 2** | **85** |
| drawn | 24 |

Each sample is counted once, under the first rule it broke.

Changes made after the rules were first written, all before the final draw except the last: how signals are counted in rule 8, the second check in rule
8, the exclusion of proton-coupled 13C, and the reading that loosened limits only fill up what is missing. **After the draw**, one case
of set B was replaced by the next one in the random order, because it was closely related to an example of this project; the two
projects those examples come from were then excluded altogether. Sets A and D did not change.

## How the copies were cleaned

Neutral codes and folder names; titles, comments, audit trails, user names, paths, dates, sample names and all other free text removed from the
parameter files, from the headers, parameter tables and appendices of JEOL files, and from JCAMP-DX records. The numbers are unchanged:
every array was compared with its original. The copies were searched for names, parts of names, synonyms, people, project titles, registry
numbers and paths; every hit was looked at, none was real.

## How answers are graded

A separate script compares the answers with the keys after the runs. The AI has no part in it.

- **Measure: the first block of the standard InChIKey** (RDKit), which stands for the constitution without stereochemistry. It is computed
  from the answer and from the published structure in the same way.
- **What this measure merges.** Standard InChI treats some tautomers as the same substance, above all those that differ in a mobile hydrogen
  on N, O or S, such as an amide and its imidic acid. Two such answers count as the same, and the wrong one of the two counts as right.
  Other tautomers, such as most keto and enol forms, stay different.
- Several stereoisomers of one constitution take up one rank.
- An answer that cannot be read as SMILES takes up a rank and is never right.
- The script was tested with right answers in other notation, right answers without stereochemistry, isomers of the same formula, structures of other
  cases, unreadable text and empty lists.

## Limits of this test

- **The compounds are published.** A language model may know them, or recognise one from its formula and shifts. The test measures the AI together with what it
  remembers. To estimate that share, a control run is planned that gets only the formula and the lists of shifts, without spectra and program.
- **The shift prediction may have seen a compound.** Whether the constitution of a case occurs in the data the prediction was trained on
  (nmrshiftdb2, NMRexp) was looked up before the first run and is among the sealed files. The number of such cases is reported with the
  result.
- Ten cases give a rough figure. With 8 of 10 solved, the 95 % interval of the true rate (Wilson) runs from 49 % to 94 %.
- The cases come from one repository and mostly from Bruker instruments. The rules favour small compounds and carefully documented deposits.
- The sets were assembled by an instance of Claude. It knows the keys and takes no part in the runs.

## Seals

So that nobody, including us, can change a case or a key unnoticed.

**Keys.** The keys, the full rules with all exclusions, the list of overlaps with training data and the scripts are named with their SHA-256 in one file, which also
contains a random number so that its hash gives nothing away. SHA-256 of that file:

```
f2c7acee235cfc633b58ddcf5ccc59e9d2d2462c8a3fd19c418565a867ae5f31
```

The file and the keys are published with the results of the last measurement that uses them.

**Cases.** One hash per case folder, computed inside the folder with

```sh
find . -type f ! -name .DS_Store -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256 | shasum -a 256
```

| Case | SHA-256 |
|---|---|
| A01 | `e395d5e57299555cf30a841c8157710b330fc289d803fbf43d803506ea8e3887` |
| A02 | `7a32cf59df99e69063d80be47db88ad2f46a01fef37cbf9086a476263bc8d817` |
| A03 | `f1894ae51994beae418d2461bb1a858323cff0409ea26d25cc6050f58bacc557` |
| A04 | `33a63b2e765a2829e0794e32206edf5bfa302896e8c445bbcc582fa84842afec` |
| A05 | `51a5467c66d46d3ac28202b21c537689bdc0cde0f6c9a76cf345d2c091952f50` |
| A06 | `82ff25be20b6ede3a9d21d2ae6df0d1c161acae1d8d3b56b6a2ed1609ddf17c0` |
| A07 | `eb9303e2c65d758d87d8492a729e32df48227fb442b9b0f0217e0483f762882d` |
| A08 | `52dbc2e34256799c47d50c179f13c138ba05cf6e27ba590cc0e9db41cfefebd6` |
| A09 | `3e2658aa5b6c3edd6de9d0ad33d258301e23eb9a3b69494599489937eda8baa1` |
| A10 | `c19ce309c42f3457a02f9eb768c36669cd275a3f012142a6f0fc02fd402b104a` |
| B01 | `7f04170a2e72ae2b97959d95e9a5cc046ccb434e548b2aaf7952189310efe1e8` |
| B02 | `4139a70a6fe5c4a54922dd154cf11d18d66d31f3f11a5f6fb6ea247d840f54f4` |
| B03 | `815571767d7dd7ecadd94d7202d5820ceae83d32324d5ea229154f993606137d` |
| B04 | `066e2d8768d1a6fda1ef2e20b9c5510a6f7050d339f2b513a687ef4739e0905e` |
| B05 | `9f639e594491807442f66146ed1bc4f3be8c5c1f67af382362650e18c46108c9` |
| B06 | `18e476bce57ed76aac94cbfeb414fd2e4eebb1030d988a5cfe3e13c014b177a1` |
| B07 | `c3b1d0fba929625fc23184b5e0bbf266abb201af66c61e2f2166ea46bccec54a` |
| B08 | `f2cc7ecb250a5b5844d3206deda066101fa33c5c98591211ec921658475ef486` |
| B09 | `333f67a0c084b7ab557f8c2ae03966b2d6a813fa482030d81524270b2abeba7c` |
| B10 | `a214542bbbf3a048c222119ba71c9fdb7cbe27633493da93da3d86dbe086927e` |
| D01 | `74dadbcb10d58d01dd11c927f3c4ef5070166b09879ee2352e2fd1ab4a5a0f13` |
| D02 | `086d39f1148d5ab85563727b2bdc2b274fb0d06fe7b860e743b656ae16f58f1f` |
| D03 | `c071f5d85f4e1413b7c11652c25a381d6d466c4d1d1eb6d2bc74d087ccf92ec9` |
| D04 | `c92948273ed67a6328c8d8bf33d789c0b4b049aa17e900b7de3cab4247c4f247` |

## Corrections

None.
