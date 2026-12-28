# Acceptance of the prototype

What has to be shown before 0.1.0 counts as the prototype it is meant to be, what has been shown so far, and what has not. As of
**2026-12-28, 16:30 CET**, commit `3aa6aef` unless a line names another one.

How to read it:

- **Evidence** is something others can open or repeat: a run of CI, a test, a page with measurements. Runs of CI keep their files for
  one to two weeks; what matters is therefore also written here.
- **State** is `shown`, `partly` or `open`. `shown` is given by a reviewer who did not build the thing, not by its author. Nothing has been
  reviewed that way yet, so no point says `shown`.
- *Operated* means that the installed app was used with real mouse and keyboard input; *simulated* that a test took the place of a part
  (an AI service, a full disk); *not tried* means just that.

| | Point | State |
|---|---|---|
| 1 | [Installs on a fresh computer](#1-installs-on-a-fresh-computer) | partly |
| 2 | [Solved by hand](#2-solved-by-hand) | partly |
| 3 | [Solved by an AI, watched and corrected](#3-solved-by-an-ai-watched-and-corrected) | open |
| 4 | [Other AI services](#4-other-ai-services) | partly |
| 5 | [Blind test](#5-blind-test) | open |
| 6 | [File formats](#6-file-formats) | partly |
| 7 | [When something goes wrong](#7-when-something-goes-wrong) | partly |
| 8 | [Speed](#8-speed) | partly |
| 9 | [List of features](#9-list-of-features) | open |
| 10 | [Project on GitHub](#10-project-on-github) | partly |
| 11 | [Fresh eyes](#11-fresh-eyes) | open |

## 1. Installs on a fresh computer

On macOS, Windows and Linux the package of the release installs and starts on a machine without development tools, and brings along all that
solving by hand needs.

**Evidence.** The workflow *Packages* builds DMG, installer, AppImage, deb and rpm, installs them on fresh GitHub machines and removes them
again. In [run 52315737209](https://github.com/steinbeck/ailsa-desk/actions/runs/52315737209) (commit `642ec5b`) all packages were built;
installing worked on macOS 26, Windows Server 2025 and Ubuntu 24.04, and the app started on the first two.

**State: partly.** That run is red: removing the app left something behind on all three systems, and on Linux the test tools could not be
fetched, so the app was not operated there. Corrections are merged, a run with them has not finished. No run of *Packages* has been green so
far. Not tried: a release downloaded from GitHub with the warnings of macOS and Windows, AppImage and rpm (on Linux the deb is installed), an
ordinary computer
([#49](https://github.com/steinbeck/ailsa-desk/issues/49)).

## 2. Solved by hand

The supplied data set leads from the raw folder to the right structure in first place, on each system, using only the window.

**Evidence.** `e2e/flows/03-solve.mjs` operates the installed app: formula, signals, atoms, correlations, search, doubt, conclusion. In the
run named above it passed all eight steps on macOS and on Windows: six structures, the published one first with 1.9 ppm mean deviation. The same
way runs in CI with the keyboard alone, and in German at 853 × 533 (job *Interface in use*,
[run 52317530580](https://github.com/steinbeck/ailsa-desk/actions/runs/52317530580), commit `9ab352d`). The structure is compared with the
one published with the data (nmrXiv S3041).

**State: partly.** Linux: in a browser on the page as it is packed, not yet in the installed app.

## 3. Solved by an AI, watched and corrected

Claude Code solves the same data set while a person watches. At least once the run is paused, a correlation is changed by hand, the run goes
on, and the AI demonstrably takes the change into account.

**Evidence.** The parts have tests: pausing, taking over, news of what a person changed, protection of human decisions
(`crates/desk-ai-check/tests/conductor.rs`, `app.rs`; `crates/desk-core/tests/guard.rs`). One development case was solved by Claude Code
through the core, without the window.

**State: open.** The run described here has not been made.

## 4. Other AI services

The Claude API and services with the interface of OpenAI pass all tests against a stand-in. A real run follows as soon as there is a key; until
then this has to be said.

**Evidence.** `crates/desk-ai-check/tests/network.rs`, on all three systems in CI: whole runs, streams cut at every place, each failure
with its own ending, limits, no silent change of the model, keys that turn up nowhere. Ollama was tried for real with a small task over
both interfaces.

**State: partly.** Simulated only for the Claude API, OpenAI, OpenRouter, LM Studio and vLLM: no key was at hand
([#50](https://github.com/steinbeck/ailsa-desk/issues/50)).

## 5. Blind test

Ten compounds whose structure the AI is not told, chosen by rule, graded by a separate script, all runs reported. Mark: eight of ten in first
place. If it is missed, the causes are examined, and a second measurement uses new cases.

**Evidence.** The protocol was frozen before the first run, with hashes of cases and keys: [BLIND-TEST.md](BLIND-TEST.md).

**State: open.** No run has been made.

## 6. File formats

Every format the app promises is compared with an independent reader on real files, at least three laboratories each.

**Evidence.** `tools/verify/compare_readers.py` (nmrglue; values, axes, raw data against processed spectra), `check_mzml.py` (pyteomics,
pymzML), `check_nmredata.py` (RDKit, 130 published files). For Bruker and JCAMP-DX: 406 comparisons passed, none failed, 50 not possible. Own
processing against vendors' spectra: [processing.md](dev/processing.md). Sources of the files: [testdata/README.md](../testdata/README.md).

**State: partly.** nmrML: two laboratories instead of three. UV/Vis in JCAMP-DX: no real file found. Variants never seen in a real file are
listed in [#39](https://github.com/steinbeck/ailsa-desk/issues/39).

## 7. When something goes wrong

Each of these is brought about in the app, explained in plain words, and survived without loss of data.

| What | Evidence | Seen in the app |
|---|---|---|
| Damaged file | `crates/spectro-io/tests/damaged.rs`, fuzzing (`fuzz/`); damaged projects: `crates/desk-core/tests/damaged_files.rs` | damaged project, in a browser |
| No solution | `crates/case-engine/tests/insight.rs`: names the entries that exclude each other | not recorded |
| Too many solutions, time over | `crates/case-engine/tests/example.rs`, `surge.rs`; the engines themselves on all systems: `tests/engines` | not recorded |
| No network, quota used up, refusal by the model | `crates/desk-ai-check/tests/network.rs`, `claude_code.rs`; simulated | not recorded |
| Crash in the middle of work | `crates/desk-app/tests/around.rs`: the core is killed fifty times, nothing confirmed is lost | offer to go on, in a browser |

**State: partly.** Tested, but not yet gone through one by one in the installed app.

## 8. Speed

Usable within 2 seconds, a 1D spectrum in 200 ms, a 2048 × 2048 spectrum at 60 frames per second, nothing blocks the window for more than
100 ms; measured on a named computer.

**Evidence.** MacBook Air M2: while contour level or zoom change in the HMBC of the example, 95 % of the frames take 16.8 ms; processing takes
4 ms (1D, 64k points) to 173 ms (2D, 2048 × 2048, with baselines), see [processing.md](dev/processing.md#speed). GitHub's machines, first start of the
installed app until the core answers: 1.1 s on Windows, 3.7 s on macOS.

**State: partly.** The start on the Mac was too slow in that measurement, on a virtual machine; an ordinary Mac has not been measured with this
version. Time to the first 1D spectrum and blocked moments have not been measured. No measurement in CI.

## 9. List of features

Every entry of [`features.json`](../features.json) has passed its check or is named as a known gap, and no gap concerns points 1 to 3.

**Evidence.** `python3 tools/features.py summary`: 3 of 162 entries are marked as passed, by those who built them and not yet by a reviewer. CI makes
sure that no entry disappears or passes without evidence.

**State: open.** Most of the rest is built but not yet reviewed. Known gaps are
[labelled as such](https://github.com/steinbeck/ailsa-desk/issues?q=is%3Aissue+label%3A%22known+gap%22).

## 10. Project on GitHub

A complete open-source project: documents, forms, protected main branch, checks on all systems, scanners, releases by tag with checksums, bill of
materials, proof of origin and the source of LSD, a website with guide and developer documentation. CI on `main` is green.

**Evidence.** Community profile 100 %. [Website](https://steinbeck.github.io/ailsa-desk/): every page checked with axe-core in light, dark, at the width of
a phone and with a contrast theme; links to other places checked. `main` cannot be rewritten; its checks are required, with an exception for the
maintainer. CodeQL and secret scanning: no open finding on 2026-12-28. CI green on macOS, Windows and Linux:
[run 52317530580](https://github.com/steinbeck/ailsa-desk/actions/runs/52317530580) (commit `9ab352d`).

**State: partly.** There is no release, and the release workflow has never run. The run of CI for the newest commit has not finished; *Packages* is
red (point 1).

## 11. Fresh eyes

Somebody who knows only the assignment and this page goes through everything, operates the app and finds nothing serious any more.

**Evidence.** None yet.

**State: open.**
