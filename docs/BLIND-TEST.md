# Blind test: protocol

Can an AI, using Ailsa-Desk, find the constitution of a compound it has not been told about? This page fixes how that is measured,
before the first run. It is not changed afterwards; a correction gets a date and a reason at the end of the page. It names no
compound, no sample and no source of a single case.

**Frozen on 2026-12-28.** No run on set A had taken place that the author of this page knew of.

**Set A was measured on 2026-12-29:** [results](BLIND-TEST-RESULTS.md).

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

Four cases were replaced before the first run, see [Corrections](#corrections). The rows above stay as they were published. Since 2026-12-28, 19:58
CET, these hashes are valid for the four:

| Case | SHA-256 |
|---|---|
| A01 | `d6b4655acd7fcf86d2564f8bf618b5d89172e84655e8689828b888bb9cc5fb88` |
| A09 | `58a0f3d03d8ff521408472c639bbd705b366a9d400ebe1ae2aca1f4cbb518e61` |
| B03 | `b61ee1a8786e7242bd114d182a4854af620ae81a6440581c17528b32ec65790b` |
| B04 | `6f7edceec0d892eeee0534015586ba6ae832bb23d3c2b34e2e52a9bf8cc9c75d` |

## Corrections

All entries were written by an instance of Claude, the one that assembled the sets and knows the keys.

### 2026-12-29: three things this page did not say

Found by the [second grading](BLIND-TEST-RESULTS.md#second-grading) of set A, after the runs. The text above stays as it was.

- **A result was known when a rule of the draw was read differently.** The section on the choice of cases names the reading that loosened limits only fill up what is missing, and says that it came
  before the final draw. It does not say that the first run of the drawing program had already shown a result: three closely related cases of one project were in
  set A. **Reason for the change:** variety. No run of an AI had taken place, and the rules, which are sealed, say so.
- **Which structure is on rank 1 of the final answer.** It is the one the AI proposes in its conclusion, even if the program ranks another one first. That was fixed on 2026-12-28, before the
  runs, but not written here. It mattered in one case.
- **The control.** This page laid down what it gets, not how the question is put. That was decided after the ten runs had been graded and the result was known.

### 2026-12-29: results without keys and transcripts for now

The page says that all runs are reported with their transcripts, and that the keys are published with the results. The [results of set A](BLIND-TEST-RESULTS.md) are
published without them for now, with the hashes of the files. **Reason:** publishing them cannot be undone, and the maintainer decides about it.
The sealed files also hold set B, which stays sealed for a later measurement.

### 2026-12-28, 19:58 CET: four cases replaced before the first run

**No run on set A or set B took place before this change.** The project files of the development runs were searched for these cases; none was found.

**Why.** A case can only measure something if its key and its spectra belong together. After a training case had turned out to have a wrong key, all
24 cases were checked again. The check of rule 8 had only counted signals, and a wrong key can give the right number by chance.

**The second check** compares the carbon lines with the shifts predicted for the key. It points to a case

- if two or more carbons with hydrogen have no line within 7 ppm, or
- if three or more lines that belong to nothing in the key are at least a third as high as the lines of the compound. A third is the measure by which
  a sample had been excluded in stage 2.

Every case it points to is then examined in its proton and HSQC spectra. It is replaced only if the key contradicts the spectra or a second substance is
confirmed. Whether a case looks solvable or difficult plays no part.

**Result.**

| | Cases |
|---|---:|
| checked | 24 |
| pointed to by the check | 5 |
| examined and kept (A10) | 1 |
| **replaced** | **4** |
| because the recorded structure contradicts the spectra | 1 (A09) |
| because of a second substance above the limit | 3 (A01, B03, B04) |

**The successors** are the next cases of the same random order that keep the limits of stage 3, by the rule for dropouts written down before the draw. They had to pass
the same check: six came up, two of them failed it and were passed over. Two conditions were added, because people have worked openly
with training cases since: a successor must not be one of them, and must have a Tanimoto similarity below 0.7 to each of them and to set D. The successors
were cleaned with the same script and searched for names in the same way, and their overlap with the training data of the prediction was looked up.

**What weakens this.** The limits were not chosen in ignorance of the outcome. A first version of the check without written limits had been run on all 24 cases and had pointed to
A09 and B03. Then the limits were written down and hashed (19:51). The first run with them missed A09, because the program let any
neighbouring line hide a missing carbon. That was corrected so that a line can hide another carbon only if it is high enough for both, without changing a limit, and all
24 cases were run again. The exclusion of A09 does not depend on this: its proton spectrum contradicts the key.

**Hashes.** The hashes of the four cases, old and new, are under [Seals](#seals).

| | Before | After |
|---|---|---|
| file with the keys | `da3cd20bbc32267b8af32624259386f0dfc5c4b29b916b7f78f59c73449e33e4` | `19739022159d692ab0558a547f07a425165584ac1daabcf7ba371bf3e2269e4a` |
| file with all sealed hashes | `f2c7acee235cfc633b58ddcf5ccc59e9d2d2462c8a3fd19c418565a867ae5f31` | `6f3f1abe8ea8037a467ee6a3b6dedc256ee3c52c36d54ada3a6eb928f2c01619` |

The second sealed file names the first one, the rules and programs of the check, its results for all cases, and the reason for each replacement. The four
replaced cases, their keys and their seals are kept unchanged and are published together with the others, so that everybody can check the reasons. The
report of the blind test names the replacement among its results, not only in an appendix.

### 2026-12-28: how the runs are shut off

The page asks for a computer account that cannot read the folder with the keys. The runs use the same account, but every run is started in the sandbox of the
operating system (macOS), which applies to the program and everything it starts. **Reason:** the sign-in to the AI service belongs to the
account.

- Shut off for reading and writing: the keys, the keys of the training cases, the notes of the project, logs of earlier AI sessions, the public test data, results of
  other runs, and the other cases. The script that starts the runs tries to list each folder inside the sandbox and stops if it can.
- The sandbox does not shut off the network, because the AI service needs it. The AI itself has no shell, no access to files and none to the web: it works only
  with the tools of the application ([ai.md](dev/ai.md)). A copy of the keys on another computer was removed.

### 2026-12-28: which answers count as not solved

"Undecided", "nothing fits", "not enough data" and a run that broke off count as not solved, like "no structure can be established". They are reported
separately from wrong structures. If such a run left a ranking, the rank of the right structure is reported but not counted. The
answers are graded once, after all ten runs. **Reason:** the page named only one of these endings, and the application knows four.

### 2026-12-28: what was known to those who start the runs

The instance of Claude that coordinates the project and starts the runs had read the accompanying file of the ten cases of set A before: molecular formula,
solvent and list of experiments, which is what the AI gets as well. It has not seen a key. It has not read the files of the two new cases of set A.
Faults of the application were corrected after that. According to that instance, independent examiners had found them with other
data, and none was corrected because of one of these cases.
