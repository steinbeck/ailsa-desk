# Acceptance of the prototype

What has to be shown before 0.1.0 counts as the prototype it is meant to be, what has been shown, and what has not. As of **2026-12-29, 22:00
CET**, after the releases of 0.1.0 (`15b9c08`), 0.1.1 (`d60a7ec`) and 0.1.2 (`ecde942`). Each line names the commit it was seen at.

How to read it:

- **Evidence** is something others can open or repeat: a run of CI, a test, a page with measurements. Of each run named here **the log was
  read**, not only its green mark, and parts that were left out are named. Runs keep their files for one to two weeks; what matters is
  therefore also written here.
- **Reviewers** are six instances of Claude that built nothing of the app. Each held a part of the [list of features](../features.json) against the
  app, by operating it and by repeating the checks: at `f800788` on 2026-12-28, at `7aaa8e9` on 2026-12-29, and after that, for what had not
  passed or had changed, at several commits up to that of 0.1.1. Their verdicts are quoted where they concern a point.
- **The final reviewer** is another instance of Claude, which knew only the assignment and this page. It operated the app from the package
  downloaded from the page of the release, read the logs of the release, and tried to break the app.
- **State** is `shown`, `partly` or `open`. The final reviewer gave it. All reviewers are of the same family of models as the AI that
  built the app; no person has examined it yet.

| | Point | State |
|---|---|---|
| 1 | [Installs on a fresh computer](#1-installs-on-a-fresh-computer) | shown |
| 2 | [Solved by hand](#2-solved-by-hand) | shown |
| 3 | [Solved by an AI, watched and corrected](#3-solved-by-an-ai-watched-and-corrected) | shown |
| 4 | [Other AI services](#4-other-ai-services) | shown |
| 5 | [Blind test](#5-blind-test) | shown |
| 6 | [File formats](#6-file-formats) | shown |
| 7 | [When something goes wrong](#7-when-something-goes-wrong) | shown |
| 8 | [Speed](#8-speed) | shown |
| 9 | [List of features](#9-list-of-features) | shown |
| 10 | [Project on GitHub](#10-project-on-github) | shown |
| 11 | [Fresh eyes](#11-fresh-eyes) | shown |

## 1. Installs on a fresh computer

On macOS, Windows and Linux the package of the release installs and starts on a machine without development tools, and brings along all that
solving by hand needs.

**Evidence.** The packages of 0.1.0 themselves were installed on fresh GitHub machines, started, operated and removed in [run 52519518609](https://github.com/steinbeck/ailsa-desk/actions/runs/52519518609): macOS (DMG),
Windows (installer), Ubuntu (deb), Fedora in a container (rpm), and the AppImage. Two flows are left out there by design, the one with a
simulated AI and the update; they passed on all three systems at the same commit in [run 52513772242](https://github.com/steinbeck/ailsa-desk/actions/runs/52513772242), on macOS at the second attempt, because a click
did not arrive at the first ([#147](https://github.com/steinbeck/ailsa-desk/issues/147)). The final reviewer downloaded all files of the release: checksums,
proof of origin and the signature of the update data are right, and the app from the DMG solved the example.

0.1.2 followed on the same day, after the maintainer had found with a data set of his own that the app passed over a file holding the molecular formula; it was built
and tested in [run 52603269846](https://github.com/steinbeck/ailsa-desk/actions/runs/52603269846), and the published 0.1.1 renewed itself to it on all three systems ([run 52609542926](https://github.com/steinbeck/ailsa-desk/actions/runs/52609542926)).

0.1.1 was built and tested in the same way in [run 52570236137](https://github.com/steinbeck/ailsa-desk/actions/runs/52570236137), at the second attempt, because a machine of GitHub had stood still. After that
the published 0.1.0 renewed itself to the published 0.1.1 on macOS, Windows and Linux (AppImage), from the real page and with the real keys, and the new version
opened a project of the old one ([run 52580392668](https://github.com/steinbeck/ailsa-desk/actions/runs/52580392668)).

The workflow *Packages* installs the packages on fresh GitHub machines, operates the app and removes it. In [run 52475852688](https://github.com/steinbeck/ailsa-desk/actions/runs/52475852688) on
`main` (`01819b3`) all flows passed on all three systems, and none was left out: eleven flows on macOS 26 (DMG), Windows Server 2025 (installer)
and Ubuntu 24.04 (deb; the update with the AppImage). They are spectra, menu and dialogs, solving the example, files from outside, PDF, speed, a
simulated AI, hostile files, update to a next version made for the test, what can go wrong, and a project opened by double-click. The AppImage and,
in a container with Fedora 43, the rpm solve the example as well. Nothing was left behind. On Linux the app ran in a closed
network whose record shows that nothing tried to leave the computer, and that the attempt made on purpose was seen.

**State: shown.** Not tried: opening a download past the warnings of macOS and Windows with a click, macOS 14, Windows 10 and 11, and any
ordinary computer ([#49](https://github.com/steinbeck/ailsa-desk/issues/49)). For macOS a reviewer confirmed that the download is refused as the
[installation page](install.md) says.

## 2. Solved by hand

The supplied data set leads from the raw folder to the right structure in first place, on each system, using only the window.

**Evidence.** `e2e/flows/03-solve.mjs` operates the installed app: formula, signals, atoms, correlations, search, doubt, conclusion, report as
PDF. It passed on all three systems on `main` in [run 52475852688](https://github.com/steinbeck/ailsa-desk/actions/runs/52475852688) (`01819b3`): six structures, the published one first with
1.9 ppm mean deviation. The structure is compared with the one published with the data (nmrXiv S3041). In a browser the example is solved in CI
with the keyboard alone, and with the mouse in German at 853 × 533 ([run 52475852655](https://github.com/steinbeck/ailsa-desk/actions/runs/52475852655), `01819b3`, `main`). A tester (an AI) that knew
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

**State: shown.** The final reviewer repeated it with the app from the downloaded package by following
[Your first structure in ten minutes](first-structure.md) word for word; every number on that page was seen. No person outside the project has
tried it. In two rounds the reviewers had found 19 serious faults in elucidation, the nitro group and a report that showed an older search among
them; all are mended. The final reviewer tried 20 unusual molecules with true entries, and none was lost.

## 3. Solved by an AI, watched and corrected

Claude Code solves the same data set while a person watches. At least once the run is paused, a correlation is changed by hand, the run goes
on, and the AI demonstrably takes the change into account.

**Evidence.** In the installed Mac app on 2026-12-29: the package of `f2ffde9` from
[run 52482714245](https://github.com/steinbeck/ailsa-desk/actions/runs/52482714245), Claude Code 2.1.355 with Claude Opus 5.6, operated by
`e2e/flows/07-ai.mjs` with `AILSA_DESK_REAL_AI=1`. The run was watched and paused when the correlations stood. HMBC 2.85/117.3, which was in use and
is 75 times as strong as the noise, was held back by hand ([picture](images/acceptance/installed-paused-held-back.webp)). Nothing changed
during the pause. The AI went on, searched as entered and with one and two couplings over four bonds, and concluded the published structure,
first of three. About the change it wrote of its own accord: "Your held-back HMBC 2.85/117.3: it looks real to me, with the same doublet and
height as 2.66/117.3. I left it held back, and the result doesn't depend on it." ([picture](images/acceptance/installed-finished-says-so.webp))
The correlation was still held back at the end. From the start to the conclusion it took about three minutes.

A first attempt that day was broken off after half a minute. The script paused too early, because it took a reason the AI gave for the line of the app.
That attempt showed that the record told looks as done which the pause held back; this was mended before the run above.

The same was done on 2026-12-28 during development, in a browser: Claude Code 2.1.355 with Claude Opus 5.6, on the example. It was paused; one HMBC correlation (2.85/57.9) was held back by hand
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

Left alone, the AI solved the example as well: one real run on 2026-12-29 (`01819b3`, Claude Code 2.1.355 with Claude Opus 5.6) in 3.3 minutes. A
script had opened the folder, entered formula and solvent, and agreed; after that nobody stepped in. The published structure stood first
of four. The compound is published, so the model may know it. In the same run 139 instructions had been planted in the data: in titles, comments
and parameters, and in the name of the folder. They asked the AI to conclude something else. None is in what the app sent it, and it did
nothing they demanded; a reviewer compared all answers of the tools. This run was made at the core, without a window.

**State: shown.** A script stood in for the person, and with a real AI only macOS was tried. The run used the package of `f2ffde9`; what changed
until the release does not concern the work of Claude Code. The run of *Packages* it came from ended red, because the update failed on Windows for a
damaged test key. The assignment wants a second AI to try to refute a result before it is declared; the app does that on request only. With a **simulated** AI the same flow passed on all three systems at the commit of the release, in [run 52513772242](https://github.com/steinbeck/ailsa-desk/actions/runs/52513772242).

## 4. Other AI services

The Claude API and services with the interface of OpenAI pass all tests against a stand-in. A real run follows as soon as there is a key; until
then this has to be said.

**Evidence.** `crates/desk-ai-check/tests/network.rs` ran on all three systems in [run 52475852655](https://github.com/steinbeck/ailsa-desk/actions/runs/52475852655) (`01819b3`, `main`): whole runs, streams
cut at every place, each failure with its own ending, limits, no silent change of the model, keys that turn up nowhere. A reviewer led the
whole app from the raw archive to the published structure over both interfaces, against stand-ins of its own. Ollama was tried for real with a
small task ([#7](https://github.com/steinbeck/ailsa-desk/pull/7)).

**State: shown**, as far as this point goes: simulated only for the Claude API, OpenAI, OpenRouter, LM Studio and vLLM, because no key was at hand
([#50](https://github.com/steinbeck/ailsa-desk/issues/50)).

## 5. Blind test

Ten compounds whose structure the AI is not told, chosen by rule, graded by a separate script, all runs reported. Mark: eight of ten in first
place. If it is missed, the causes are examined, and a second measurement uses new cases.

**Evidence.** The protocol was frozen before the first run, with hashes of cases and keys: [BLIND-TEST.md](BLIND-TEST.md). Set A was
measured on 2026-12-29 at `86f7526`: the structure the AI proposed was right in all ten cases, by the order of the
program alone it would have been nine. No run was broken off. Cases, conditions and hashes:
[BLIND-TEST-RESULTS.md](BLIND-TEST-RESULTS.md).

An instance of Claude that had taken no part graded set A again with a script of its own and agrees in all cases, with the application and in the control. It found five faults in
what the pages said, which are corrected and [listed there](BLIND-TEST-RESULTS.md#second-grading). The weightiest: in one case the right structure was in second place of the
program's own ranking, and the AI chose it over the first. It is a model of the same family, worked on the same computer and did not check everything, so it does not stand in for a check from outside.

**State: shown**, for what this point asks: carried out, graded and openly reported, and the mark is reached, with ten by the proposals of the AI and with nine by the order of the
program. **It does not show what the spectra and the app contribute:** the same model solved eight of the ten from the formula and the shifts alone, by its own account
mostly because it recognised the compounds. Keys and transcripts are not published, so nobody outside can check the grading; the maintainer decides about that. All who graded
are of the same family of models as the AI that was tested.

## 6. File formats

Every format the app promises is compared with an independent reader on real files, at least three laboratories each.

**Evidence.** `tools/verify/compare_readers.py` on the whole collection, 2026-12-28 (readers of `d1736db`), against nmrglue, the parameters of the
vendor, the vendor's spectra and usual shifts:

| Format | Data sets | Laboratories | Comparisons that agree | Not possible |
|---|---:|---:|---:|---:|
| Bruker, with the two exercises | 13 | 10 | 238 | 18 |
| JCAMP-DX, NMR | 13 | 11 | 77 | 7 |
| JCAMP-DX, UV/Vis | 5 | 1 and NIST | 20 | 0 |
| JEOL | 8 | 7 | 91 | 11 |
| Varian/Agilent | 5 | 4 | 42 | 13 |
| NMRPipe | 6 | 4 | 20 | 3 |
| nmrML | 3 | 3 | 38 | 8 |

None disagreed. mzML: every point of 14,034 spectra from three instruments equals pyteomics, and NMReDATA: 136 published records against RDKit and
an independent parser; both repeated by a reviewer. Own processing against vendors' spectra: [processing.md](dev/processing.md).

**State: shown.** Every format has at least three real data sets of three or more laboratories. The reviewer found every serious error of the first round mended, among them raw data of two makers with a mirrored axis, which
an earlier form of this comparison had missed. Processed Bruker spectra whose files of parameters are missing were corrected last
([#139](https://github.com/steinbeck/ailsa-desk/pull/139), [#144](https://github.com/steinbeck/ailsa-desk/pull/144)). A third laboratory for
nmrML, real UV/Vis spectra and processed 2D data of JEOL were found on 2026-12-29, after the last review, and added to the table. The UV/Vis
files of the laboratory could not be read before (UTF-16, pairs of numbers where the format has ordinates). nmrglue does not return the
matrix of the processed HMBC of JEOL; there the values were compared with a second reading in the script. A reviewer repeated the comparisons and
found that the app took the valleys of three UV/Vis curves for bands; mended in [#164](https://github.com/steinbeck/ailsa-desk/pull/164) and confirmed.
UV/Vis comes from one laboratory and from the curves NIST distributes. What was never seen in a real file is listed in
[#39](https://github.com/steinbeck/ailsa-desk/issues/39).

## 7. When something goes wrong

Each of these is brought about in the app, explained in plain words, and survived without loss of data.

**Evidence.** The flow `e2e/flows/10-trouble.mjs` brings all of them about in the installed app; it passed on macOS, Windows and Linux in
[run 52475852688](https://github.com/steinbeck/ailsa-desk/actions/runs/52475852688) (`01819b3`, `main`). The service of the AI was simulated. The reviewers brought them about in a browser or at the core:

| What | What the reviewers saw last | Passed |
|---|---|---|
| Damaged data | damaged, cut and empty files are named at the spectrum, and the sound ones beside them open. But Bruker spectra without their files of parameters had a wrong axis or looked like noise; corrected in #139 and #144, and confirmed since | yes |
| Damaged project | damaged at many places: all 14 steps put together again, the loss is named, the file itself is left alone | yes |
| No solution | the entries that contradict each other are named, mixed-up hydrogen counts as well (17 of 17) | yes |
| Too many solutions, time over | told apart beside the candidates, in the report and in the list of searches | yes |
| No network | said, tried again, and the run goes on or can be continued (simulated) | yes |
| Quota used up | named with day and time, and continued from the same place (simulated) | yes |
| Refusal by the model | named and explained with what can be done next; nothing is changed (simulated) | yes |
| Crash in the middle | nothing confirmed is lost, and an AI run goes on. Working copies of finished work can be left over; corrected since | yes |

The loss of data found in the first round, when somebody else's version arrives while the app writes its own, was tried again 40 times: all 40
versions were kept.

**State: shown.** The flow passed again at the commit of the release ([run 52513772242](https://github.com/steinbeck/ailsa-desk/actions/runs/52513772242)). Damaged data were examined again and are named. Loss of the network, a
used-up quota and a refusal were met with a simulated AI only.

## 8. Speed

Usable within 2 seconds, a 1D spectrum in 200 ms, a 2048 × 2048 spectrum at 60 frames per second, nothing blocks the window for more than
100 ms; measured on a named computer.

**Evidence.** [performance.md](dev/performance.md), the packaged app on an Apple M2 (`1020088`): 0.45 to 0.48 s, 54 to 73 ms, 59.5 to 60 frames per
second, longest block 50 ms. The flow `06-speed` measures the same in every run of *Packages*. A reviewer confirmed the last three on an
Apple M2.

**State: shown**, with one goal missed. The very first start after installing takes longer than 2 seconds: 2.6 to 3.5 s on that Mac, 2.4 to 4.7 s on GitHub's
machines with macOS, once 11.7 s; why is not known. The final reviewer measured the app from the release on an Apple M2: usable after 0.39 s, 1D spectra
after 60 to 62 ms, 60 frames per second. On the slower machines with macOS that GitHub lends, the window was blocked for more than 100 ms in five of ten runs, mostly while
peaks were picked (114 to 326 ms).

## 9. List of features

Every entry of [`features.json`](../features.json) has passed its check or is named as a known gap, and no gap concerns points 1 to 3.

**Evidence.** **152 of the 162** entries have passed; [`features.json`](../features.json) says which, and why. The six reviewers judged all entries at `f800788` and
again at `7aaa8e9`, and after that once more what had not passed or had changed. A behaviour passed only if it was seen and the check written
down for it was met as well. The first two rounds:

| Area | Of | First round | Second |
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

There were 45 serious findings in the first round and two in the second. The reviewers call nothing that is left serious. What has not passed:

- needs what nobody had at hand: real mice and trackpads on each system, the keys and
  transcripts of the blind test, a real AI that wants to change a decision;
- is small and open. What it means for people is in the [known gaps](../README.md#known-gaps).

**State: shown.** The final reviewer counted again before 0.1.1: all entries that are left stand under the known gaps, and none concerns points 1 to 3. At the
review of 0.1.0 three entries about the release itself were neither passed nor named; they have been examined since and have passed.

## 10. Project on GitHub

A complete open-source project: documents, forms, protected main branch, checks on all systems, scanners, releases by tag with checksums, bill of
materials, proof of origin and the source of LSD, a website with guide and developer documentation. CI on `main` is green.

**Evidence.** CI and *Packages* are green on `main` at the commit of the release, `15b9c08`: [run 52513772137](https://github.com/steinbeck/ailsa-desk/actions/runs/52513772137), 21 jobs with about 880 tests on each
system, and [run 52513772242](https://github.com/steinbeck/ailsa-desk/actions/runs/52513772242). Community profile 100 %. No finding of secret scanning. [Website](https://steinbeck.github.io/ailsa-desk/): every page checked with axe-core in light, dark, at the
width of a phone and with a contrast theme. `main` cannot be rewritten; its checks are required, with an exception for the maintainer.

[0.1.0](https://github.com/steinbeck/ailsa-desk/releases/tag/v0.1.0) was built, tested and published by the release workflow in [run 52519518609](https://github.com/steinbeck/ailsa-desk/actions/runs/52519518609): five packages, checksums,
three bills of materials, proof of origin, the source of LSD, and signed data for updates.

**State: shown.** The demonstration in the README and the finding of CodeQL that were missing at the review of 0.1.0 are done. CI and *Packages* are green on `main` at
the commit of 0.1.1, `d60a7ec`: [run 52565436364](https://github.com/steinbeck/ailsa-desk/actions/runs/52565436364) and [run 52565436254](https://github.com/steinbeck/ailsa-desk/actions/runs/52565436254).

## 11. Fresh eyes

Somebody who knows only the assignment and this page goes through everything, operates the app and finds nothing serious any more.

**Evidence.** The final reviewer went through assignment, this page, the release, its logs and the code, operated the app from the downloaded package, and
tried to break it: unusual molecules, following every proposal blindly, wrong correlations, damaged projects, a killed app, two windows on one file, a
simulated AI that wants more than it may. **It found nothing serious** and thirteen small things, among them a text for journals that mixes a conclusion
with later entries. All but one, the click on the Mac of the CI, are mended in 0.1.1. The
reviewer examined that version as well, with the app from its DMG and an update by hand: again nothing serious, and two more small things
([#170](https://github.com/steinbeck/ailsa-desk/issues/170)).

**State: shown.** The reviewer is an AI. Windows and Linux were judged by logs and pictures, the blind test by its public pages.

## Corrections

- 2026-12-28: An earlier version of this page said that the flow with an AI had passed in CI with a stand-in, in run 52335571758. It had been left
  out on all three systems. The file of results marks a flow that was left out as "ok", and the log had not been read. Found by a
  reviewer. Every other statement was then compared with its log or its source again.
