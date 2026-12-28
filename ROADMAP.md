# Roadmap

Where Ailsa-Desk is going, and in which order. No dates: a stage is done when it has been checked in the running app. The details are in
[docs/PLAN.md](docs/PLAN.md), the state of single behaviours in [features.json](features.json), open work in the
[milestones](https://github.com/steinbeck/ailsa-desk/milestones), what has been shown so far in [docs/ACCEPTANCE.md](docs/ACCEPTANCE.md).

## 0.1: prototype

A chemist installs the app, opens the example and finds the structure by hand, without an account and without help. An AI does the same
and can be watched, stopped and corrected.

- [x] From a Bruker folder to a ranked list of structures
- [x] Readers for all planned NMR formats, compared with independent readers
- [x] Processing of raw data, compared with the vendors' spectra
- [x] What-if, contradictions, comparison of candidates, record and undo
- [x] Separate search for known compounds
- [x] Mass, IR and UV spectra as hints
- [ ] Packages for macOS, Windows and Linux, tested on machines without development tools
- [ ] AI runs in the window: Claude Code, Claude API, services with the interface of OpenAI, local models
- [x] Rules, known bonds, LSD input to read and to edit, Surge as second engine
- [ ] Fragments drawn by hand
- [ ] Report, supporting information, export of structures and tables, NMReDATA
- [x] Tour through the example and help, English and German
- [ ] Updates
- [ ] Blind test of the AI on ten compounds, with the protocol in [docs/BLIND-TEST.md](docs/BLIND-TEST.md); all runs are reported
- [ ] Review by somebody who knows only the assignment and the app

## After that

In the order in which it seems useful now; what people report will change it.

- Signed packages, so that macOS and Windows no longer warn
- Results of the first users: which data are read wrongly, where people get stuck
- Rules for proposals tested on more compounds than the examples they were made with
- Reconstruction of non-uniformly sampled data
- Libraries for reading and processing NMR data (`spectro-io`, `spectro-dsp`) published for use in other programs

## Not planned

Determination of stereochemistry without a person, accounts and storage in a cloud, several people in one project at the same time, mobile
devices, control of spectrometers.

## 1.0

When the file format is stable and people outside the project have used the app for their own compounds and found its statements
reliable.
