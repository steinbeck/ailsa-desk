# Acceptance of the prototype

What has to be shown before 0.1.0 counts as the prototype it is meant to be, what has been shown so far, and what has not. As of
**2026-12-28, 21:00 CET**. Each line names the commit it was seen at.

How to read it:

- **Evidence** is something others can open or repeat: a run of CI, a test, a page with measurements. Of each run named here **the log was
  read**, not only its green mark, and parts that were left out are named. Runs keep their files for one to two weeks; what matters is
  therefore also written here.
- **Reviewers** are six instances of Claude that built nothing of the app. Each held a part of the [list of features](../features.json) against the
  app at commit `f800788`, by operating it and by repeating the checks. Their verdicts are quoted where they concern a point.
- **State** is `shown`, `partly` or `open`. `shown` is given by a reviewer who confirms the whole point. That has not happened for any yet.

| | Point | State |
|---|---|---|
| 1 | [Installs on a fresh computer](#1-installs-on-a-fresh-computer) | partly |
| 2 | [Solved by hand](#2-solved-by-hand) | partly |
| 3 | [Solved by an AI, watched and corrected](#3-solved-by-an-ai-watched-and-corrected) | partly |
| 4 | [Other AI services](#4-other-ai-services) | partly |
| 5 | [Blind test](#5-blind-test) | partly |
| 6 | [File formats](#6-file-formats) | partly |
| 7 | [When something goes wrong](#7-when-something-goes-wrong) | partly |
| 8 | [Speed](#8-speed) | partly |
| 9 | [List of features](#9-list-of-features) | open |
| 10 | [Project on GitHub](#10-project-on-github) | partly |
| 11 | [Fresh eyes](#11-fresh-eyes) | open |

## 1. Installs on a fresh computer

On macOS, Windows and Linux the package of the release installs and starts on a machine without development tools, and brings along all that
solving by hand needs.

**Evidence.** The workflow *Packages* installs the packages on fresh GitHub machines, operates the app and removes it. On `main`,
[run 52367602799](https://github.com/steinbeck/ailsa-desk/actions/runs/52367602799) (`07cb5fd`), all eight flows that were played passed on macOS 26 (DMG), Windows Server 2025 (installer) and
Ubuntu 24.04 (deb; the update with the AppImage): spectra, menu and dialogs, solving the example, files from outside, PDF, speed, hostile files,
update to a next version made for the test. Nothing was left behind. On Linux the app ran in a closed network whose record shows that
nothing tried to leave the computer, and that the attempt made on purpose was seen. The ninth flow, with an AI, was left out.

**State: partly.** There is no release yet. Not tried: a package downloaded from GitHub with the warnings of macOS and Windows; macOS 14;
Windows 10 and 11; any ordinary computer ([#49](https://github.com/steinbeck/ailsa-desk/issues/49)). The rpm was operated in a container with
Fedora 43 only, outside CI.

## 2. Solved by hand

The supplied data set leads from the raw folder to the right structure in first place, on each system, using only the window.

**Evidence.** `e2e/flows/03-solve.mjs` operates the installed app: formula, signals, atoms, correlations, search, doubt, conclusion, report as
PDF. On `main` it passed on all three systems in [run 52367602799](https://github.com/steinbeck/ailsa-desk/actions/runs/52367602799) (`07cb5fd`): six structures, the published one first with
1.9 ppm mean deviation. The structure is compared with the one published with the data (nmrXiv S3041). In a browser the example is solved in CI
with the keyboard alone, and with the mouse in German at 853 × 533 ([run 52367602578](https://github.com/steinbeck/ailsa-desk/actions/runs/52367602578), `07cb5fd`). A tester (an AI) that knew
neither the source nor the example and only looked at the window was led by the tour to the right structure in six minutes.

Whether a structure gets lost on the way to LSD is the question the app itself cannot answer, so it is tested against complete answers. An engine
that tries everything agreed with LSD on 60,000 random problems of seven heavy atoms on 2026-12-28 (links, bonds, rules, fragments, equal
heteroatoms, up to two long-range couplings); CI repeats 300. This was not enough: a second comparison, with answers worked out by Surge and RDKit
without any code of the app, found a statement about equivalent atoms that still lost the right structure, according to its author in 5 of 24,000 problems
([#108](https://github.com/steinbeck/ailsa-desk/pull/108), which also mends it). With the engine of #108 the 60,000 and the 1,280
problems of the second kind that are kept in the repository agree; both were run for this page.

Fragments were compared wrongly with aromatic and similar rings: a forbidden saturated six-membered ring removed toluene as well.
[#114](https://github.com/steinbeck/ailsa-desk/pull/114) mends that, checked against RDKit with 5,310 answers. The packages of the run named above contain #99, but neither #108 nor #114.

The example says little about other compounds. What the app proposes on its own, taken over without corrections, excluded the right structure in 7
of 15 test cases, and in 3 of 15 the right one was among the first 200 ([proposals.md](dev/proposals.md#results)).

**State: partly.** With the packages of the release this is still to be done. No person outside the project has tried it. The reviewers passed 14 of
the 38 behaviours about elucidation (point 9); structures that got lost because of equal heteroatoms were one of their findings
([#99](https://github.com/steinbeck/ailsa-desk/pull/99) and #108; no reviewer has looked at the corrections yet).

## 3. Solved by an AI, watched and corrected

Claude Code solves the same data set while a person watches. At least once the run is paused, a correlation is changed by hand, the run goes
on, and the AI demonstrably takes the change into account.

**Evidence.** One real run on 2026-12-28: Claude Code 2.1.355 with Claude Opus 5.6, on the example, through the window in a browser during
development. It was paused; one HMBC correlation (2.85/57.9) was held back by hand
([picture](images/acceptance/ai-paused-correlation-changed.webp)); it went on ([picture](images/acceptance/ai-goes-on.webp)) and concluded the
published structure, first of six ([picture](images/acceptance/ai-finished.webp)). The AI mentioned the change twice of its own accord. A
reviewer found the pause, the change and both remarks in the record of the app and in Claude Code's own.

Without the window, Claude Code worked on the four development cases of the [blind test](BLIND-TEST.md) (D01 to D04) and solved three. In the
fourth the right structure stood in first place when we stopped the run after 28 minutes, because one search took too long. It counts as not
solved.

A second AI can be asked to refute a conclusion. In one real run on 2026-12-28 (Claude Code with Claude Opus 5.6, `cf70d7b`) it was given a
wrong structure for the example, which stood first because a weak peak at 2.66/107.20 was used as an ordinary correlation. It recorded
"refuted", named that peak as the entry that decides and as a candidate for a coupling over four bonds, and named the published structure as the
rival. This was no hard test: the wrong structure deviates from the predicted shifts by 8.5 ppm, to which the checks of the app object as
well. It ran at the core with `ui/dev/review-live.mjs`, not in the window and not in an installed app.

**State: partly.** The run was not made with an installed app, and a script stood in for the person. In CI the flow for this
(`e2e/flows/07-ai.mjs`) was left out in every run named on this page.

## 4. Other AI services

The Claude API and services with the interface of OpenAI pass all tests against a stand-in. A real run follows as soon as there is a key; until
then this has to be said.

**Evidence.** `crates/desk-ai-check/tests/network.rs` ran on all three systems in [run 52367602578](https://github.com/steinbeck/ailsa-desk/actions/runs/52367602578) (`07cb5fd`): whole runs, streams
cut at every place, each failure with its own ending, limits, no silent change of the model, keys that turn up nowhere. A reviewer led the
whole app from the raw archive to the published structure over both interfaces, against stand-ins of its own. Ollama was tried for real with a
small task ([#7](https://github.com/steinbeck/ailsa-desk/pull/7)).

**State: partly.** Simulated only for the Claude API, OpenAI, OpenRouter, LM Studio and vLLM: no key was at hand
([#50](https://github.com/steinbeck/ailsa-desk/issues/50)).

## 5. Blind test

Ten compounds whose structure the AI is not told, chosen by rule, graded by a separate script, all runs reported. Mark: eight of ten in first
place. If it is missed, the causes are examined, and a second measurement uses new cases.

**Evidence.** The protocol was frozen before the first run, with hashes of cases and keys: [BLIND-TEST.md](BLIND-TEST.md). Set A was
measured on 2026-12-29 at `86f7526`: ten of ten solved, each in first place, no run broken off. Cases, conditions and hashes:
[BLIND-TEST-RESULTS.md](BLIND-TEST-RESULTS.md).

**State: partly.** The mark is reached. But the same model solved eight of the ten from the formula and the shifts alone, by its own account mostly
because it recognised the compounds. So the test does not show what the spectra and the app contribute. Keys and transcripts are not published yet; until then nobody
outside can check the grading. No reviewer has looked at this point.

## 6. File formats

Every format the app promises is compared with an independent reader on real files, at least three laboratories each.

**Evidence.** `tools/verify/compare_readers.py` on the whole collection, 2026-12-28 (readers of `d1736db`), against nmrglue, the parameters of the
vendor, the vendor's spectra and usual shifts:

| Format | Data sets | Laboratories | Comparisons that agree | Not possible |
|---|---:|---:|---:|---:|
| Bruker, with the two exercises | 13 | 10 | 238 | 18 |
| JCAMP-DX | 13 | 11 | 77 | 7 |
| JEOL | 7 | 6 | 73 | 7 |
| Varian/Agilent | 5 | 4 | 42 | 13 |
| NMRPipe | 6 | 4 | 20 | 3 |
| nmrML | 2 | 2 | 25 | 6 |

None disagreed. mzML: every point of 14,034 spectra from three instruments equals pyteomics, and NMReDATA: 136 published records against RDKit and
an independent parser; both repeated by a reviewer. Own processing against vendors' spectra: [processing.md](dev/processing.md).

**State: partly.** Of the 26 behaviours about opening files the reviewer passed 12. An earlier form of this comparison had missed that raw data
of two makers were shown with a mirrored axis; the reviewer found it, `d1736db` mends it, and the comparison now covers it. The other errors the reviewer
found in opening files are mended as well, but no reviewer has looked at them again. nmrML comes from two
laboratories instead of three; for UV/Vis no real file was found. What was never seen in a real file is listed in
[#39](https://github.com/steinbeck/ailsa-desk/issues/39).

## 7. When something goes wrong

Each of these is brought about in the app, explained in plain words, and survived without loss of data. All were brought about by the reviewers,
in a browser or at the core itself, not in the installed app.

| What | What the reviewers saw | Passed |
|---|---|---|
| Damaged data | 66 damaged folders: no crash, the sound spectra beside them open. But emptied files of some formats are not mentioned, and a spectrum cut short looks complete | no |
| Damaged project | cut, overwritten, emptied at many places: put together again, the loss is named, the file itself is left alone | yes |
| No solution | the correlations that contradict each other are named; a wrong number of hydrogens is never suspected | no |
| Too many solutions, time over | told apart beside the candidates and in the report, not in the list of searches | no |
| No network | said, tried again, and the run goes on or can be continued (simulated) | yes |
| Quota used up | named, can be continued; the time it is renewed lacks the day (simulated) | no |
| Refusal by the model | shown, nothing is changed; the explanation written for it does not appear (simulated) | no |
| Crash in the middle | the core was killed 60 times while saving: nothing confirmed was lost. An AI run goes on after a crash | yes |

One loss of data was found: if somebody else's version of a project arrives in the moment the app writes its own, the other one is
overwritten without a word.

**State: partly.**

## 8. Speed

Usable within 2 seconds, a 1D spectrum in 200 ms, a 2048 × 2048 spectrum at 60 frames per second, nothing blocks the window for more than
100 ms; measured on a named computer.

**Evidence.** [performance.md](dev/performance.md), the packaged app on an Apple M2 (`1020088`): 0.45 to 0.48 s, 54 to 73 ms, 59.5 to 60 frames per
second, longest block 50 ms. The flow `06-speed` measures the same in every run of *Packages*. A reviewer confirmed the last three on an
Apple M2.

**State: partly.** The very first start after installing takes longer than 2 seconds: 2.6 to 3.5 s on that Mac. GitHub's machines needed 3.4 s
with macOS, 1.0 s with Linux and 0.8 s with Windows in [run 52367602799](https://github.com/steinbeck/ailsa-desk/actions/runs/52367602799), and 2.6 to 3.9 s with macOS in other runs. On that machine with
macOS zooming into the large spectrum reached 40 frames per second, on the other two 58 and 64.

## 9. List of features

Every entry of [`features.json`](../features.json) has passed its check or is named as a known gap, and no gap concerns points 1 to 3.

**Evidence.** The six reviewers judged all 162 entries at `f800788`. A behaviour passed only if it was seen and the check written down for it was
met as well.

| Area | Passed | Of | Serious findings |
|---|---:|---:|---:|
| Opening data | 12 | 26 | 8 |
| Processing and measuring | 15 | 24 | 4 |
| Elucidation | 14 | 38 | 17 |
| Known compounds | 3 | 3 | 0 |
| Working with an AI | 10 | 27 | 5 |
| Projects | 6 | 9 | 1 |
| Report and export | 1 | 5 | 3 |
| Tour, help, languages, accessibility | 6 | 15 | 5 |
| Speed, robustness, privacy | 5 | 8 | 1 |
| Release | 0 | 7 | 1 |
| **All** | **72** | **162** | **45** |

**State: open.** The findings are being worked on; a second review follows. What was mended since has not been looked at by a reviewer. Until
then the marks in `features.json` stay unset.

## 10. Project on GitHub

A complete open-source project: documents, forms, protected main branch, checks on all systems, scanners, releases by tag with checksums, bill of
materials, proof of origin and the source of LSD, a website with guide and developer documentation. CI on `main` is green.

**Evidence.** CI and *Packages* green on macOS, Windows and Linux: runs [52367602578](https://github.com/steinbeck/ailsa-desk/actions/runs/52367602578) and
[52367602799](https://github.com/steinbeck/ailsa-desk/actions/runs/52367602799) (`07cb5fd`). Community profile 100 %. No open finding of CodeQL
and secret scanning on 2026-12-28. [Website](https://steinbeck.github.io/ailsa-desk/): every page checked with axe-core in light, dark, at the
width of a phone and with a contrast theme. `main` cannot be rewritten; its checks are required, with an exception for the maintainer.

The release workflow was played through once without publishing, [run 52355074014](https://github.com/steinbeck/ailsa-desk/actions/runs/52355074014) (`70f1232`): packages, checksums, three bills of
materials, the source of LSD, and a signed description for updates, which an app with the keys of this version accepts.

**State: partly.** There is no release. Publishing and the proof of origin have never run.

## 11. Fresh eyes

Somebody who knows only the assignment and this page goes through everything, operates the app and finds nothing serious any more.

**Evidence.** None. The reviewers of the features each saw a part, and they found serious things.

**State: open.**

## Corrections

- 2026-12-28: An earlier version of this page said that the flow with an AI had passed in CI with a stand-in, in run 52335571758. It had been left
  out on all three systems. The file of results marks a flow that was left out as "ok", and the log had not been read. Found by a
  reviewer. Every other statement was then compared with its log or its source again.
