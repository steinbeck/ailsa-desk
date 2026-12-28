# Changelog

What changes for people who use the app. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), the version
numbers [Semantic Versioning](https://semver.org). Before 1.0 anything may still change; project files of older versions stay
readable.

## [Unreleased]

### Added

- The report says what went into the search and who decided it: what the app proposed and chose by itself, and what a person or an
  AI entered, changed or confirmed, each with its reason. Lines added to the LSD input, Bredt's rule and longer reaches are named, in
  the doubts as well.
- A report shows the entries its conclusion was drawn from, and says so if they were changed later.

### Fixed

- Report, doubts and NMReDATA sometimes named the wrong proton of a CH2 for a COSY correlation.
- "All correlations count as couplings over two or three bonds" was said even if one was allowed to span four.
- SDF and NMReDATA no longer suggest cis or trans where nobody determined it.
- The sentences of a conclusion appear in the language of the report, in whichever language it was drawn.
- Using or holding back a correlation without a reason no longer deletes what was measured for it.
- A shift such as 1.085 is rounded the same way everywhere.
- Known compounds: trying again right after a failed download was sometimes refused as "already being fetched".

## [0.1.0] - not yet released

The first preview. It is a prototype: please check its results, and expect errors.

### Added

- **Open data**: Bruker, JCAMP-DX, Varian/Agilent, JEOL, NMRPipe and nmrML, in one and two dimensions, from folders, ZIP archives
  or single files. The kind of experiment is recognised and can be corrected. Files of other programs are named, with the way to
  export the data.
- **Other spectra**: mass (mzML), infrared and UV/Vis (JCAMP-DX) beside the NMR spectra; molecular formulas from an exact mass.
- **Process and measure**: window, zero filling, transform, phase, baseline, referencing; signals, integrals, multiplets, cross-peaks;
  several spectra in one picture. The original data are never changed.
- **Elucidate by hand**: atoms and correlations proposed from the spectra, open alternatives, correlations used, held back or rejected
  with a reason, rules and known bonds, fragments that are required or forbidden (drawn, typed or taken from a list with 481 terpene
  skeletons), the LSD input line by line, Surge as second engine. The search runs again after every change and lists all structures that
  agree, with LSD 3.5.3 by Jean-Marc Nuzillard.
- **Judge**: ranking by predicted 13C shifts with the deviation of each atom, comparison side by side with the correlations that speak
  for one structure and against another, what many candidates have in common and which measurement would divide them, candidates
  favoured or rejected with a reason, what follows if a correlation is read differently, whether the first candidate stays first if one or
  two couplings reach further, which entries contradict each other, what would be left without an assumption, why a structure of
  your own, typed or drawn, is excluded, a list of what a result rests on.
- **Work with an AI, if you want**: Claude Code with your own account, the Claude API, local models or other services. It works with the
  same commands as you, you see each step, can pause it, ask it, correct it and take over. Nothing is sent before you agree in the project;
  titles and file names never are. A second AI tries to refute a conclusion without seeing the reasons for it. Programs from outside
  can use the tools as well (Model Context Protocol), asked about in each project.
- **Take the results along**: a report in which every statement leads to its peak, as PDF; text for the supporting information in the
  style of ACS, RSC, Wiley or J. Nat. Prod.; shifts as CSV, structures as SDF and SMILES, NMReDATA to write and to read, pictures of
  spectra as SVG and PNG, and a copy of the project without names and paths.
- **Known compounds**: a separate search in a database of 1.1 million compounds, an optional download.
- **Record**: every step with its reason, undo and redo without limit, the searches with what changed between them and the way back to an
  earlier one, one project file with everything in it, recovery after a crash and of damaged files.
- **Files from strangers** are safe to open: text stays text in the window and in everything the app writes, archives cannot swell or
  reach outside their folder, and nothing connects to the network without being asked.
- **Look back**: the project as it was after each step, one by one or played, with what the AI said; the record can be searched by words,
  by person, AI or app, and by atom or signal.
- **Projects that last**: files of older versions are upgraded, with a copy of the old one; from a damaged file everything readable is
  put together again.
- **Updates**: the app asks once whether it may look for new versions; what it loads is checked against a signature of our own.
- A tour through the example, help, English and German, light and dark, operation by keyboard.

### Known limits

- Constitution only, no stereochemistry.
- The proposals for atoms and correlations were made with few examples.
- How often an AI finds the right structure of an unknown compound has not been measured yet. Of the AI services only Claude Code and
  Ollama were tried for real; the others were tested against a stand-in.
- Tried on build machines, hardly on ordinary computers. No version for Macs with an Intel processor or Windows on ARM.
- Non-uniformly sampled 2D data are recognised but not reconstructed.
- The packages for macOS and Windows are not signed; both systems warn at the first start, and Windows with Smart App Control refuses.
- [All known gaps](https://github.com/steinbeck/ailsa-desk/issues?q=is%3Aissue+is%3Aopen+label%3A%22known+gap%22)

[Unreleased]: https://github.com/steinbeck/ailsa-desk/commits/main
[0.1.0]: https://github.com/steinbeck/ailsa-desk/releases
