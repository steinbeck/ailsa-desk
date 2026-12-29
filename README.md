# Ailsa-Desk

A desktop app for working out the structure of a compound from its NMR spectra (computer-assisted structure elucidation,
CASE). For macOS, Windows and Linux, free for any use under the MIT licence.

**[Website with installation, help and documentation](https://steinbeck.github.io/ailsa-desk/)**

[![CI](https://github.com/steinbeck/ailsa-desk/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/steinbeck/ailsa-desk/actions/workflows/ci.yml)

> [!IMPORTANT]
> **This is a prototype for trying out. Check every result yourself before you rely on it or publish it.**
>
> - It proposes a **constitution**. Stereochemistry is not determined.
> - The packages are **not signed** by Apple or Microsoft. macOS says that it could not verify the app: choose *Done*, then *System Settings →
>   Privacy & Security → Open Anyway*. Windows says "Windows protected your PC": choose *More info → Run anyway*. With Smart App Control
>   switched on, Windows does not open it at all. [Step by step, with the checksum first](docs/install.md)
> - In the **blind test** an AI solved 10 of 10 cases with the app. But the same model solved 8 of these 10 **without spectra and without the
>   app**, from the formula and the shifts alone, mostly compounds it said it recognised. So the test does not show how well it does with
>   compounds nobody has described. [Results](docs/BLIND-TEST-RESULTS.md)

**Download:** [the first preview, 0.1.0](https://github.com/steinbeck/ailsa-desk/releases/latest), for macOS, Windows and Linux.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/spectra-dark.webp">
  <img src="docs/images/spectra-light.webp" alt="Window with the HMBC spectrum in the middle, cross-peaks circled; on the left the list of atoms with their shifts, on the right six remaining structures with the best one drawn, and the record of all steps.">
</picture>

## What it does

This is what the app is made for. How much of it has been confirmed so far is under [State of the work](#state-of-the-work).

<img src="docs/images/demo.webp" alt="Seven pictures of the app, one after the other, half a minute in all: signals of the 13C spectrum picked; atoms proposed; the HMBC spectrum with circled cross-peaks; the table of correlations; two candidates side by side; what speaks against the first one; the conclusion.">

*From the raw data to the structure in half a minute. [The same in steps you can follow](docs/first-structure.md).*

You drop the folder from the spectrometer into the app and state the molecular formula. The app reads the spectra, proposes
atoms and correlations, and searches for **all** constitutions that agree with them, not for one that fits. After each change
the number of remaining structures is brought up to date. The candidates are ranked by predicted 13C shifts, with the deviation
of every atom.

Every cross-peak you use rules structures out, and one wrong one can rule out the right structure. So the app shows what a
result rests on:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/doubts-dark.webp">
  <img src="docs/images/doubts-light.webp" alt="Table of doubtful correlations. For each it says how many structures are left if the correlation spans two to three bonds, up to four bonds, or is not used.">
</picture>

*What if this correlation spans four bonds, or is not one at all?*

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/correlations-dark.webp">
  <img src="docs/images/correlations-light.webp" alt="Table with carbons as rows and protons as columns. Filled circles are used correlations, dashed ones are held back, struck through ones are rejected.">
</picture>

*All correlations at once. The kind of line says how certain something is; colour only repeats it.*

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/compare-dark.webp">
  <img src="docs/images/compare-light.webp" alt="Two candidates side by side with observed and predicted shifts for each carbon and the deviations as bars.">
</picture>

*Two candidates side by side. Rows in which they differ most stand first.*

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ai-dark.webp">
  <img src="docs/images/ai-light.webp" alt="Window for starting an AI: service, a remark for it, a limit, and a list of what leaves this computer, with a box to agree for this project.">
</picture>

*An AI can work on the case, if you want that. Before anything leaves the computer you see what it is and who gets it.*

The pictures show the supplied example, measured by Miguel Gilabert, National University of Tucumán
([nmrXiv S3041](https://doi.org/10.57992/nmrxiv.p232.s3041), CC BY 4.0).

### What it does not do

- It proposes a **constitution**. Stereochemistry is not determined.
- It gives no percentage for how certain a result is. Such numbers share 100 % among the structures presented, also when the
  right one is missing.
- It does not control spectrometers, and it does not replace the look at the spectrum.
- It sends nothing anywhere unless you start it: no telemetry, no account, no cloud.

## State of the work

Everything described on this page can be tried out. That does not mean that it is finished:

- **Shown:** the packages install on fresh build machines with macOS, Windows and Linux, solve the supplied example by hand and with a
  simulated AI, survive what can go wrong, update and are removed again.
- **Reviewed:** six reviewers, instances of Claude that built nothing of the app, held it against [162 behaviours](features.json) it is meant to
  show. They confirmed 72 in the first round and 147 of the 162 in the end; the rest stands under [known gaps](#known-gaps). A last one
  examined the published 0.1.0 without knowing the project and found nothing serious.
- **Measured:** the atoms and correlations the app proposes, taken over without a look, excluded the right structure in 7 of 15 test cases with
  known structure ([proposals.md](docs/dev/proposals.md#results)). A person or an AI has to go through them.
- **Not shown:** that people who did not build it solve cases of their own with it.

[docs/ACCEPTANCE.md](docs/ACCEPTANCE.md) has the evidence, the [roadmap](ROADMAP.md) the order of work.

### Known gaps

<!-- known gaps: begin, from changes/known-gaps.json -->
**Results**

- Only the constitution is proposed. Stereochemistry is not determined.
- The atoms and correlations the app proposes are a start, not a result. Taken over without a look, they excluded the right
  structure in 7 of 15 test cases. Go through every doubtful entry: one wrong correlation is enough.
  ([#44](https://github.com/steinbeck/ailsa-desk/issues/44))
- How well an AI does with compounds nobody has described is not known. In the blind test it may have remembered most of them,
  and nobody outside can check that test yet: answers and transcripts are not published.
- A conclusion is checked by a second AI only if you ask for it, because that uses more of your quota. Until then it is marked
  as not checked.

**Opening data**

- Non-uniformly sampled 2D data are recognised, but not reconstructed.
  ([#42](https://github.com/steinbeck/ailsa-desk/issues/42))
- 2D files from JEOL (.jdf) that were already processed in Delta were never tried, because no public one was found. Check the
  shifts, or open the raw data. ([#39](https://github.com/steinbeck/ailsa-desk/issues/39))
- UV/Vis spectra in JCAMP-DX were tried with a made-up file only. Compare the first ones with the program that wrote them.
  ([#39](https://github.com/steinbeck/ailsa-desk/issues/39))

**Working with spectra**

- The automatic phase can be off by 7 to 16 degrees at single lines. The app says so only if the vendor's processed spectrum is
  there. With raw data alone, look at the phase before you rely on weak or negative signals.
- In crowded 1H spectra the usual baseline correction leaves a remainder between strong lines. The smooth curve is often better
  there.
- How completely cross-peaks are found was measured on five known compounds only: 93 to 100 % of the visible HMBC correlations,
  with up to 60 extra peaks. Check weak ones by eye.
- Moving and enlarging spectra was tried on macOS only, and nowhere with a real mouse or trackpad. If the wheel moves a 2D map
  instead of changing its contour level, hold Alt, or use the slider or + and -.

**AI**

- Of the AI services, only Claude Code and Ollama were tried for real, Ollama with a small task. The others were tested against
  a stand-in. ([#50](https://github.com/steinbeck/ailsa-desk/issues/50))
- That a real AI asks before it changes a decision of yours has only been shown with a simulated one. Look at your decisions
  after a run.
- An AI asks before it brings back what you removed. Version 0.1.0 does not recognise removed integrals and removed atoms without
  a shift; look at them after a run. Later versions do.
- Notes in a project from somebody else reach the AI as if you had written them. Read them before you start a run.

**Installing and starting**

- The packages are not signed by Apple or Microsoft, so both systems warn. Windows with Smart App Control does not open the app
  at all. ([#47](https://github.com/steinbeck/ailsa-desk/issues/47))
- The app was tried on build machines, hardly on ordinary computers. ([#49](https://github.com/steinbeck/ailsa-desk/issues/49))
- There is no version for Macs with an Intel processor or for Windows on ARM.
  ([#48](https://github.com/steinbeck/ailsa-desk/issues/48))
- The very first start after installing takes 2.5 to 5 seconds on a Mac, on one build machine it took 12. Later ones take about
  a second or less.
- Updating from one published version to the next could not be tried yet, because this is the first.
- Installed as .deb or .rpm, the app does not update itself. It tells you about a new version and leads to its page.

**Saving**

- On memory sticks and most servers a version can be lost that arrives from elsewhere in the very last moment of saving. Do not
  work on the same project file there from two places at once.

**Appearance and language**

- Some habits of the systems are not met: the title bar does not name the project. Screen readers, scaling on Windows and real
  GNOME and KDE desktops were not compared at all.
- On Windows and Linux project files open by double-click, but carry an ordinary document icon.
- The drawing of spectra is checked by position, not against reference pictures. A fault on one system may go unnoticed.
- Some rare German error messages end with a few English words of the system.
<!-- known gaps: end -->

These are limits, not errors. Reported errors are [issues](https://github.com/steinbeck/ailsa-desk/issues); what is not read stands in
[docs/file-formats.md](docs/file-formats.md). What the reviewers found is summed up in [docs/ACCEPTANCE.md](docs/ACCEPTANCE.md).

## For whom

- **Chemists in the laboratory** who read 1H spectra with ease and HMBC with effort, and want result, reliability and next step.
- **NMR specialists** who want to check within minutes whether the data carry a result, and change the assumptions themselves.
- **Students and teachers** who want to see how signals become a structure.

## Install

The packages contain everything: engines, prediction, example. You need no Python and no compiler.

| System | File on the [page of the release](https://github.com/steinbeck/ailsa-desk/releases/latest) |
|---|---|
| macOS 14 or later, Apple silicon | `.dmg` |
| Windows 10 or 11, x64 | `.exe` |
| Linux, x86-64 | `.deb`, `.rpm` or `.AppImage` |

**The packages are not signed yet**, because the certificates cost money or need a published project first. macOS and Windows
will therefore warn when you open the app for the first time. [docs/install.md](docs/install.md) says how to check that the file is
the one we built, and how to open it without switching off any protection.

## First structure

**[Your first structure in ten minutes](docs/first-structure.md)** ([Deutsch](docs/first-structure.de.md)): every step with what you should see, and
what to do if you do not. In short:

1. Start the app and choose **Try the example**: six spectra of a natural product, C14H18O2. A tour of about ten minutes explains each
   step; you can leave it at any time.
2. Enter the formula at the top left.
3. The line above the spectra asks one question at a time: which lines are signals, what kind of carbon each one is, which protons
   are neighbours, which carbons are two or three bonds away. Answer it, or do something else instead.
4. On the right stands what is left. Look at **Doubts** before you look at the first candidate.
5. **Compare** shows the candidates side by side; **Conclude** writes down what you think, what supports it and what is open.

Your own data: drop a folder, a ZIP archive or a single file on the window. The original files stay as they are.
[Which formats can be read](docs/file-formats.md).

## Structure generator: LSD by Jean-Marc Nuzillard

The search for structures is done by [**LSD**](https://nuzillard.github.io/LSD/) (Logic for Structure Determination), written by
**Jean-Marc Nuzillard**, CNRS and University of Reims Champagne-Ardenne, who published it in 1991 and still maintains it. It does the
central step of this app. Ailsa-Desk contains LSD 3.5.3 unchanged, as a separate program under its own licence, the GNU General
Public License (version 2 or later), and talks to it through files. If you publish a structure found with Ailsa-Desk, cite LSD:

> Nuzillard, J.-M.; Massiot, G. Logic for structure determination. *Tetrahedron* **1991**, *47*, 3655–3664.
> [doi:10.1016/S0040-4020(01)80878-4](https://doi.org/10.1016/S0040-4020(01)80878-4)
>
> Nuzillard, J.-M.; Plainchont, B. Tutorial for the structure elucidation of small molecules by means of the LSD software.
> *Magn. Reson. Chem.* **2018**, *56*, 458–468. [doi:10.1002/mrc.4612](https://doi.org/10.1002/mrc.4612)

[NOTICE](NOTICE) names everything else this app is built on, among others RDKit, shiftpred, nmrglue, Surge and AILSA.

## Citing Ailsa-Desk

There is no article yet. Please cite the software with its version; [CITATION.cff](CITATION.cff) has the details, and GitHub formats
them under "Cite this repository".

## Who makes this

Most of the code and text is written by Claude, an AI model by Anthropic. [Christoph Steinbeck](https://github.com/steinbeck) started
the project and is responsible for it. How this works and what it means
for contributions is explained in [CONTRIBUTING.md](CONTRIBUTING.md). Ailsa-Desk is not a product of Anthropic and is not connected with
Bruker, Mestrelab Research, ACD/Labs or any other maker of NMR software or spectrometers; their names only say which files can be read.

## Taking part

[Questions and ideas](https://github.com/steinbeck/ailsa-desk/discussions) ·
[Report an error](https://github.com/steinbeck/ailsa-desk/issues/new/choose) ·
[Contribute](CONTRIBUTING.md) ·
[Architecture](docs/ARCHITECTURE.md) ·
[Report a vulnerability in private](SECURITY.md)

Please never attach unpublished spectra to a public issue.

## Licence

[MIT](LICENSE). LSD is under the GPL, see above; its source code comes with every release.
