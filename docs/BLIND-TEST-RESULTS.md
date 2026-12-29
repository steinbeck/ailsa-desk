# Blind test: results of set A

Measured on 2026-12-29 by the [protocol](BLIND-TEST.md). Written by the instance of Claude that assembled the sets, holds the keys and graded the answers;
it took no part in the runs.

**Corrected on 2026-12-29** after a second instance of Claude had graded the answers again. The numbers of solved cases stay the same. What was wrong or missing is
listed under [Second grading](#second-grading).

- **With Ailsa-Desk the AI solved 10 of 10 cases:** the structure it proposed was right in all of them. By the order of the program alone it would have been nine. The
  mark was 8 of 10.
- **Without spectra and without the program, the same model solved 8 of the same 10** from the formula and the lists of shifts alone. It said of most of
  them that it recognised the compound.

The mark is reached. But for eight of these ten compounds the test does not show that the spectra or the program were needed. The difference of two
cases is too small to prove an advantage. What the test does show: the AI worked through all ten sets of real spectra on its own, with the tools of the application, and proposed
the right constitution every time.

No compound is named here. Keys, structures and transcripts of set A are not published for now, and set B stays sealed. The protocol had announced the
transcripts together with the results; holding them back departs from it and is entered under its [corrections](BLIND-TEST.md#corrections).

## Results

"Solved" means that the structure on rank 1 of the final answer has the right constitution (first block of the InChIKey). **Rank 1 is the structure the AI
proposed**, followed by the ranking of the program. In nine cases the program had the same structure in first place. In A06 it did not, see below the table.

| Case | Solved | Rank | Structures in the answer | Structures found by the search | Minutes | Requests | Output tokens | List price, USD | Control solved |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| A01 | yes | 1 | 24 | 130 | 4.8 | 17 | 18,826 | 1.60 | yes |
| A02 | yes | 1 | 24 | 89 | 8.4 | 15 | 29,420 | 1.96 | **no** |
| A03 | yes | 1 | 24 | 815 | 3.3 | 14 | 17,804 | 1.35 | yes |
| A04 | yes | 1 | 21 | 21 | 3.6 | 17 | 17,123 | 1.57 | yes |
| A05 | yes | 1 | 20 | 132 | 4.9 | 16 | 15,325 | 1.30 | yes |
| A06 | yes | 1 (program: 2) | 24 | 233 | 5.2 | 16 | 22,697 | 1.63 | **no** |
| A07 | yes | 1 | 24 | 57 | 4.0 | 15 | 19,573 | 1.65 | yes |
| A08 | yes | 1 | 16 | 18 | 2.4 | 12 | 11,685 | 0.92 | yes |
| A09 | yes | 1 | 1 | 1 | 2.5 | 12 | 14,082 | 1.38 | yes |
| A10 | yes | 1 | 24 | 187 | 9.4 | 28 | 33,492 | 2.57 | yes |
| **All** | **10 of 10** | | | | 48.5 | 162 | 200,027 | 15.94 | **8 of 10** |

- **A06 was decided by the AI, not by the program.** The program had the right structure in second place of 233 and called the first two not separated. The right one has
  the smaller mean deviation, 2.2 against 2.3 ppm. The AI rejected the first with correlations and proposed the second. Counted by the program's order
  alone, nine of ten cases would be solved, against eight in the control. The rule "the proposal is the answer" was fixed the day before the runs, but neither the protocol nor
  the first version of this page said so.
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
removed by then, and equivalent atoms were listed several times. Somebody with nothing but the spectra would first have to get that far.

**The form of the question was fixed when the result was known.** The protocol had laid down only what goes in. The script of the control was written at 05:38:40, two
minutes after the grading, by the instance that coordinates the project; the message "10 of 10" had reached it shortly before. That
concerns the wording, the number of answers allowed and where the shifts come from. The question was put once per case and not changed afterwards.

## Recognising compounds

All compounds are published, and the model may know them. In eight of the ten runs with the application, all but A02 and A06, the AI named the compound or its class; in those two it used only a general word
for the kind of compound. In at least five it wrote that it
had recognised one or the other. In the record a name always appears after the first search had been started, but in some runs the AI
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

**Times that only this computer vouches for.** The protocol, the first seal and the replacement of four cases were on GitHub before the first run. Other times rest on the clock and
the files of the computer the runs were made on:

- The program was changed for the last time at 04:39:40, not quite seven minutes before the first run: open alternatives are searched until the time is up, not until
  a number of solutions is reached. The commit reached GitHub at 04:55:58, when the runs had begun.
- The conditions were noted at 04:45:59 and became public, as a hash, only together with the results.

**Gaps in the record.** It holds what the AI asked the tools of the application, but not what they answered. The log gives the number of folders that were shut off, not their
names. Some folders were not shut off, nor was the network; without a shell and without access to files the AI had no way to use them.

## Second grading

On 2026-12-29 an instance of Claude that had taken no part in the project, the choice of cases, the runs or the first grading graded set A again. It wrote its own script before it
looked at the first grading, and did not read the first script.

**It agrees in all 20 cases,** ten with the application and ten of the control, on solved or not, rank and length of the list. It also found in order: the table above
against the raw files, the sums, the intervals and the test, the overlap with the training data, both seals, the hashes of all case folders, and the ten keys against the public
entries they were taken from. Nothing in the data of the cases gives a compound away. Spectra of the sets were found in no other runs than the ten reported; deleted runs
would not be found that way. It found no result that was embellished or changed later.

**What it found wanting,** all of it checked and right:

1. A06: the choice of the AI counted, not the first place of the program, and nothing said so.
2. The protocol did not say that the result of an earlier draw was known when a rule of the draw was read differently
   ([corrections](BLIND-TEST.md#corrections)).
3. This page did not say that the result was known when the question of the control was written.
4. For the last change of the program and for the conditions there are only times from this computer.
5. A miscount: the AI named the compound or its class in eight runs, not in seven.

It also named the gaps in the record given under [Conditions](#conditions).

**How far this goes.** The second grader is a model of the same family as the AI that was tested and as the first grader, worked on the same computer and was asked by the instance that
had started the runs. It did not check whether the draw can be repeated, whether the limits of similarity between the sets were kept, the reasons for replacing cases against the spectra, whether the
named commit builds the same program, or whether the results come out again. It does not replace a check by people from outside.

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

Until then these points rest on the word of the instances of Claude that built, ran and graded the test, and of the one that graded it again.
