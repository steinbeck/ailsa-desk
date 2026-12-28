# Decisions

What was decided, why, on what evidence, and what was rejected. An entry is replaced when the decision changes; history is
in git. Decisions that rest on something not yet tried say so.

## Architecture

**D-01 One command layer for people and AI.** Every action is a typed command that runs in a transaction and is appended
to a journal; the state is the folded journal. *Why:* common undo, a complete record, a live view, playback, crash recovery
and automated operation all follow from one mechanism instead of six. *Evidence:* property test over random sequences by
two actors (`crates/desk-core/tests/history.rs`); it found two real errors on its first day. *Rejected:* state snapshots with
a separate log (two truths that drift apart); inverse commands for undo (each command would need a second one that is
tested less).

**D-02 Shell: Tauri 2 or Electron, decided by experiment.** Same core, same page, both packaged on all systems. Criteria in
this order: the installed app can be operated and looked at by an agent on all three systems; rendering is right and fluent
everywhere; package, signature and update work; then size and start time. *Result: pending.*

**D-03 The core is a program of its own**, written in Rust, without a window, usable from the command line. *Why:* the
shell stays exchangeable, everything of substance is tested without a window, and the MCP bridge talks to the same core.

**D-04 Chemistry in a bundled Python process.** RDKit and shiftpred run in an isolated, relocatable Python that the app
brings along. *Why:* InChIKeys and predictions must be exactly those the field uses; a port would have to be proven equal
first. *Rejected for now:* a Rust cheminformatics library; PyInstaller one-file (slow start, virus scanners).

**D-05 Project file is SQLite.** Journal, source files, engine files and transcripts in one file. *Why:* atomic writes at
each step, readable for decades with common tools, one file to pass on. *Rejected:* a ZIP container (every save rewrites
everything, so crash safety needs a second mechanism); a folder (falls apart when mailed or synchronised).

**D-06 Some statements LSD cannot express are checked afterwards.** LSD has no way to say "this proton belongs to C-9 or
C-10", and its tolerance for long couplings (`ELIM`) applies to all correlations together. LSD receives the weaker
statement; the app removes candidates that violate the exact one and reports the number. *Evidence:* evaluation by hand:
the correlation 0.93/163.11 as a normal one gives no solution, left out it gives two, limited to four bonds it gives the one
right structure. *Rejected:* separate runs per alternative as the only way (multiplies runs; still used for open hydrogen
counts and hybridisations, which change the problem itself).

## Interface

**D-07 A fixed frame with a changing middle.** Atoms on the left, what remains on the right, spectra, cross table,
comparison or report in the middle, the next question on top. *Why:* four concepts were tested against seven places where
an expert got stuck while solving a real case by hand. The light table loses held-back peaks from sight. The cross table
shows a methyl group with five partners at a glance but hides unexpected signals and line shapes. Questions help newcomers
and patronise experts. A case record is for reading, not for working. Together they cover all seven. *Not yet tested with
people.*

**D-08 The search runs along.** After every change the remaining structures are counted again in the background. *Why:* LSD
needs about a second for cases like the example, and most runs in the evaluation by hand were small probes. The expert had to
invent names for 25 rounds and lost track of them. *Risk:* large problems; hence an own short limit, and an outdated number
is never shown as current.

**D-09 The kind of line tells certainty.** Solid, dashed, dotted, struck through, hollow, the same on peaks, cells, links and
bonds. *Why:* doubt has to survive black-and-white printing and colour blindness, and has to look alike everywhere.

**D-10 No percentages for confidence.** The app states deviations, counts and what was not tried. *Why:* relative figures
such as DP4 distribute 100 % among the candidates presented; if the right one is missing they fail unavoidably (Marcarino et
al., Nat. Prod. Rep. 2022). In the evaluation by hand a single wrong candidate got a posterior of 1.0000.

**D-11 Wheel changes intensity or contour level, dragging zooms.** *Why:* Mnova, TopSpin and NMRium agree; only CcpNmr zooms
with the wheel and gets its own preset. *Evidence:* comparison of the public manuals, `docs/dev/interaction.md`.

**D-12 Vendor-processed spectra come first.** The spectrum the spectroscopist saw is the one shown first; own processing is
named as such. *Why:* a frequent complaint is that the same data look different in another program.

## Engines

**D-13 LSD unmodified, as a separate program**, called through files. GPL code is neither linked nor translated; its source is
part of each release.

**D-14 Surge as second engine**, to prove that the interface carries more than one. It counts isomers of small formulas and
says that it ignores 2D correlations.

**D-15 Long-range couplings are tried in steps, not asked for.** *Why:* every CASE program asks for the maximum number of long
couplings, which nobody knows. The app runs 0, 1 and 2 and shows whether the first candidate stays first. *Evidence:*
dichomitol: strict and with one long coupling the wrong structure is first, with two the right one (Elyashberg et al.,
Molecules 2023, 28, 3796).

**D-23 No ring size is forbidden by default.** Excluding three- and four-membered rings is common practice and cuts the
example from 45 to 15 structures. It is an assumption about chemistry, wrong for every epoxide and cyclopropane, and a default
would hide it. The app offers it when there are many solutions, with its effect, and keeps it as an entry like any other.

## AI

**D-16 The user's own Claude Code, unmodified, as a subprocess**, with only the app's tools. Sign-in stays in Claude Code; the
app never reads credentials, shows the command instead of offering a sign-in button, and does not close any way to sign in.
`--bare` is therefore not used (it cannot use a subscription). *Evidence:* Anthropic's legal page, read on 2026-12-28; isolation
tested with decoys (hooks, instructions, skills, foreign servers). *Open:* confirmation by Anthropic; agreement to the
commercial terms by the person responsible.

**D-17 No silent change of model.** Claude Code switches the model after a refusal by default; this is switched off, and the
model named in each answer is compared with the one chosen.

**D-18 The AI gets no names.** Titles, comments, paths and file names of the data are withheld unless the user allows it.
*Why:* they often name the compound (four parameter files of the example did), which would turn elucidation into recall, and
they are the easiest way to smuggle in instructions.

**D-19 The run is told by the app, not by the provider.** Journal and transcript in the project are the record; the session
kept by a provider is only a shortcut for continuing.

## Data and rules

**D-20 Repository data are CC0 or CC-BY only.** Test files under the MIT licence may be downloaded by script with a fixed
commit and checksum, are marked as not redistributable and never enter the repository.

**D-21 NMRium components are not used**, although their package says MIT, because parts they depend on are CC-BY-NC-SA.

**D-22 The example is `S3041` from nmrXiv** (C14H18O2, CC-BY-4.0, doi:10.57992/nmrxiv.p232.s3041). *Why:* all 14 carbon lines
are resolved, the case needs judgement (a long-range coupling as strong as the normal ones, overlapping protons, weak peaks that
contradict each other), and it was solved by hand without knowledge of the answer, so every stage has a reference value.

## Changes to the feature list

- 2026-12-28: 13 entries added after the evaluation by hand and the comparison of programs (slices, real resolution, cross-peaks at
  known positions, familiar handling, what-if, live search, single reach, stability, counts, assumptions, rounds, units of
  counts, single candidate). Nothing removed.
