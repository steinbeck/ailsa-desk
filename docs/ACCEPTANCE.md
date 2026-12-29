# Acceptance of the prototype

What has to be shown before 0.1.0 counts as the prototype it is meant to be, what has been shown so far, and what has not. As of
**2026-12-29, 07:30 CET**. Each line names the commit it was seen at.

How to read it:

- **Evidence** is something others can open or repeat: a run of CI, a test, a page with measurements. Of each run named here **the log was
  read**, not only its green mark, and parts that were left out are named. Runs keep their files for one to two weeks; what matters is
  therefore also written here.
- **Reviewers** are six instances of Claude that built nothing of the app. Each held a part of the [list of features](../features.json) against the
  app, by operating it and by repeating the checks: first at commit `f800788` on 2026-12-28, then again at `7aaa8e9` on 2026-12-29. Their
  verdicts are quoted where they concern a point.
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
| 9 | [List of features](#9-list-of-features) | partly |
| 10 | [Project on GitHub](#10-project-on-github) | partly |
| 11 | [Fresh eyes](#11-fresh-eyes) | open |

## 1. Installs on a fresh computer

On macOS, Windows and Linux the package of the release installs and starts on a machine without development tools, and brings along all that
solving by hand needs.

**Evidence.** The workflow *Packages* installs the packages on fresh GitHub machines, operates the app and removes it. In
[run 52450983356](https://github.com/steinbeck/ailsa-desk/actions/runs/52450983356) all ten flows passed on macOS 26 (DMG), Windows Server 2025 (installer) and Ubuntu 24.04 (deb; the update with the
AppImage): spectra, menu and dialogs, solving the example, files from outside, PDF, speed, a simulated AI, hostile files, update to a next version
made for the test, and what can go wrong. Nothing was left behind. On Linux the app ran in a closed network whose record shows that
nothing tried to leave the computer, and that the attempt made on purpose was seen.

This run belongs to a pull request ([#124](https://github.com/steinbeck/ailsa-desk/pull/124), `6da9d90`), not to `main`. On `main` the last complete one whose log was read is
[run 52367602799](https://github.com/steinbeck/ailsa-desk/actions/runs/52367602799) (`07cb5fd`), with eight flows and without the AI. The last one there, [run 52450064610](https://github.com/steinbeck/ailsa-desk/actions/runs/52450064610) (`7aaa8e9`), is red: on Linux the flow with
the AI looked for a cell of a table that was no longer on show. #124 corrects the flow.

**State: partly.** There is no release yet. Not tried: a package downloaded from GitHub with the warnings of macOS and Windows; macOS 14;
Windows 10 and 11; any ordinary computer ([#49](https://github.com/steinbeck/ailsa-desk/issues/49)). The rpm was operated in a container with
Fedora 43 only, outside CI.

## 2. Solved by hand

The supplied data set leads from the raw folder to the right structure in first place, on each system, using only the window.

**Evidence.** `e2e/flows/03-solve.mjs` operates the installed app: formula, signals, atoms, correlations, search, doubt, conclusion, report as
PDF. It passed on all three systems in [run 52450983356](https://github.com/steinbeck/ailsa-desk/actions/runs/52450983356) (`6da9d90`, #124) and on `main` in [run 52367602799](https://github.com/steinbeck/ailsa-desk/actions/runs/52367602799) (`07cb5fd`): six structures, the published one first with
1.9 ppm mean deviation. The structure is compared with the one published with the data (nmrXiv S3041). In a browser the example is solved in CI
with the keyboard alone, and with the mouse in German at 853 × 533 ([run 52450064592](https://github.com/steinbeck/ailsa-desk/actions/runs/52450064592), `7aaa8e9`, `main`). A tester (an AI) that knew
neither the source nor the example and only looked at the window was led by the tour to the right structure in six minutes.

Whether a structure gets lost on the way to LSD is the question the app itself cannot answer, so it is tested against complete answers. An engine
that tries everything agreed with LSD on 60,000 random problems of seven heavy atoms on 2026-12-28 (links, bonds, rules, fragments, equal
heteroatoms, up to two long-range couplings); CI repeats 300. This was not enough: a second comparison, with answers worked out by Surge and RDKit
without any code of the app, found a statement about equivalent atoms that still lost the right structure, according to its author in 5 of 24,000 problems
([#108](https://github.com/steinbeck/ailsa-desk/pull/108), which also mends it). With the engine of #108 the 60,000 and the 1,280
problems of the second kind that are kept in the repository agree; both were run for this page.

Fragments were compared wrongly with aromatic and similar rings: a forbidden saturated six-membered ring removed toluene as well.
[#114](https://github.com/steinbeck/ailsa-desk/pull/114) mends that, checked against RDKit with 5,310 answers.

In the second round a reviewer tried about 3,400 random problems with true entries, and none lost its structure. The reviewer found one more loss: a nitro
group typed as a fragment with charges, `C[N+](=O)[O-]`, removed the very compounds that have it. That has been corrected since.

The example says little about other compounds. What the app proposes on its own, taken over without corrections, excluded the right structure in 7
of 15 test cases, and in 3 of 15 the right one was among the first 200 ([proposals.md](dev/proposals.md#results)).

**State: partly.** With the packages of the release this is still to be done. No person outside the project has tried it. In the
second round the reviewers passed 27 of the 38 behaviours about elucidation (14 in the first). Two of the others were serious: the nitro group, and
a conclusion drawn after searches with long-range couplings, whose report takes its figures from the wrong search. The first has been
corrected since, the second is being worked on; no reviewer has looked at either.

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

**State: partly.** The run was not made with an installed app, and a script stood in for the person. In the
installed app the flow for this (`e2e/flows/07-ai.mjs`) passed on all three systems with a **simulated** AI, in [run 52450983356](https://github.com/steinbeck/ailsa-desk/actions/runs/52450983356): watched,
paused, one correlation held back by hand, continued, and the decision stood at the end. With a real one it was not run there.

## 4. Other AI services

The Claude API and services with the interface of OpenAI pass all tests against a stand-in. A real run follows as soon as there is a key; until
then this has to be said.

**Evidence.** `crates/desk-ai-check/tests/network.rs` ran on all three systems in [run 52450064592](https://github.com/steinbeck/ailsa-desk/actions/runs/52450064592) (`7aaa8e9`, `main`): whole runs, streams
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

**State: partly.** In the second round the reviewer passed 22 of the 26 behaviours about opening files (12 in the first) and found every serious
error of the first round mended, among them raw data of two makers with a mirrored axis, which an earlier form of this comparison had
missed. Two small errors were corrected after that and not examined again: the axis of a processed Bruker spectrum without `procs`, and NMReDATA
records that use one name for two signals. nmrML comes from two laboratories instead of three; for UV/Vis and for processed 2D data
of JEOL no real file was found. What was never seen in a real file is listed in [#39](https://github.com/steinbeck/ailsa-desk/issues/39).

## 7. When something goes wrong

Each of these is brought about in the app, explained in plain words, and survived without loss of data.

**Evidence.** The flow `e2e/flows/10-trouble.mjs` brings all of them about in the installed app; it passed on macOS, Windows and Linux in
[run 52450983356](https://github.com/steinbeck/ailsa-desk/actions/runs/52450983356) (`6da9d90`, #124). The service of the AI was simulated. The reviewers brought them about in a browser or at the core:

| What | What the reviewers saw in the second round | Passed |
|---|---|---|
| Damaged data | damaged, cut and empty files are named at the spectrum, and the sound ones beside them open. But a Bruker spectrum without `procs` had a wrong axis; corrected since | no |
| Damaged project | damaged at many places: all 14 steps put together again, the loss is named, the file itself is left alone | yes |
| No solution | the entries that contradict each other are named, mixed-up hydrogen counts as well (17 of 17) | yes |
| Too many solutions, time over | told apart beside the candidates and in the report, not in the list of searches; corrected since | no |
| No network | said, tried again, and the run goes on or can be continued (simulated) | yes |
| Quota used up | named with day and time, and continued from the same place (simulated) | yes |
| Refusal by the model | named and explained with what can be done next; nothing is changed (simulated) | yes |
| Crash in the middle | nothing confirmed is lost, and an AI run goes on. Working copies of finished work can be left over; corrected since | yes |

The loss of data found in the first round, when somebody else's version arrives while the app writes its own, was tried again 40 times: all 40
versions were kept.

**State: partly.** The two that did not pass have not been examined again. A real quota or refusal was never met.

## 8. Speed

Usable within 2 seconds, a 1D spectrum in 200 ms, a 2048 × 2048 spectrum at 60 frames per second, nothing blocks the window for more than
100 ms; measured on a named computer.

**Evidence.** [performance.md](dev/performance.md), the packaged app on an Apple M2 (`1020088`): 0.45 to 0.48 s, 54 to 73 ms, 59.5 to 60 frames per
second, longest block 50 ms. The flow `06-speed` measures the same in every run of *Packages*. A reviewer confirmed the last three on an
Apple M2.

**State: partly.** The very first start after installing takes longer than 2 seconds: 2.6 to 3.5 s on that Mac, and on GitHub's machines with
macOS mostly 2.4 to 3.9 s, but 11.7 s in [run 52450983356](https://github.com/steinbeck/ailsa-desk/actions/runs/52450983356); why is not known. Linux and Windows needed 0.9 s there, Linux up to 3.6 s in earlier
runs. The same flow starts the app again after that: 1.1 s with macOS, 0.4 s with Linux, 0.7 s with Windows. No frame took
longer than 89 ms.

## 9. List of features

Every entry of [`features.json`](../features.json) has passed its check or is named as a known gap, and no gap concerns points 1 to 3.

**Evidence.** The six reviewers judged all 162 entries twice, at `f800788` and at `7aaa8e9`. A behaviour passed only if it was seen and the check
written down for it was met as well.

| Area | Of | Passed, first round | Passed, second round |
|---|---:|---:|---:|
| Opening data | 26 | 12 | 22 |
| Processing and measuring | 24 | 15 | 18 |
| Elucidation | 38 | 14 | 27 |
| Known compounds | 3 | 3 | 3 |
| Working with an AI | 27 | 10 | 22 |
| Projects | 9 | 6 | 8 |
| Report and export | 5 | 1 | 5 |
| Tour, help, languages, accessibility | 15 | 6 | 11 |
| Speed, robustness, privacy | 8 | 5 | 5 |
| Release | 7 | 0 | 0 |
| **All** | **162** | **72** | **121** |

The first round had 45 serious findings, the second two (`solve-10`, `solve-23`). Of the 41 that did not pass:

- **Not tried or not shown, 16:** six need a release, one an update from it; processed 2D data of JEOL and real UV/Vis files; cross-peaks measured on
  four compounds only; gestures on Windows and Linux and with real devices, two entries; opening by double-click; hostile instructions in data with a
  real AI; the example solved by an AI alone; the blind test, whose result came after the round.
- **Reported as corrected, not examined again:** `solve-04`, `-05`, `-06`, `-07`, `-10`, `-14`, `-15`, `-24`, `-29`, `-32`, `ai-20`, `ai-25`, `open-12`,
  `open-25`, `quality-05`, `around-12`.
- **Still open:** `solve-23`, `process-03`, `-05`, `-14`, `around-03`, `-11`, `quality-01`, `-08`, `release-05`. What they mean for people is in the
  [known gaps](../README.md#known-gaps).

**State: partly.** The marks in `features.json` stay unset until a reviewer has seen the corrections. Two entries concern point 2.

## 10. Project on GitHub

A complete open-source project: documents, forms, protected main branch, checks on all systems, scanners, releases by tag with checksums, bill of
materials, proof of origin and the source of LSD, a website with guide and developer documentation. CI on `main` is green.

**Evidence.** CI on `main` is green on macOS, Windows and Linux: [run 52450064592](https://github.com/steinbeck/ailsa-desk/actions/runs/52450064592) (`7aaa8e9`), 21 jobs, more than 830 tests on each system. *Packages*
is red there and green with the correction of #124 (see point 1). Community profile 100 %. No open finding of CodeQL
and secret scanning on 2026-12-28. [Website](https://steinbeck.github.io/ailsa-desk/): every page checked with axe-core in light, dark, at the
width of a phone and with a contrast theme. `main` cannot be rewritten; its checks are required, with an exception for the maintainer.

The release workflow was played through once without publishing on 2026-12-28, [run 52355074014](https://github.com/steinbeck/ailsa-desk/actions/runs/52355074014) (`70f1232`, older than the present state): packages,
checksums, three bills of materials, the source of LSD, and a signed description for updates, which an app with the keys of this version accepts.

**State: partly.** There is no release. Publishing and the proof of origin have never run, and *Packages* has to be green on `main` at the commit of the
release. The licences of the packages of interface and shell are not compared with the list of allowed ones; only new ones are held
against a list of forbidden ones.

## 11. Fresh eyes

Somebody who knows only the assignment and this page goes through everything, operates the app and finds nothing serious any more.

**Evidence.** None. The reviewers of the features each saw a part, and they found serious things.

**State: open.**

## Corrections

- 2026-12-28: An earlier version of this page said that the flow with an AI had passed in CI with a stand-in, in run 52335571758. It had been left
  out on all three systems. The file of results marks a flow that was left out as "ok", and the log had not been read. Found by a
  reviewer. Every other statement was then compared with its log or its source again.
