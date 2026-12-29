# Roadmap

Where Ailsa-Desk is going, and in which order. No dates: a stage is done when it has been checked in the running app. The details are in
[docs/PLAN.md](docs/PLAN.md), the state of single behaviours in [features.json](features.json), open work in the
[milestones](https://github.com/steinbeck/ailsa-desk/milestones), what has been shown so far in [docs/ACCEPTANCE.md](docs/ACCEPTANCE.md).

## 0.1: prototype

A chemist installs the app, opens the example and finds the structure by hand, without an account and without help. An AI does the same
and can be watched, stopped and corrected.

A tick means that a [reviewer](docs/ACCEPTANCE.md#9-list-of-features) has confirmed it. Much of what has none is there already and can be tried.

- [x] The example, from the raw folder to the right structure
- [x] Processing of raw data, compared with the vendors' spectra
- [x] Ranking and comparison of candidates, test of a structure of your own
- [x] LSD input to read and to edit, Surge as second engine
- [x] Record, undo, looking back, project file
- [x] Separate search for known compounds
- [x] Tour through the example and help, English and German
- [x] Mass and IR spectra as hints for people and AI
- [x] What-if, contradictions, long-range couplings, equivalent atoms
- [x] Report, text for journals, structures and pictures as files
- [x] AI runs in the window: pause, question, correction, limits, failures
- [x] Operation by keyboard and with a screen reader
- [ ] Readers for all planned NMR formats, damaged files, NMReDATA to write
- [ ] Fragments, unusual numbers of bonds, conclusions after several searches
- [ ] Real runs with the Claude API and with services that have the interface of OpenAI; a second AI as reviewer
- [ ] Packages and updates for macOS, Windows and Linux, from a release
- [ ] Blind test of the AI on ten compounds: [measured](docs/BLIND-TEST-RESULTS.md), 10 of 10, but 8 of them also without the app; no reviewer
  has examined it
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
