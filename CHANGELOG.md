# Changelog

What changes for people who use the app. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), the version
numbers [Semantic Versioning](https://semver.org). Before 1.0 anything may still change; project files of older versions stay
readable.

## [Unreleased]

Made after the review described under 0.1.0, mostly because of it. No reviewer has looked at these changes yet.

### Added

- The search for actions finds what stood only on buttons before: calling signals solvent or impurity, proposing correlations, allowing
  four bonds, adding an atom, favouring or rejecting a candidate, taking back a single step.
- Correlations as a list beside the cross table: HSQC, HMBC and COSY with signal, atoms, state and origin, sorted by any column.
- A reason for using, holding back or rejecting a correlation. The measurement stays beside it; until now a reason took its place.
- COSY and HSQC correlations are chosen and switched like those of the HMBC, in the table, in the list and in the spectra.
- A chosen atom or correlation is marked in the 1H, 13C and DEPT spectra as well.
- Multiplets with up to nine equal neighbours, from `sept` over `oct` and `nonet` to `decet`. Where no pattern is certain the app writes
  `m` with the reason and the distance of the lines.
- Several spectra in one picture are named after their sample when they show the same experiment.
- Each step in the record opens: its settings, what is new, changed or gone, and for an AI the exchange with the app word by word. What an
  AI only looked at, and changes that were refused, stand as quiet lines between the steps.
- The window follows an AI into the part of the spectrum it looks at, and a frame shows that part.
- The model is named in the bar as long as a run is on show; its instructions can be read in the app, with their version, which is
  also in the record.
- Spectra can be enlarged with the keyboard: `Z`, and with Shift back out. `B` chooses a region with the arrow keys, for every tool.
- A second AI can be asked to refute the conclusion, beside the conclusion and under *Doubts*, with a model of your choice. Its
  objections stand beside the conclusion and in the report.
- Wherever a conclusion stands, in the window, under *Doubts* and in the report, it says whether a second AI has checked it. A refuted one is
  struck out and headed as refuted.
- What you agreed to send to an AI can be taken back where you agreed.
- The AI bar shows how much of your subscription is used, as Claude Code reports it.
- The limit of an AI run can be changed while it works, and raised to go on when it is reached.
- Sulfoxides, sulfones, nitro groups, N-oxides and phosphates: the number of bonds of S, N and P can be entered for an atom, or left
  open so that the search tries each.
- Salts: write the charge behind the formula of the ion (C5H14NO+) and say which atom carries it.
- The form of an atom has the number of equivalent atoms, and shows why its hydrogens and its hybridisation were proposed.
- A line can be given to a second atom without taking it from the first.
- Below the list of atoms you read whether the hybridisations agree with the double bond equivalents of the formula.

- A project opened from an NMReDATA record shows the structure of the record, whether the entries allow it, and its place among the candidates.
  The report shows it as well until you draw a conclusion.
- MestReC files (`.mrc`) are recognised, and the app says how to get the data out of them.

### Changed

- *Nitro group*, *Sulfoxide* and *Sulfone* are in the list of building blocks.
- A search with very many solutions ends soon after its time limit, and at once when you stop it.
- Double bonds of sulfones, sulfoxides and phosphates, which no formula counts, are named apart from the double bond equivalents.
- *Why nothing fits* also looks at the atoms: if two hydrogen counts or hybridisations were mixed up, it names the pair, and says so if the
  time was not enough to try them all.
- If a search cannot begin, the reason stands there in a sentence, for example which correlation needs a proton on an atom that has none.
- What is sent to an AI service and what is not stand side by side before you agree, on a small screen as well.
- A used-up quota is told with the day it is renewed, not only the time.
- When an AI wants to change what you decided, the question names the signal, what it is and what it would be, and why.
- An AI service whose price is not known is no longer called free, and a run there stops after a million tokens unless you say
  otherwise.
- A help article about working with an AI: what it gets, what it does not, and what an agreement covers.

### Fixed

- An AI could use a pair of atoms you had set aside after all, by changing another correlation, and double an atom you had described. It
  asks now, and the question names the correlation you decided about; before, it could name another one between the same atoms.
- A nitro group or an N-oxide typed as a fragment with charges, `C[N+](=O)[O-]`, excluded the very compounds that have it. Charges beside
  each other are read as a double bond now, any other charge is refused.
- If nothing can fit, *What remains* and *Doubts* give the same reason. Without LSD the app no longer advises to raise a limit.
- Two tautomers can share an InChIKey. A conclusion, a judgement or an export of the second one was then about the first. Each is now
  told apart by its SMILES as well.
- A running search shows how long it has been going, its limit of time and how many solutions it has found. The list of searches says
  how each of them ended, not only "at least", and an incomplete search no longer claims that there is more.
- A Bruker spectrum whose saved parameters (`procs`) are missing got its axis from the settings of the editor, which often belong to another
  spectrum: the shifts could be off by 100 ppm. The axis now follows from the measurement, and the spectrum carries a warning.
- An NMReDATA record that uses one name for several signals was written back with the protons of both at each atom.
- The list of candidates shows the number it is ordered by. In the report, the statements about the mean deviation and the strongest rival
  lead to all measured and predicted shifts, no longer to the input of the engine only, and long lists of evidence can be opened.
- The exclamation mark behind the partners of a methyl group is explained in sight. "Solutions" are called what they are: assignments of
  the signals before the check. An unreadable InChI is explained in German as well.
- After a crash the offer to go on where the work stopped was sometimes missing. The work was safe, but nothing led to it.
- After a quick restart of the app, programs from outside sometimes took it for not running until it was started again.
- 2D spectra whose size is no power of two stayed empty: all that Mnova writes from JEOL data, many NMRPipe files and strips from
  TopSpin. Spectra of any size are drawn now, also on computers whose graphics card is missing or refuses.
- A click with the tool Peaks in a spectrum shown as a whole landed in the noise beside the line. It now looks as far as you can aim, and
  sets no signal where nothing stands out from the noise. A double-click goes one zoom step back in every tool.
- The CH of an isobutyl group was called a septet; it is a nonet. A stretch whose limits cut a multiplet got a wrong name without a word.
- A multiplet drawn over an integral counted its protons twice.
- Integrals on the foot of the solvent or on a sloping baseline were several times too large. A straight line is taken off now and
  shown, and the number is marked as less certain. New limits change the number of protons with the area.
- Nitrogen was taken with three bonds and sulfur with two without a word, so a nitro compound or a sulfone was missing among the
  structures. If the formula allows another number and nobody has said anything, the app now asks, and says so beside the result.
- Renaming an atom turned its proposed hydrogens and hybridisation into decisions of yours.
- Proposing atoms again moved a charge you had entered.
- Doubts, conclusion and report are about the structure concluded on, not always about the first candidate. A shift that is not that of its
  signal, carbons without a shift, and correlations allowed to span four bonds are named.
- Choosing "2–3 bonds" for a correlation no longer takes it out of the searches with long-range couplings without a word.
- "What if?" marks the numbers of earlier entries until the new ones are counted. What was tried on the way is counted as it happened.
- The shift of an atom can be removed. Judgements on candidates stand in the report on the screen as well.
- Strong cross-peaks in the HMBC at a place where no carbon is known are named under *Doubts*, with the carbon shift they point to. Before,
  they were passed over, and a carbon taken for an impurity was missed.
- An AI got mass, infrared and UV spectra as if they were shifts in ppm, a mass cut to two digits. It now gets m/z with four digits, cm⁻¹
  and nm, and reads what you read beside a peak: the ion of the formula, or that C=O absorbs there. Pictures name these units too.
- A long message, for example about a project of an older version, lay on top of the AI bar and the name of the project. Messages now have a
  line of their own below, and in a narrow window the AI bar has one too.
- The slider for contours and height moves visibly with the arrow keys.
- An AI got mass, infrared and UV spectra as if they were shifts in ppm, a mass cut to two digits. It now gets m/z with four digits, cm⁻¹
  and nm, and reads what you read beside a peak: the ion of the formula, or that C=O absorbs there. Pictures name these units too.
- Raw data that have to be turned round appeared mirrored: FIDs in JCAMP-DX files of Magritek Spinsolve and Oxford Instruments, and Bruker
  folders that TopSpin made from data of other consoles (`REVERSE`). The spectra looked plausible; if you worked with such a file,
  please open it again.
- FIDs of Oxford Instruments had an axis ten times too wide.
- **NMReDATA records without a conclusion held the first candidate with an assignment that belongs to another structure.** Now the record holds
  the structure you concluded, or the one the opened record came with; otherwise nothing is written. If you saved such a record, please
  save it again.
- Saving an NMReDATA record lost all lists and correlations if no spectra were in the project. What a file cannot hold is now said.
- The number of correlations named when a record is opened was too high, and what was left out was not mentioned.
- Files that are cut short looked complete: the warning stood only under *About*. It now stands at the spectrum and at its name. Empty files
  were not mentioned at all.
- One unreadable file among several kept the others from opening.
- Reasons and remarks about files were in English in the German window.
- Archives inside archives, links and damaged archives are explained in plain words. A small archive that unpacks to hundreds of megabytes is
  no longer opened.
- T1 and diffusion series were shown with an axis in ppm across the series, and one from a Nanalysis spectrometer was transformed across it.
  An nmrML file without a spectral width got an axis that was made up.
- Raman spectra were called infrared, and their bands were interpreted as such.
- A Bruker folder converted from Varian data was listed a second time, as an incomplete Varian measurement.
- After opening a project again, the task the app gives an AI no longer stands there as words of yours.
- After a refusal of the model the window says what that means and what you can do, not only the category.
- The limit in tokens and the number shown count the same.
- The diagnostic report could contain the name of a folder that could not be opened. Names, addresses and whatever looks like a key are now
  taken out wherever they stand.
- The list of components names the fonts and the code taken over from nmrglue, MS-Numpress and AILSA.
- The report says what went into the search and who decided it: what the app proposed and chose by itself, and what a person or an
  AI entered, changed or confirmed, each with its reason. Lines added to the LSD input, Bredt's rule and longer reaches are named, in
  the doubts as well.
- A report shows the entries its conclusion was drawn from, and says so if they were changed later.
- Spectra can be saved as pictures (SVG, PNG) as they stand on the stage: from the head of each spectrum, the search for actions and
  *Save…* in the report.
- Each step in the record opens: its settings, what is new, changed or gone, and for an AI the exchange with the app word by word. What an
  AI only looked at, and changes that were refused, stand as quiet lines between the steps.
- The window follows an AI into the part of the spectrum it looks at, and a frame shows that part.
- The model is named in the bar as long as a run is on show; its instructions can be read in the app, with their version, which is
  also in the record.
- Spectra can be enlarged with the keyboard: `Z`, and with Shift back out.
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
- Report, doubts and NMReDATA sometimes named the wrong proton of a CH2 for a COSY correlation.
- "All correlations count as couplings over two or three bonds" was said even if one was allowed to span four.
- SDF and NMReDATA no longer suggest cis or trans where nobody determined it.
- The sentences of a conclusion appear in the language of the report, in whichever language it was drawn.
- Using or holding back a correlation without a reason no longer deletes what was measured for it.
- The text for journals gave different shifts for the same proton in its list and its table, took the middle of an integral for a shift, and
  could hide a methyl singlet in it. Signals that share an integral are now written with its limits and named.
- A shift such as 1.085 is rounded the same way everywhere.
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
- The solvent you enter now counts, even if the file of a spectrum names another one. If nobody enters it, the lines of the 13C spectrum
  decide before the file. Lines of the solvent no longer become carbons in such cases.
- The basis of a proposed atom names the direction a line of a DEPT or APT has in the picture ("points up in APT, like CH and CH3").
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
- **Record**: every step with its reason, undo and redo without limit, the searches with what changed between them and the way back to an
  earlier one, one project file with everything in it, recovery after a crash and of damaged files.
- **Your file stays yours**: a version that somebody else saves at the same moment is kept, a write-protected file is only replaced if you
  say so, and rights, labels and links stay.
- **Files from strangers** are safe to open: text stays text in the window and in everything the app writes, archives cannot swell or
  reach outside their folder, and nothing connects to the network without being asked.
- **Files from strangers** are safe to open: text stays text in the window and in everything the app writes, archives cannot reach outside
  their folder, what they unpack to is limited, and nothing connects to the network without being asked.
- **Look back**: the project as it was after each step, one by one or played, with what the AI said; the record can be searched by words,
  by person, AI or app, and by atom or signal.
- **Projects that last**: files of older versions are upgraded, with a copy of the old one; from a damaged file everything readable is
  put together again.
- **Updates**: the app asks once whether it may look for new versions; what it loads is checked against a signature of our own.
- A tour through the example, help, English and German, light and dark, operation by keyboard.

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

Reported errors are [issues](https://github.com/steinbeck/ailsa-desk/issues); what is not read stands in
[file-formats.md](docs/file-formats.md).

[Unreleased]: https://github.com/steinbeck/ailsa-desk/commits/main
[0.1.0]: https://github.com/steinbeck/ailsa-desk/releases
