# Blind test: results of set A

Measured on 2026-12-29 by the [protocol](BLIND-TEST.md). Written by the instance of Claude that assembled the sets, holds the keys and graded the answers;
it took no part in the runs.

- **With Ailsa-Desk the AI solved 10 of 10 cases.** The mark was 8 of 10.
- **Without spectra and without the program, the same model solved 8 of the same 10** from the formula and the lists of shifts alone. It said of most of
  them that it recognised the compound.

The mark is reached. But for eight of these ten compounds the test does not show that the spectra or the program were needed. The difference of two
cases is too small to prove an advantage. What the test does show: the AI worked through all ten sets of real spectra on its own, with the tools of the application, and put the
right constitution first every time.

No compound is named here. Keys, structures and transcripts of set A are not published for now, and set B stays sealed. The protocol had announced the
transcripts together with the results; holding them back departs from it and is entered under its [corrections](BLIND-TEST.md#corrections).

## Results

"Solved" means that the structure on rank 1 of the final answer has the right constitution (first block of the InChIKey).

| Case | Solved | Rank | Structures in the answer | Structures found by the search | Minutes | Requests | Output tokens | List price, USD | Control solved |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| A01 | yes | 1 | 24 | 130 | 4.8 | 17 | 18,826 | 1.60 | yes |
| A02 | yes | 1 | 24 | 89 | 8.4 | 15 | 29,420 | 1.96 | **no** |
| A03 | yes | 1 | 24 | 815 | 3.3 | 14 | 17,804 | 1.35 | yes |
| A04 | yes | 1 | 21 | 21 | 3.6 | 17 | 17,123 | 1.57 | yes |
| A05 | yes | 1 | 20 | 132 | 4.9 | 16 | 15,325 | 1.30 | yes |
| A06 | yes | 1 | 24 | 233 | 5.2 | 16 | 22,697 | 1.63 | **no** |
| A07 | yes | 1 | 24 | 57 | 4.0 | 15 | 19,573 | 1.65 | yes |
| A08 | yes | 1 | 16 | 18 | 2.4 | 12 | 11,685 | 0.92 | yes |
| A09 | yes | 1 | 1 | 1 | 2.5 | 12 | 14,082 | 1.38 | yes |
| A10 | yes | 1 | 24 | 187 | 9.4 | 28 | 33,492 | 2.57 | yes |
| **All** | **10 of 10** | | | | 48.5 | 162 | 200,027 | 15.94 | **8 of 10** |

- An answer holds at most the 24 best structures. Different entries with the same constitution are counted once.
- All ten runs came to an end and proposed a structure. None was broken off or repeated.
- The runs used a subscription; the price is what the same usage would cost by the list.
- **95 % interval of the true rate** (Wilson): 72 to 100 % with the application, 49 to 94 % for the control. It holds for cases chosen like these.

**Stereochemistry was not claimed.** In three cases (A02, A06, A10) the key has a stereochemistry, and the answer gives none. In the other seven the deposit records none, so
there was nothing to compare.

**Four of the 24 cases had been replaced before the first run,** two of them in set A (A01 and A09): one key contradicted its spectra, three
samples held a second substance above the limit. Reasons, rule and hashes are in the [corrections of the protocol](BLIND-TEST.md#corrections).

## The control

The protocol had announced a run with only the formula and the shifts, to estimate what the model knows by itself.

- One question per case: the molecular formula, the 13C shifts and the 1H shifts. No spectra, no program, no tools, no web, no solvent, no
  correlations, no numbers of hydrogens. Same model, same effort, up to five structures (`tools/blindtest/control.py`).
- Eight cases were solved, all on rank 1. In A02 and A06 the right structure was not among the answers.
- In six of the eight solved cases the model said that it recognised the compound, in one that it recognised the skeleton, and in one that it worked the structure out from what it
  knows about that class. In both unsolved cases it said that it did not recognise the compound.
- Ten pairs with two differences, both in favour of the application, do not separate the two (exact McNemar test, p = 0.5).

**The control is not independent of the application.** Its shifts come from the atom list at the end of the runs. Solvent and impurities had been
removed by then, and equivalent atoms were listed several times. Somebody with nothing but the spectra would first have to get that far. The exact form of the
question was fixed only after the ten runs.

## Recognising compounds

All compounds are published, and the model may know them. In seven of the ten runs with the application the AI named the compound or its class. In at least four it wrote that it
had recognised the compound. In the record a name always appears after the first search had been started, but in some runs the AI
said that it had had the idea earlier. The runs cannot show how far such an idea guided its choices.

So 10 of 10 measures the AI together with what it remembers. It is no estimate for compounds that nobody has described.

## Overlap with the training data of the shift prediction

The prediction (shiftpred 1.2.0) orders the structures a search finds. Whether it had learned from a compound was looked up before the first run:

| | Cases |
|---|---:|
| it was trained on the compound | 1 |
| not found in its data | 5 |
| not settled: the compound is in one of the sources, or its structure without shifts was used, but training on its shifts is not shown | 4 |

## Conditions

Written down on 2026-12-29 at 04:45:59 CET, before the first run:

| | |
|---|---|
| Runs | one per case, no run with set A before |
| Program | `ailsa-desk-core` 0.1.0, commit `86f7526`, SHA-256 `3f249aff39c1cc8dad8f774af598bf8dec471d79a1ee8cc8ae48ee85d4c29203` |
| AI | Claude Code 2.1.355 with `claude-opus-5-6`, effort high, the default of the application |
| Instructions | `strategy/solver.md`, SHA-256 `8b98830d77535c710c15b529852de98d624079c82e36d6a8651c278bec6d2d7b` |
| Limits | 60 minutes per case, none for tokens or money |
| Computer | MacBook Air M2 with macOS. Searches of LSD longer than 60 s start anew on a Linux server with the same version of LSD |
| Questions of the AI | one fixed answer: "I know nothing more about the sample. Decide by the spectra." |
| Runs with an AI before, on other data | 7 |

The runs were started by `tools/blindtest/run.py` in the sandbox described in the [corrections](BLIND-TEST.md#corrections). The transcripts were searched
for paths of the keys, web addresses and the use of a shell: none was found, only calls of the tools of the application.

| File | SHA-256 |
|---|---|
| `before.json`, the conditions | `78bc45e7891b9e4d4a3c07b4a031a753a6ebe677e04371051beb18e249df1b6b` |
| `log.json`, the log of the runs | `0523c17dfd755c0f79edc0607fa3c7123d6d1ee04df9c47981bed75ae7098977` |
| `answers.json`, the answers | `aa99cbdebb419bb0a6eb61639d66dde84124296bb3c5c448c7ecfa4b0d102770` |
| `answers.json` of the control | `a97583a8c34e7279fd309d01beb936f99bb773bbc7ea4e391067fbd703dbbd01` |

The answers were fixed by their hash before they were compared with the keys. Both sealed files matched before and after the grading, and so did the hashes of all 24 case folders.

## What is not shown

- **That the application makes the difference.** Two cases more than the control are a hint, no proof. Compounds the model cannot know would answer that, best unpublished ones.
- **How often the result comes out again.** Every case was run once.
- **Other services and models.** Only this one was measured.
- **Difficult samples.** The rules ask for complete sets of spectra, 10 to 25 heavy atoms and no second substance of note. Mixtures, weak spectra and missing experiments are not covered.
- **Stereochemistry.** It was neither claimed nor tested.

## What can only be checked once the keys are open

- that the keys used here are the sealed ones, and that the grading is right;
- that the answers belong to the published hash;
- what this page says about the transcripts: recognition, tools, no access from outside;
- the reasons for replacing four cases.

Until then these points rest on the word of the instances of Claude that built, ran and graded the test.
