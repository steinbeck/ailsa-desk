# Changelog

What changes for people who use the app. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), the version
numbers [Semantic Versioning](https://semver.org). Before 1.0 anything may still change; project files of older versions stay
readable.

## [Unreleased]

## [0.1.4] - 2027-01-02

### Changed

- A molecular formula in a file beside the spectra counts without a question. If exactly one is stated there, it is in the field at once, with
  the name of the file below it; write another one over it, remove it or undo the step whenever you like. A formula you entered is never
  replaced. If files disagree with each other or with your entry, the app asks once and shows every possibility. It still asks if only a
  structure lies there, and if the file may belong to another sample that lies there as well.
- Never are two questions open at once, and each stands in one place, the line at the top. An AI starts only after the app has its answer about
  the formula, and what the app is asking, an AI does not ask as well.
- An AI cannot change a molecular formula that is entered, not even with your agreement. If the spectra do not fit it, it says which signals
  speak against it, and you decide.

- The AI works by the strategy of the AILSA skill (version 0.3.6). What became of each of its rules, and how the new instructions did beside the old
  ones, is in [docs/dev/skill-comparison.md](docs/dev/skill-comparison.md) and
  [docs/dev/strategy-comparison.md](docs/dev/strategy-comparison.md): five of five cases right with both, fewer fixed conditions, more
  candidates left, longer runs.

### Added

- If no molecular formula is known, the window that starts an AI has a field for it.
- The doubts name three things more: carbons without hydrogen that no used correlation reaches, with what is held back there; no aromatic ring in
  any candidate although the shifts call for one and even the first candidate fits badly; O–O bonds and rings of three or four atoms in the
  first candidate.
- An AI hears once when four fifths of the limit of its run are used, so that it says what it knows before the run ends.

### Fixed

- A structure file whose first line is empty, as most programs write it, was taken for unreadable, and so its formula was not offered.

## [0.1.3] - 2027-01-01

### Fixed

- A question of the AI is answered by doing the thing in the app. It asks for the molecular formula, you enter it or take the one a file
  offers, and the run goes on with it; before, the question stayed open and nothing moved. An agreement to a command still needs a clear
  yes or no.
- The hint beside an empty atom list names only what is missing. With the formula entered it asks for the ¹³C peaks alone, and with both
  there it says the list can be proposed.

### Added

- The window that starts an AI shows a molecular formula that a file beside the measured data offers, with the buttons to take it or turn
  it down, so it is settled before the AI asks for it.

### Security

- zbus 5.19.3. On Linux the key store of the system is reached through keyring and secret-service, which rest on zbus. Three advisories
  were published against 5.19.1: RUSTSEC-2026-0740, -0741 and -0752.

## [0.1.2] - 2026-12-29

### Added

- If a file with the molecular formula lies beside the spectra, the app offers the formula. It looks for a small text file that holds nothing
  else, in the opened folder or archive or in the folder above, and for a structure (`.mol`, `.sdf`), from which it works out the formula
  and nothing more. You decide: nothing is taken without a click, a formula you entered is never overwritten, and if files disagree the app
  asks. An AI hears the formula only after you accepted it, and never the name of the file.

## [0.1.1] - 2026-12-29

Corrections of what the final review of 0.1.0 found, most of it small. **The first five concern work you may have done already.**

### Fixed

- The text for journals, the table of shifts, SDF, SMILES, NMReDATA and the drawing hold the entries your conclusion was drawn from, as
  the report does. Before, they mixed the conclusion with entries changed later. If there are later ones, the app says so. If you changed
  anything after a conclusion, please export these files again. Integrals, multiplets and names of atoms you add after the conclusion
  appear in all of them and are no such change.
- A conclusion drawn before entries were changed says so where it stands, and no longer "This structure fits best". That its structure is
  no longer among the candidates is said beside it and under *Doubts*, also where nothing fits at all.
- A new reference for the 1H spectrum moves the shifts of analysed multiplets too. They had stayed behind in the text for journals.
- An atom called `C-3a` is position 3a in tables and lists, no longer "-3a".
- An AI could bring back an integral you had removed, or an atom without a shift such as an oxygen. It has to ask now. Integrals are
  recognised by their stretch, atoms without a shift by their number.
- In UV/Vis and IR curves whose values lie mostly near the top, or mostly near the bottom, valleys were taken for bands: by the search, by a
  click and in the drawing. What the file says about its vertical axis decides now: bands point down in transmittance and reflectance, up in
  absorbance and epsilon. Where the file says nothing, the app says what it assumed. In UV/Vis it also missed broad and lower bands. **Peaks
  you marked in such a curve before stay where they are: please check them.**
- The height above which peaks are looked for was carried over into the next project you opened in the same session.
- The variance ChemStation writes beside a UV/Vis spectrum is no longer offered as a second version of it.
- Points of digitised IR and UV/Vis curves with uneven distances were moved by up to half a point. Peaks you marked in such a curve before
  keep their old place.
- UV/Vis spectra exported by Agilent ChemStation as JCAMP-DX, for example with the ending `.txt`, were not recognised.
- A spectrum whose files were lost with a damaged project says so, and that opening the original again brings it back. It said that a change
  had not been saved. The other spectra of the same import can be seen again; before, one lost file took all of them away.
- The message about a damaged project no longer covers the buttons at the lower edge. It stands below the bar at the top and can be closed; the
  warning sign beside *Save as…* brings it back, and the record keeps it.
- "Why nothing fits" names a change of one atom once and as what it is. It had listed the same change several times and called it a pair.
  Each atom is tried by itself before pairs are, and if the time was not enough for all, that is said also where something was found.
- Where no structure fits, the line at the top leads to the reason instead of staying empty.
- Messages about files that cannot be written or read, about the reference database, archives, pictures and the AI ended in English words of
  the system when the app was set to German, such as "No such file or directory (os error 2)". The reason is now said in both languages; a
  rare one keeps its number.
- The same for a PDF of the report that cannot be saved, for example because the old one is open in another program, and for a search for new
  versions that fails.
- Opening a folder as a project, or saving over a folder, says that it is a folder.
- Linux: project files have the icon of the app in the file manager when it was installed from the deb or rpm. An AppImage installs nothing, so
  there they keep the icon of a document.
- Windows: the Explorer names the type of a project "Ailsa-Desk project" instead of "AILSADESK File".
- Mac: LSD and Surge in the package are the files that `engines/SOURCES.json` names. In 0.1.0 packing had signed them again, which changed
  their checksums, not what they do.
- `SHA256SUMS` has a proof of its origin, like all other files of a release.

### Added

- The title bar names the open project and shows whether something is unsaved, in the way of each system: on the Mac with the icon of the
  file and a dot in the red button, on Windows and Linux with an asterisk before the name.

### Changed

- After a failed search for a new version the app tries again after an hour instead of the next day. Whoever has just agreed to the
  search is told that it failed. The reason stands in `desktop.log`.

### Known gaps

No longer among them: removed integrals and atoms without a shift, the name of the project in the title bar, English words in German messages, and
UV/Vis spectra and processed 2D data of JEOL, for which real files have been found and compared. The present list is in the [README](README.md#known-gaps).

## [0.1.0] - 2026-12-29

The first preview. It is a prototype: check its results, and expect errors.

- It proposes a **constitution**. Stereochemistry is not determined.
- The packages are **not signed**. macOS and Windows warn; [install.md](docs/install.md) says what to do.
- **Blind test:** an AI solved 10 of 10 cases with the app. The same model solved 8 of them from the formula and the shifts alone, so the test
  does not show how well it does with unknown compounds ([results](docs/BLIND-TEST-RESULTS.md)).
- **Review:** six reviewers, instances of Claude that built nothing of the app, went through the [162 behaviours](features.json) it is meant to
  show. They confirmed 72 in the first round and 142 of the 162 in the end. What is missing stands under
  [known gaps](#known-gaps), the figures for each area in [docs/ACCEPTANCE.md](docs/ACCEPTANCE.md#9-list-of-features).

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

- A tour through the example, a page that leads from the download to the report in ten minutes, help, a search for actions, English and German, light
  and dark.
- Updates: the app asks once whether it may look for new versions. What it loads is checked against a signature of our own.

### Corrected before the release

For everybody who built the app from source before. **These concern work you may have done already:**

- The right structure could disappear without a word if a compound has several equal heteroatoms and an entry named one of them, if atoms were
  marked as equivalent, or if nitrogen or sulfur has more bonds than usual. The same happened with a nitro group typed as
  `C[N+](=O)[O-]` and, for fragments that are forbidden, with aromatic rings. Please search again.
- FIDs in JCAMP-DX files of Magritek Spinsolve and Oxford Instruments, and Bruker folders made from data of other consoles, appeared mirrored;
  those of Oxford Instruments had an axis ten times too wide. A processed Bruker spectrum without `procs` could be off by 100 ppm; without
  `proc2s` a 2D spectrum counted rows, and its values could stand in the wrong places; without `acqus` or `procs`
  data could look like noise, because the order of the bytes was wrong. Please open such files again.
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
- The number of partners of an atom included doubtful ones; they are counted apart now, as in "5+2". Assignments of the signals were called
  solutions, as if they were structures.
- *Your idea* and *What if?* judged by the atoms that were left when one was missing.
- *What if?* showed old numbers as new ones while it was counting.
- A search with very many solutions went on long after its limit or after *Stop*.

**AI**

- The AI could use a pair of atoms you had set aside by changing another correlation, and bring back signals, atoms and correlations you had
  removed.
- It could not search a spectrum any more after you had referenced it anew.
- While a run was paused, the record already told of looks at spectra that had not happened yet.
- Mass, infrared and UV spectra reached it as if they were shifts in ppm.
- A solvent, a folder name or an error text from a file could reach it unchecked. Only known solvents are taken over now.
- Claude Code no longer keeps a copy of the conversation and the pictures on your computer.
- A refusal, a used-up quota and an unknown price were not explained.
- On Windows each connection to a model on your own computer (Ollama, LM Studio, vLLM) waited 0.3 s for an address nobody listens on.

**Report and export**

- The text for journals gave different shifts for the same proton in list and table, and could hide a methyl singlet.
- SDF and NMReDATA suggested cis or trans where nobody had determined it. The wrong proton of a CH2 was named for some COSY correlations.
- The report did not name lines added to the LSD input, longer reaches and later changes.

**Everything around**

- The diagnostic report could contain the name of a folder, or a key.
- In the search for actions, *Enter* could take back a step nobody had asked to take back.
- After a crash the offer to go on was sometimes missing. The work was safe.
- Long names of spectra pushed the buttons aside. Messages covered the name of the project; *Help* closed open windows; the tour came back after it had been left.
- Another try right after a failed download of the known compounds was refused.
- The list of components lacked the fonts and the code taken over from nmrglue, MS-Numpress and AILSA.
- If the app was ended by force at the moment of saving, a file "Name (version 1)" with nothing of its own could stay beside the project: on
  Windows a copy that was only half written, on all systems the version from before the saving. Both are cleared away now
  ([#151](https://github.com/steinbeck/ailsa-desk/issues/151)).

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
- An AI asks before it brings back what you removed, but the app does not recognise removed integrals and removed atoms without
  a shift. Look at them after a run.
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

Reported errors are [issues](https://github.com/steinbeck/ailsa-desk/issues); what is not read stands in
[file-formats.md](docs/file-formats.md).

[Unreleased]: https://github.com/steinbeck/ailsa-desk/compare/v0.1.4...main
[0.1.4]: https://github.com/steinbeck/ailsa-desk/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/steinbeck/ailsa-desk/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/steinbeck/ailsa-desk/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/steinbeck/ailsa-desk/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/steinbeck/ailsa-desk/releases/tag/v0.1.0
