# Changelog

What changes for people who use the app. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), the version
numbers [Semantic Versioning](https://semver.org). Before 1.0 anything may still change; project files of older versions stay
readable.

## [Unreleased]

Made after the review described under 0.1.0, mostly because of it. No reviewer has looked at these changes yet.

### Added

- Each step in the record opens: its settings, what is new, changed or gone, and for an AI the exchange with the app word by word. What an
  AI only looked at, and changes that were refused, stand as quiet lines between the steps.
- The window follows an AI into the part of the spectrum it looks at, and a frame shows that part.
- The model is named in the bar as long as a run is on show; its instructions can be read in the app, with their version, which is
  also in the record.
- Spectra can be enlarged with the keyboard: `Z`, and with Shift back out. `B` chooses a region with the arrow keys, for every tool.
- A second AI can be asked to refute the conclusion, beside the conclusion and under *Doubts*, with a model of your choice. Its
  objections stand beside the conclusion and in the report.
- The AI bar shows how much of your subscription is used, as Claude Code reports it.
- The limit of an AI run can be changed while it works, and raised to go on when it is reached.

### Changed

- What is sent to an AI service and what is not stand side by side before you agree, on a small screen as well.
- A used-up quota is told with the day it is renewed, not only the time.
- When an AI wants to change what you decided, the question names the signal, what it is and what it would be, and why.
- An AI service whose price is not known is no longer called free, and a run there stops after a million tokens unless you say
  otherwise.
- A help article about working with an AI: what it gets, what it does not, and what an agreement covers.
- The report says what went into the search and who decided it: what the app proposed and chose by itself, and what a person or an
  AI entered, changed or confirmed, each with its reason. Lines added to the LSD input, Bredt's rule and longer reaches are named, in
  the doubts as well.
- A report shows the entries its conclusion was drawn from, and says so if they were changed later.

### Fixed

- The right structure could disappear without a word if a compound has several equal heteroatoms and an entry named one of them (a proton on
  this oxygen, a bond to that nitrogen), or if atoms were marked as equivalent. If you worked on such a case, please search again.
- A forbidden fragment with single bonds also removed structures with an aromatic ring, toluene for a saturated six-membered ring, and a
  required one was found in them.
- An AI got mass, infrared and UV spectra as if they were shifts in ppm, a mass cut to two digits. It now gets m/z with four digits, cm⁻¹
  and nm, and reads what you read beside a peak: the ion of the formula, or that C=O absorbs there. Pictures name these units too.
- A long message, for example about a project of an older version, lay on top of the AI bar and the name of the project. Messages now have a
  line of their own below, and in a narrow window the AI bar has one too.
- The slider for contours and height moves visibly with the arrow keys.
- Raw data that have to be turned round appeared mirrored: FIDs in JCAMP-DX files of Magritek Spinsolve and Oxford Instruments, and Bruker
  folders that TopSpin made from data of other consoles (`REVERSE`). The spectra looked plausible; if you worked with such a file,
  please open it again.
- FIDs of Oxford Instruments had an axis ten times too wide.
- A Bruker folder converted from Varian data was listed a second time, as an incomplete Varian measurement.
- After opening a project again, the task the app gives an AI no longer stands there as words of yours.
- After a refusal of the model the window says what that means and what you can do, not only the category.
- The limit in tokens and the number shown count the same.
- The diagnostic report could contain the name of a folder that could not be opened. Names, addresses and whatever looks like a key are now
  taken out wherever they stand.
- The list of components names the fonts and the code taken over from nmrglue, MS-Numpress and AILSA.
- Report, doubts and NMReDATA sometimes named the wrong proton of a CH2 for a COSY correlation.
- "All correlations count as couplings over two or three bonds" was said even if one was allowed to span four.
- SDF and NMReDATA no longer suggest cis or trans where nobody determined it.
- The sentences of a conclusion appear in the language of the report, in whichever language it was drawn.
- Using or holding back a correlation without a reason no longer deletes what was measured for it.
- A shift such as 1.085 is rounded the same way everywhere.
- Known compounds: trying again right after a failed download was sometimes refused as "already being fetched".
- The mouse wheel did nothing over a 1D spectrum, and moved a map instead of changing its contour level, when the text was larger or
  smaller than usual, and with finely stepped wheels.
- Help opens while a window is open, and what was entered there stays.
- The tour stays away once it was left, and the line at the top says what to do when only the result is left to look at.
- Agreeing to an AI counts only in the app and on the computer where you agreed. A project from somebody else brought its agreement along.
- A solvent, a folder name or an error text from a data file could reach an AI unchecked. Only known solvents are taken over from files
  now; anything else is shown to you and to nobody else.
- Claude Code no longer keeps a copy of the conversation and the pictures on your computer. Where you agree, the app now says what Claude
  Code adds by itself.
- An uncertain automatic phase is said, with a way to the phase tool and a button for "the phase is right". Where the spectrometer's
  software stored a phase, that one is used instead. An APT is no longer turned upside down by "Automatic".

## [0.1.0] - not yet released

The first preview. It is a prototype: please check its results, and expect errors.

Six reviewers, instances of Claude that built nothing of the app, held it against the [162 behaviours](features.json) it is meant to show. What
they confirmed stands first. Everything else is included as well, but fell short of its description somewhere; much of it works in the
ordinary case. The figures are in [docs/ACCEPTANCE.md](docs/ACCEPTANCE.md#9-list-of-features).

### Confirmed by a reviewer

- **Open data**: Bruker, raw data in one and two dimensions and processed 1D spectra; Varian/Agilent; nmrML; mass spectra (mzML); infrared
  (JCAMP-DX). The kind of experiment is recognised and can be corrected; several processed versions of a spectrum; files of Mnova and
  non-uniformly sampled data are recognised and explained. Molecular formulas from an exact mass.
- **Process and measure**: window functions, zero filling, transform, phase by hand, referencing; signals in 1D spectra, integrals;
  cross-peaks at known positions; several spectra in one picture, slices, the resolution really measured. The result agrees with the spectrum
  of the vendor. The original data are never changed.
- **Elucidate by hand**: the LSD input line by line, also written by yourself; Surge as second engine; the reach of a single correlation. An
  incomplete search stays marked as incomplete, outdated results are marked, and what LSD gets never says more than what was entered. LSD
  3.5.3 is by Jean-Marc Nuzillard.
- **Judge**: ranking by predicted 13C shifts, comparison side by side, what separates two structures and what many have in common, what would
  be left without an assumption, why a structure of your own is excluded, the searches one after another and the way back. A single
  candidate is not shown as proof.
- **Known compounds**: a separate search in a database of 1.1 million compounds, an optional download.
- **AI**: Claude Code with your own account; against stand-ins also the Claude API and services with the interface of OpenAI. Pausing,
  correcting a step, a lost network, going on after a crash. Keys are kept in the key store of the system.
- **Projects**: one file with everything in it, saved with every step, undo and redo, looking back step by step, older versions upgraded,
  damaged files put together again.
- A tour through the example, help, light and dark, small screens; the table of shifts as CSV; hostile files do no harm; spectra are drawn and
  moved fast enough.

### Included, not confirmed yet

- **Open data**: JCAMP-DX, processed 2D spectra of some sizes, JEOL, NMRPipe, NMReDATA, UV/Vis, ZIP archives, damaged and incomplete files.
- **Process and measure**: automatic phase and baseline, setting and moving signals by hand, multiplets, conclusions from DEPT, APT and edited
  HSQC, picking cross-peaks.
- **Elucidate by hand**: the list of atoms with open hydrogen counts and equivalent atoms, the balance against the formula, the table of
  correlations, correlations that fit several atoms, long-range couplings, fragments, the search that follows every change, its progress and its
  endings, help when nothing fits, the table of doubts, the question whether the first candidate stays first, the conclusion with what
  speaks against it, judging candidates.
- **AI**: the agreement before anything is sent, following what the AI does, questions, taking over, limits, refusals and a used-up quota,
  the second AI that tries to refute a conclusion, programs from outside (Model Context Protocol), the protection of what a person
  decided.
- **Results**: the report as PDF, text for journals, structures as SDF and SMILES, NMReDATA, pictures of spectra, a copy of the project to pass
  on, which leaves out AI transcripts and the names and paths in the files of the spectrometer.
- **Projects**: time and wording in the record, folders that are synchronised or shared, opening by double-click.
- **Everything around**: the packages themselves, updates, a first start within two seconds, that nothing leaves the computer unasked, operation by
  keyboard and with a screen reader, search for actions, German messages from the depth of the app, the diagnostic report, the list of
  components.

### Known gaps

<!-- known gaps: begin, from changes/known-gaps.json -->
- Only the constitution is proposed. Stereochemistry is not determined.
- What the app proposes for atoms and correlations is a start, not a result. Taken over without a look, it excluded the right
  structure in 7 of 15 test cases, and in 3 of 15 the right one was among the first 200. Go through every doubtful entry: one
  wrong correlation is enough. ([#44](https://github.com/steinbeck/ailsa-desk/issues/44))
- How often an AI finds the right structure of an unknown compound has not been measured yet.
- Of the AI services, only Claude Code and Ollama were tried for real, Ollama with a small task. The others were tested against
  a stand-in. ([#50](https://github.com/steinbeck/ailsa-desk/issues/50))
- Non-uniformly sampled 2D data are recognised, but not reconstructed.
  ([#42](https://github.com/steinbeck/ailsa-desk/issues/42))
- The app was tried on build machines, hardly on ordinary computers. ([#49](https://github.com/steinbeck/ailsa-desk/issues/49))
- The very first start after installing takes 2.5 to 4 seconds on a Mac, later ones about half a second.
- There is no version for Macs with an Intel processor or for Windows on ARM.
  ([#48](https://github.com/steinbeck/ailsa-desk/issues/48))
- The app is not signed by Apple or Microsoft, so both systems warn at the first start. On Windows with Smart App Control it
  cannot be opened. How to check the download and open it: <https://steinbeck.github.io/ailsa-desk/install/>
  ([#47](https://github.com/steinbeck/ailsa-desk/issues/47))
<!-- known gaps: end -->

Reported errors are [issues](https://github.com/steinbeck/ailsa-desk/issues); errors in reading files stand in
[file-formats.md](docs/file-formats.md#known-errors).

[Unreleased]: https://github.com/steinbeck/ailsa-desk/commits/main
[0.1.0]: https://github.com/steinbeck/ailsa-desk/releases
