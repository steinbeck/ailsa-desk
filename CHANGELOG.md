# Changelog

What changes for people who use the app. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), the version
numbers [Semantic Versioning](https://semver.org). Before 1.0 anything may still change; project files of older versions stay
readable.

## [Unreleased]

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
  with a reason. The search runs again after every change and lists all structures that agree, with LSD 3.5.3 by Jean-Marc
  Nuzillard.
- **Judge**: ranking by predicted 13C shifts with the deviation of each atom, comparison side by side, what follows if a correlation is
  read differently, which entries contradict each other, a list of what a result rests on.
- **Work with an AI, if you want**: Claude Code with your own account, the Claude API, local models or other services. It works with the
  same commands as you, you see each step, can pause it, ask it, correct it and take over. Nothing is sent before you agree in the project;
  titles and file names never are. A second AI tries to refute a conclusion without seeing the reasons for it. Programs from outside
  can use the tools as well (Model Context Protocol), asked about in each project.
- **Known compounds**: a separate search in a database of 1.1 million compounds, an optional download.
- **AI**: a model of your choice works on the case with the same commands as you, through Claude Code, the Claude API, a service with the
  interface of OpenAI or a model on your own computer. Every step can be watched, stopped and corrected; names, titles and paths of
  your data are not sent.
- **Record**: every step with its reason, undo and redo without limit, one project file with everything in it, recovery after a crash.
- **Files from strangers** are safe to open: text stays text in the window and in everything the app writes, archives cannot swell or
  reach outside their folder, and nothing connects to the network without being asked.
- **Projects that last**: files of older versions are upgraded, with a copy of the old one; from a damaged file everything readable is
  put together again.
- English and German, light and dark, operation by keyboard.

### Known limits

- Constitution only, no stereochemistry.
- Non-uniformly sampled 2D data are recognised but not reconstructed.
- The packages for macOS and Windows are not signed; both systems warn at the first start.
- [All known gaps](https://github.com/steinbeck/ailsa-desk/issues?q=is%3Aissue+is%3Aopen+label%3A%22known+gap%22)

[Unreleased]: https://github.com/steinbeck/ailsa-desk/commits/main
[0.1.0]: https://github.com/steinbeck/ailsa-desk/releases
