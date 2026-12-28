# Plan

What Ailsa-Desk is meant to do, how it is built and in which order. Decisions with reasons and rejected alternatives are
in [DECISIONS.md](DECISIONS.md), the observable behaviours in [`features.json`](../features.json).

## 1. The activity

People do not want "a spectrum viewer with a solver". They want to **turn ambiguous signals into a statement about
connectivity that holds up, and to notice when they cannot**. That activity has a shape the program must follow:

1. **Look.** Which signals are real, which belong to solvent, impurity or noise?
2. **Count.** Do atoms, hydrogens and unsaturation add up to the formula? What is missing?
3. **Relate.** Which atom talks to which? Most relations are ambiguous: two carbons lie close together, a coupling may run
   over four bonds, a weak spot may be noise.
4. **Suppose.** Fix what is certain, leave open what is not, and remember which is which.
5. **Exhaust.** Let an engine list everything that fits. Not one structure that fits: all of them.
6. **Judge.** Which candidates survive a comparison with the shifts, and what separates the first from the second?
7. **Doubt.** What would have to be wrong for the answer to be wrong? Was the right structure excluded before the search began?
8. **Go back.** Nearly every case returns from 5, 6 or 7 to 1, 3 or 4.

The dangerous errors happen early (steps 1 to 4) and show late (step 6), where every ranking has a first place. So the
program keeps doubt visible from the first signal to the last sentence of the report.

## 2. Architecture

```
┌──────────────────────────────┐   ┌───────────────────────┐
│ Interface (TypeScript)       │   │ AI                    │
│ spectra, atoms, links,       │   │ API · Claude Code ·   │
│ candidates, record           │   │ OpenAI-compatible·MCP │
└──────────────┬───────────────┘   └───────────┬───────────┘
               │  the same commands, the same queries      │
┌──────────────▼───────────────────────────────▼───────────┐
│ desk-core: commands → transactions → journal → state     │
├────────────┬─────────────┬──────────────┬────────────────┤
│ spectro-io │ spectro-dsp │ case-engine  │ chem service   │
│ readers    │ processing  │ LSD, Surge   │ Python: RDKit, │
│            │ peaks       │ (processes)  │ shiftpred      │
└────────────┴─────────────┴──────────────┴────────────────┘
```

### 2.1 The command layer

Every action with a meaning in the subject (set a peak, hold a correlation back, start an engine, reject a candidate) is
exactly one **command**. Interface, AI, command line and tests issue the same commands. There is no other way to change a
project.

- A command is a typed value (`atoms.set`, `links.set_status`, `engine.start`, ...). The Rust type is the only definition;
  the TypeScript types, the JSON schemas of the AI tools, the MCP tool list and the command reference are generated from it.
- A command runs in a **transaction** that creates, changes or removes **entities** (spectrum, peak, atom, link, rule,
  fragment, run, candidate, judgement, note, result). The transaction records each entity before and after.
- Committed transactions form the **journal**: number, time, actor, command, reason, entity changes. The state is the
  journal folded from the start. From this one structure follow
  - undo and redo, common to human and AI (apply the changes backwards),
  - withdrawing a single earlier step, refused with the reason if later steps built on it,
  - the live view (the interface receives the same entity changes),
  - "what did the human change since you last looked" for the AI,
  - playback of a run, crash recovery and the record in the report.
- **Origin.** Each entity says where it comes from: *measured* (from the file), *computed* (by a named routine with its
  settings), *judged by AI* (model, run), *set by a human*, *imported*. A later change keeps the earlier origins in the
  journal.
- **Reasons.** Commands that decide something carry a sentence "why". It is optional for people and required for the AI;
  it is what the live view shows.
- **Queries** read and never change: lists, one spectrum region as numbers, a picture of a region, the checks, the LSD
  input, the differences between candidates.
- **Jobs** (engine runs, predictions, downloads) report progress outside the journal; only start and outcome are recorded.

### 2.2 No hidden chemistry

Code measures and enumerates; people or the AI decide. Where the app proposes something (hydrogen count from DEPT and HSQC,
hybridisation from a shift, assignment of a cross-peak), the proposal is an entity marked *computed*, with its basis and
with the alternatives it could not exclude. An alternative left open is not resolved silently: the engine searches **every
combination of open alternatives that is consistent with the formula**, and the result states how many there were.

### 2.3 Problem and engines

`case-engine` takes a **problem**: atoms with allowed hydrogen counts and hybridisations, links with allowed path lengths,
bonds, neighbour rules, fragments (required, forbidden), ring rules, number of links that may be broken. Because the check comes after the engine, **completeness is a property of the checked result**, not of the engine run: if
the engine stopped at a limit, the result reads "at least n, search incomplete", also for n = 0 or 1. An engine declares
what it can use (Surge: formula and ring limits only), what it could not express is reported, and everything an engine
cannot express is checked on the finished structures by the app, visibly. Two such cases are known for LSD: a proton signal
that may belong to either of two atoms, and a single link that may span four bonds while all others keep to three. The
engine gets the weaker statement, the app removes what violates the exact one and says how many that were.

Outcomes are a closed list: `not_run`, `refused` (input rejected before the start), `no_solution`, `solutions`,
`solution_limit`, `time_limit`, `cancelled`, `failed`. Nothing maps an incomplete search to "no solution".

LSD stays a separate program, called with files in its own folder. Diagnosis of contradictions and of solution floods works
by calling it many times with small changes and by comparing structures, never by reading its internals.

### 2.4 Project file

One SQLite file (`.ailsadesk`). The app works on a copy in its own folder, where every step is on disk at once, and writes the
user's file as a whole, atomically, when things are quiet and at the end. So the file can lie in a synchronised or network
folder; if somebody else changed it in the meantime, the app says so and keeps both. Content: journal, source files (compressed, content-addressed, unchanged), engine inputs and
outputs, AI transcript. Each committed transaction is on disk before the interface shows it as done. Format documented in
`docs/project-format.md`, readable with any SQLite tool.

### 2.5 Spectra

Matrices live in the core, not in the journal. The interface gets them as binary blocks. Contours are drawn on the graphics
card from the matrix itself, so the level can change continuously without computing geometry; the same field is contoured
on the CPU for export, for the AI's pictures and as a fallback.

### 2.6 AI

One trait, three providers. The AI gets commands and queries as tools and nothing else: no shell, no files, no web, no
reference database. Its strategy is a set of readable, versioned text files in `strategy/`. A run is an entity with state
(running, paused, waiting for an answer, stopped by limit, refused, quota used up, offline, finished). Pausing holds the
next tool call. Human changes are reported with the next tool result. Before a proposal becomes a result, a second session
with its own context and read-only tools tries to refute it.

Which commands an AI may use is part of the definition of each command; one without this mark does not compile. An AI acts
on what it has seen: a command that touches something a person changed since is refused together with the news, and what a
person has set the AI changes only after asking. A client from outside (MCP) needs the user's permission once and is marked
as *not isolated*, because it brings its own tools.

The tool host is the same for all providers: it carries out commands, holds them while paused, adds the news, counts
cost. Claude Code reaches it through the app's MCP server, the two network providers directly. Titles, comments and paths
of the data are withheld from the AI by default, because they often contain the name of the compound.

## 3. Interface

Four concepts were played through on a real case solved by hand (light table, cross table, question by question, case
record). None passes alone; see D-07. The frame stays, the middle changes:

```
┌───────────────────────────────────────────────────────────────────────────────────────┐
│ next question, or what the AI is doing and why                                        │
├──────────────┬──────────────────────────────────────────────────┬─────────────────────┤
│ Atoms        │ Spectra | Links | Compare | Report               │ What remains        │
│ named by     │                                                  │ 2 structures        │
│ their shift; │   spectra with 1D traces, 13C lines and slices,  │ best candidates,    │
│ H, sp2/sp3,  │   or the cross table: carbons × protons with the │ absolute deviations │
│ partners,    │   real piece of spectrum in each cell,           │ ─────────────────── │
│ doubts       │   or candidates side by side                     │ Doubts and what     │
│              │                                                  │ they would change   │
│ Spectra list │                                                  │ ─────────────────── │
│              │                                                  │ Record (human + AI) │
└──────────────┴──────────────────────────────────────────────────┴─────────────────────┘
```

- **The atoms are the spine.** A shift is the name of an atom; engine numbers appear only in the LSD input.
- **One selection** for peak, proton, carbon, link and bond, in every view at once.
- **What remains answers every step.** The search runs again in the background after each change, with its own short limit.
- **Doubt has a place.** Held links, open atoms and overlapping protons are listed with what they would change.
- **The kind of line tells how certain something is**, everywhere: solid = used, dashed = held back, dotted = may reach
  further, struck through = rejected, hollow = open. Colour only repeats it.
- **The next question** offers one step at a time (is 199.95 ppm a C=O? these two weak peaks exclude each other: which?)
  and can be ignored. During an AI run its sentence stands in the same place.
- Handling follows what experts have in their fingers: wheel = intensity or contour level, drag = zoom, double-click =
  back, crosshair linked across spectra, Esc = basic tool (`docs/dev/interaction.md`).
- System fonts, native menus and dialogs; look and names of its own.

## 4. What the app must say

The checks below are facts with place and next step, never percentages. They stand beside the result, in the report and
in what the AI and its reviewer get.

1. Several candidates cannot be told apart; which measurement would do it.
2. Not yet searched with long-range couplings allowed, or: allowing one changes the first candidate.
3. All candidates deviate far more than the predictor usually does.
4. One atom deviates strongly although the mean is good.
5. The predictor knows no similar environment for an atom.
6. Links that the candidate violates, with their length.
7. Expected two- and three-bond correlations that were not seen (a hint, not a counterproof).
8. Peaks that fit several atoms, with the distance and the real resolution.
9. Atoms and bonds no measurement supports.
10. Assumptions that carry the result: without this entry, n more structures.
11. Where the formula comes from, and what else fits the mass.
12. The search was incomplete (time, number, cancelled, combinations skipped).
13. Constitution only; stereochemistry was not determined.
14. A single candidate: absolute deviation first, no relative figure.

## 5. Order of work

*Changed after the review of the plan:* the checks of section 4 come before the AI; a thin AI slice follows directly after
slice 1; both languages and accessibility checks from the first slice on.

Vertical slices; `main` always runs. Each slice ends with the app being operated and looked at.

1. **Slice 1, from folder to ranking.** Bruker reader, 1D and 2D view, peaks, atoms, links, LSD, ranking, one window,
   installable package on all three systems, driven end to end in CI.
2. **Slice 2, working like an expert.** Cross table, what-if, live search, stability, compare, fragments, LSD input, undo
   and record, project file, recovery.
3. **Slice 3, raw data and formats.** Processing chain, all readers, multiplets, MS/IR/UV, damaged and hostile files.
4. **Slice 4, AI.** Tool host, Claude Code, Claude API, OpenAI-compatible, live view, pause and correction, reviewer, MCP.
5. **Slice 5, results.** Checks, report, supporting information, NMReDATA, playback, reference database.
6. **Slice 6, for everyone.** Tour, help, German, accessibility, settings, updates, diagnostics, documentation site.
7. **Acceptance.** Blind test, fresh-eyes review, release.

Readers, engines, chem service, display library and AI providers have fixed interfaces and can be built in parallel; the
command layer, the model and the interface frame are in one hand.

## 6. Judges

| Claim | Judge |
|---|---|
| Files are read correctly | nmrglue and ailsa on the same files |
| Processing is correct | the vendor's processed spectrum in the same data set |
| LSD is driven correctly | LSD called directly with the same input |
| The example is solved correctly | the evaluation by hand, round by round: 45, 10, 4, 2, 1 structures |
| The app does not make a wrong answer look good | the trap found by hand: one weak peak too many gives exactly one, wrong structure |
| The structure is right | InChIKey, compared after the run by a separate script |
| Packages work | machines without development tools |
| The interface is understood | an agent that knows only the interface; later people |

Drawing (reference pictures per system, drawn positions against numbers), ported code (the original, numerically) and security
(fuzzing, hostile data) have judges of their own in `docs/dev/`. For each entry of the feature list the evidence says per
system whether the app was *operated* there, *simulated* or *not tried*: CI machines have no trackpad and no graphics card, and
a subscription does not belong into CI.

## 7. Risks

| Risk | Answer |
|---|---|
| Interface technology fails on one system | decided by experiment before building (D-02); the core does not depend on it |
| LSD on Windows behaves differently | same inputs on all systems in CI, solution sets compared |
| Update of an app without Apple certificate | tried in the experiment; signing can be switched on later by adding secrets only |
| Rules for Claude Code change, or isolation breaks with a new version | tool list checked before each run, run refused otherwise; daily changes caught by a test with decoys |
| Refusals by the model on natural product questions | own state, resumable, never a silent change of model |
| Overfitting to the example | development sets and blind sets are separate; blind sets are chosen by rule before the first run |
| The search explodes with open alternatives | combinations are counted and limited, skipped ones are named in the result |
| Too much at once | every slice is complete and shippable; gaps are listed, not hidden |
| The app writes the wrong LSD input and nobody notices | at least 100 known structures with ideal correlations: the right one must be among the solutions, and an independent script checks every solution against every condition |
| People turn doubts until "1" is left | the number of variants tried is part of the result; one candidate is never shown as success |
| The example shapes the rules | two more worked cases (symmetrical, with nitrogen), four development sets, and a wrong structure with small deviations |
| The blind test deceives itself | protocol frozen before the first run (`docs/BLIND-TEST.md`): selection rule, yardstick, overlap with the training data of the shift prediction, control with formula and shifts only |
| Not enough AI runs | 20 are allowed: 4 for development, 3 for acceptance (each covering several entries), 10 blind, 3 in reserve |
| Unsigned packages are blocked | the test sets the mark of a downloaded file, uses a user name with umlaut and space, and records what the system says |
