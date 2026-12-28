# Acceptance of the prototype

What has to be shown before 0.1.0 counts as the prototype it is meant to be, what has been shown so far, and what has not. As of
**2026-12-28, 18:00 CET**. Each line names the commit it was seen at.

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
| 3 | [Solved by an AI, watched and corrected](#3-solved-by-an-ai-watched-and-corrected) | partly |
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

**Evidence.** The workflow *Packages* builds DMG, installer, AppImage, deb and rpm, installs them on fresh GitHub machines, operates the
app and removes it again. In [run 52333866544](https://github.com/steinbeck/ailsa-desk/actions/runs/52333866544) (commit `c0ea2bb`, branch of [#77](https://github.com/steinbeck/ailsa-desk/pull/77))
all six flows passed on macOS 26 (DMG), Windows Server 2025 (installer) and Ubuntu 24.04 (deb; the update flow uses the AppImage), and nothing was
left behind. The flows include an update to a next version made for the test, and the refusal of a changed one.

**State: partly.** That commit is not in `main` yet, where *Packages* is still red: in [run 52335571758](https://github.com/steinbeck/ailsa-desk/actions/runs/52335571758) (`1e3d92b`) the check
of the menu on macOS, a place where the test looks for a PDF on Linux, and the measurement of speed on all three failed. Not tried: a release
downloaded from GitHub with the warnings of macOS and Windows; macOS 14; Windows 10 and 11; any ordinary computer
([#49](https://github.com/steinbeck/ailsa-desk/issues/49)). The rpm was operated in a container with Fedora 43 only.

## 2. Solved by hand

The supplied data set leads from the raw folder to the right structure in first place, on each system, using only the window.

**Evidence.** `e2e/flows/03-solve.mjs` operates the installed app: formula, signals, atoms, correlations, search, doubt, conclusion. In
[run 52333866544](https://github.com/steinbeck/ailsa-desk/actions/runs/52333866544) (`c0ea2bb`) it passed on macOS, Windows and Linux: six structures, the published one first with 1.9 ppm mean
deviation. The same way runs in CI with the keyboard alone, and in German at 853 × 533 (job *Interface in use*,
[run 52335571824](https://github.com/steinbeck/ailsa-desk/actions/runs/52335571824), `1e3d92b`). The structure is compared with the one published with the data (nmrXiv S3041).

**State: partly.** Operated on all three systems, by a script of those who built it. A reviewer has to repeat it with the packages of the
release.

## 3. Solved by an AI, watched and corrected

Claude Code solves the same data set while a person watches. At least once the run is paused, a correlation is changed by hand, the run goes
on, and the AI demonstrably takes the change into account.

**Evidence.** A run of the real Claude Code (`claude-opus-5-6`, German interface) on the example, 2026-12-28, in the window during development.
It was paused; the correlation 2.85/57.9 was held back by hand
([picture](images/acceptance/ai-paused-correlation-changed.webp)); it went on. The AI said at once that it leaves this as the person set it and
would check later whether the result depends on it ([picture](images/acceptance/ai-goes-on.webp)). At the end it concluded the published structure,
first of six with 1.9 ppm, came back to the change and said that it makes no difference to the result
([picture](images/acceptance/ai-finished.webp)). It used about 1,050,000 tokens.

`e2e/flows/07-ai.mjs` plays the same in the installed app. In [run 52335571758](https://github.com/steinbeck/ailsa-desk/actions/runs/52335571758) (`1e3d92b`) it passed on all three systems with a
stand-in for Claude Code, which shows that the app does its part and nothing about the AI. Parts have tests of their own
(`crates/desk-ai-check/tests/conductor.rs`, `app.rs`; `crates/desk-core/tests/guard.rs`).

**State: partly.** One real run, with a script in the place of the person and not with an installed package. After the AI had finished, a later check
of that script failed; its cause is not recorded here.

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
installed app until the core answers (run 52333866544): 1.1 s on Windows, 3.2 s on macOS, 3.6 s on Linux.

**State: partly.** The first start on macOS and Linux was too slow in that measurement, on virtual machines; ordinary computers have not been
measured with this version. Time to the first 1D spectrum and blocked moments have not been measured. No measurement in CI.

## 9. List of features

Every entry of [`features.json`](../features.json) has passed its check or is named as a known gap, and no gap concerns points 1 to 3.

**Evidence.** `python3 tools/features.py summary`: 4 of 162 entries are marked as passed. Their evidence comes from those who built them; no
review is recorded. CI makes
sure that no entry disappears or passes without evidence.

**State: open.** Most of the rest is built but not yet reviewed. Known gaps are
[labelled as such](https://github.com/steinbeck/ailsa-desk/issues?q=is%3Aissue+label%3A%22known+gap%22).

## 10. Project on GitHub

A complete open-source project: documents, forms, protected main branch, checks on all systems, scanners, releases by tag with checksums, bill of
materials, proof of origin and the source of LSD, a website with guide and developer documentation. CI on `main` is green.

**Evidence.** Community profile 100 %. [Website](https://steinbeck.github.io/ailsa-desk/): every page checked with axe-core in light, dark, at the width of
a phone and with a contrast theme; links to other places checked. `main` cannot be rewritten; its checks are required, with an exception for the
maintainer. CodeQL and secret scanning: no open finding on 2026-12-28. CI green on macOS, Windows and Linux:
[run 52335571824](https://github.com/steinbeck/ailsa-desk/actions/runs/52335571824) (`1e3d92b`).

**State: partly.** There is no release, and the release workflow has never run. *Packages* is red on `main` (point 1).

## 11. Fresh eyes

Somebody who knows only the assignment and this page goes through everything, operates the app and finds nothing serious any more.

**Evidence.** None yet.

**State: open.**
