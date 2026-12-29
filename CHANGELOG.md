# Changelog

What changes for people who use the app. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), the version
numbers [Semantic Versioning](https://semver.org). Before 1.0 anything may still change; project files of older versions stay
readable.

## [Unreleased]

### Added

- A page that leads from the download to the report in ten minutes, in English and German.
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

- Bruker spectra and FIDs whose saved parameters (`procs`, `acqus`) are missing could appear as pure noise or as an empty map, because the byte
  order was taken from the settings of the editor. It is now found from the values themselves, and the spectrum says so; if they do not
  tell, it is not read.
- A processed 2D spectrum of Bruker whose saved parameters of the indirect dimension (`proc2s`) are missing counted rows and was called not
  transformed. Its axis now follows from the measurement, with a warning at the spectrum. If the matrix is stored in tiles whose size nobody
  knows then, it is not read; before, its values could stand in the wrong places without a word.
- A signal, an atom or a correlation you removed came back when an AI searched or proposed again. It is left out now, and the AI is told; to
  bring it back it has to ask.
- After you had referenced a spectrum anew, an AI could no longer search it for signals.
- The head of an HSQC says which lines are CH and CH₃ and which CH₂, drawn as in the map, and says so if it is not edited or the file does
  not tell. Negative side lobes of a plain HSQC could be taken for CH₂.
- An automatic phase more than 5 degrees away from that of the vendor's spectrum at one of the strongest signals carries a notice that names
  the signal. A COSY whose lines have no common phase takes the vendor's.
- Several spectra with long names in one picture no longer push the buttons over the column beside them.
- An AI could use a pair of atoms you had set aside after all, by changing another correlation, and double an atom you had described. It
  asks now, and the question names the correlation you decided about; before, it could name another one between the same atoms.
- A nitro group or an N-oxide typed as a fragment with charges, `C[N+](=O)[O-]`, excluded the very compounds that have it. Charges beside
  each other are read as a double bond now, any other charge is refused.
- If nothing can fit, *What remains* and *Doubts* give the same reason. Without LSD the app no longer advises to raise a limit.
- As long as an atom is missing, "Your idea" and "What if?" say so instead of judging by the atoms that are left. Correlations of equivalent
  atoms no longer count as open questions. Strong correlations that were rejected are named under *Doubts*.
- Partners of an atom are counted apart from doubtful ones: "5+2" instead of "7". Statements of the report about bonds and couplings lead to
  the atoms again, and "solutions" are called assignments in the record as well.
- "Several structures fit", "No structure fits" and "The data are not sufficient" name their search as a proposal does. Without one the
  report showed the first structure of whichever search was made last, even one with other entries. Now it says that there is none.
- A conclusion rests on the search of the present entries. After searches with long-range couplings the report named one of those: too many
  structures, and entries that had supposedly been changed.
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

### Fixed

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
- A shift such as 1.085 is rounded the same way everywhere.
- Known compounds: trying again right after a failed download was sometimes refused as "already being fetched".
- The solvent you enter now counts, even if the file of a spectrum names another one. If nobody enters it, the lines of the 13C spectrum
  decide before the file. Lines of the solvent no longer become carbons in such cases.
- The basis of a proposed atom names the direction a line of a DEPT or APT has in the picture ("points up in APT, like CH and CH3").
- The mouse wheel did nothing over a 1D spectrum, and moved a map instead of changing its contour level, when the text was larger or
  smaller than usual, and with finely stepped wheels.
- Help opens while a window is open, and what was entered there stays.
- The tour stays away once it was left, and the line at the top says what to do when only the result is left to look at.
- The report about problems no longer repeats names of folders that could not be opened, or keys.
- The list of licences names the fonts and the ported code.
- Agreeing to an AI counts only in the app and on the computer where you agreed. A project from somebody else brought its agreement along.
- A solvent, a folder name or an error text from a data file could reach an AI unchecked. Only known solvents are taken over from files
  now; anything else is shown to you and to nobody else.
- Claude Code no longer keeps a copy of the conversation and the pictures on your computer. Where you agree, the app now says what Claude
  Code adds by itself.
- An uncertain automatic phase is said, with a way to the phase tool and a button for "the phase is right". Where the spectrometer's
  software stored a phase, that one is used instead. An APT is no longer turned upside down by "Automatic".

## [0.1.0] - not yet released

The first preview. It is a prototype: check its results, and expect errors.

- It proposes a **constitution**. Stereochemistry is not determined.
- The packages are **not signed**. macOS and Windows warn; [install.md](docs/install.md) says what to do.
- **Blind test:** an AI solved 10 of 10 cases with the app. The same model solved 8 of them from the formula and the shifts alone, so the test
  does not show how well it does with unknown compounds ([results](docs/BLIND-TEST-RESULTS.md)).
- **Review:** six reviewers, instances of Claude that built nothing of the app, went through the [162 behaviours](features.json) it is meant to
  show. They confirmed 72 in the first round, 121 after the second and 133 after the third. What was corrected later has not been looked at again. The
  figures for each area are in [docs/ACCEPTANCE.md](docs/ACCEPTANCE.md#9-list-of-features).

### Added

**Opening data**

- Bruker, JCAMP-DX, Varian/Agilent, JEOL, NMRPipe and nmrML, in one and two dimensions, from folders, ZIP archives or single files. The
  kind of experiment is recognised and can be corrected.
- NMReDATA records with structure, shifts and correlations. The app says whether your entries allow the structure of the record, and where it
  stands among the candidates.
- Mass (mzML), infrared and UV/Vis spectra (JCAMP-DX) beside the NMR spectra; molecular formulas from an exact mass.
- Files of other programs, such as Mnova and MestReC, are named, with the way to export the data.
- Files from strangers: text stays text in the window and in everything the app writes, archives cannot reach outside their folder, and what
  they unpack to is limited.

**Working with spectra**

- Window, zero filling, transform, phase, baseline, referencing. The original data are never changed. An automatic
  phase that is uncertain, or more than 5 degrees away from that of the vendor's spectrum, is said.
- Signals, integrals, cross-peaks, and multiplets with up to nine equal neighbours. Where no pattern is certain the app writes `m` with the
  reason.
- The head of an HSQC says which lines are CH and CH₃ and which CH₂, or that it is not edited.
- Several spectra in one picture, slices, one selection in all spectra. Everything works with the keyboard as well: `Z` enlarges, `B` chooses a
  region.

**Elucidation**

- Atoms and correlations proposed from the spectra, with the reason and the alternatives for each. Correlations as a cross table and as a
  list, used, held back or rejected with a reason of yours.
- Equivalent atoms, open numbers of hydrogens, the number of bonds of S, N and P (sulfoxides, sulfones, nitro groups, phosphates), charges and
  salts.
- Rules, known bonds, fragments that are required or forbidden (drawn, typed or from a list with 481 terpene skeletons), the LSD input line by
  line, Surge as second engine.
- The search runs again after every change and lists all structures that agree, with LSD 3.5.3 by Jean-Marc Nuzillard. The list of searches
  says how each ended. An incomplete one is always marked as incomplete.
- Couplings over four bonds are tried one correlation at a time and side by side.
- *Why nothing fits*: entries that exclude each other, and hydrogen counts that may have been mixed up.

**Judging**

- Ranking by predicted 13C shifts with the deviation of each atom; two candidates side by side, with what speaks for one and against the
  other; what many have in common, and which measurement would divide them.
- *Doubts*: what follows if a correlation is read differently, what would be left without an assumption, whether the first candidate stays first
  if couplings reach further, and strong cross-peaks nobody has explained.
- Why a structure of your own, typed or drawn, is excluded.
- A conclusion with everything it rests on. A second AI can be asked to refute it; wherever the conclusion stands, it says whether that was
  done.
- A separate search in a database of 1.1 million known compounds, an optional download.

**Working with an AI, if you want**

- Claude Code with your own account, the Claude API, local models or other services, with the same commands as you. You see each step and what
  was asked and answered behind it, the part of the spectrum the AI looks at, the model, its instructions and what it uses.
- You can pause it, ask it, correct it, take over, and change its limit while it works. It asks before it changes what you decided.
- Nothing is sent before you agree in the project, and you can take that back. What is sent and what is not stand side by side; titles and
  file names never are.
- Programs from outside can use the same tools (Model Context Protocol), asked about in each project.

**Results and projects**

- A report as PDF in which every statement leads to its evidence and says who decided what; text for the supporting information in the style
  of ACS, RSC, Wiley or J. Nat. Prod.; shifts as CSV, structures as SDF and SMILES, NMReDATA, spectra as SVG and PNG.
- A copy of the project to pass on, without the transcripts of the AI and the names and paths in the files of the spectrometer.
- One file with everything in it: each step with its settings and its reason, undo and redo without limit, the project as it was after each
  step, and the searches with the way back to an earlier one. The record can be searched.
- Recovery after a crash. Files of older versions are upgraded, with a copy of the old one; from a damaged file everything readable is put
  together again.

**Everything around**

- A tour through the example, help, a search for actions, English and German, light and dark.
- Updates: the app asks once whether it may look for new versions. What it loads is checked against a signature of our own.

### Corrected before the release

For everybody who built the app from source before. **These concern work you may have done already:**

- The right structure could disappear without a word if a compound has several equal heteroatoms and an entry named one of them, if atoms were
  marked as equivalent, or if nitrogen or sulfur has more bonds than usual. The same happened with a nitro group typed as
  `C[N+](=O)[O-]` and, for fragments that are forbidden, with aromatic rings. Please search again.
- FIDs in JCAMP-DX files of Magritek Spinsolve and Oxford Instruments, and Bruker folders made from data of other consoles, appeared mirrored;
  those of Oxford Instruments had an axis ten times too wide. A processed Bruker spectrum without `procs` could be off by 100 ppm; without
  `proc2s` a 2D spectrum counted rows, and its values could stand in the wrong places. Please open such files again.
- NMReDATA records written without a conclusion held the first candidate with the assignment of another structure, and without spectra in the
  project all lists were lost. Please save such records again.
- A project from somebody else brought its agreement to an AI along. It counts only in the app and on the computer where it was given.

**Opening data**

- 2D spectra whose size is no power of two stayed empty, among them all that Mnova writes from JEOL data.
- Files that are cut short looked complete, empty ones were not mentioned, and one unreadable file kept the others from opening.
- T1 and diffusion series had an axis in ppm across the series. Raman spectra were called infrared.
- The solvent in a file overrode the one you entered.

**Working with spectra**

- A click with the tool *Peaks* in a whole spectrum landed in the noise beside the line.
- Integrals on the foot of the solvent or on a sloping baseline were several times too large; a multiplet over an integral counted its protons
  twice.
- The mouse wheel did nothing over a 1D spectrum, or moved a map, with some text sizes and mice.
- *Automatic* turned an APT upside down, and passed over the phase stored by the spectrometer.

**Elucidation and judging**

- Doubts, conclusion and report were always about the first candidate, not about the structure concluded on. Two tautomers with the same
  InChIKey were confused.
- Renaming an atom turned what the app had proposed into decisions of yours. A reason took the place of the measurement.
- Strong HMBC peaks at a place where no carbon is known were passed over.
- A conclusion could rest on the wrong search: on one with long-range couplings made in between, or, if it said that several structures fit or
  none, on whichever was made last. Please look at such reports again.
- *Your idea* and *What if?* judged by the atoms that were left when one was missing.
- *What if?* showed old numbers as new ones while it was counting.
- A search with very many solutions went on long after its limit or after *Stop*.

**AI**

- The AI could use a pair of atoms you had set aside by changing another correlation, and bring back signals, atoms and correlations you had
  removed.
- It could not search a spectrum any more after you had referenced it anew.
- Mass, infrared and UV spectra reached it as if they were shifts in ppm.
- A solvent, a folder name or an error text from a file could reach it unchecked. Only known solvents are taken over now.
- Claude Code no longer keeps a copy of the conversation and the pictures on your computer.
- A refusal, a used-up quota and an unknown price were not explained.

**Report and export**

- The text for journals gave different shifts for the same proton in list and table, and could hide a methyl singlet.
- SDF and NMReDATA suggested cis or trans where nobody had determined it. The wrong proton of a CH2 was named for some COSY correlations.
- The report did not name lines added to the LSD input, longer reaches and later changes.

**Everything around**

- The diagnostic report could contain the name of a folder, or a key.
- After a crash the offer to go on was sometimes missing. The work was safe.
- Long names of spectra pushed the buttons aside. Messages covered the name of the project; *Help* closed open windows; the tour came back after it had been left.
- Another try right after a failed download of the known compounds was refused.
- The list of components lacked the fonts and the code taken over from nmrglue, MS-Numpress and AILSA.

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
- An AI asks before it brings back what you removed, but the app does not recognise removed integrals and removed atoms without
  a shift. Look at them after a run.
- Notes in a project from somebody else reach the AI as if you had written them. Read them before you start a run.

**Installing and starting**

- The packages are not signed by Apple or Microsoft, so both systems warn. Windows with Smart App Control does not open the app
  at all. ([#47](https://github.com/steinbeck/ailsa-desk/issues/47))
- The app was tried on build machines, hardly on ordinary computers. ([#49](https://github.com/steinbeck/ailsa-desk/issues/49))
- There is no version for Macs with an Intel processor or for Windows on ARM.
  ([#48](https://github.com/steinbeck/ailsa-desk/issues/48))
- The very first start after installing takes 2.5 to 4.5 seconds on a Mac, on one build machine it took 12. Later ones take
  about a second or less.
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

Reported errors are [issues](https://github.com/steinbeck/ailsa-desk/issues); what is not read stands in
[file-formats.md](docs/file-formats.md).

[Unreleased]: https://github.com/steinbeck/ailsa-desk/commits/main
[0.1.0]: https://github.com/steinbeck/ailsa-desk/releases
