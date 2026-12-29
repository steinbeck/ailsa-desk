# Commands

<!-- Generated from crates/desk-core/src/command.rs. Do not edit; run
     cargo run -q -p desk-app --bin command-reference > docs/dev/commands.md -->

Everything that can be done to a project, for people, AI runs, MCP clients and tests alike. There is no other way to change
one. How a command is sent is described in [protocol.md](protocol.md), how it is carried out in
[ARCHITECTURE.md](../ARCHITECTURE.md).

- **Undo**: whether undo takes the step back. Facts, such as a search that ran, stay.
- **AI**: whether AI runs and MCP clients may use it.
- **Reason**: whether an AI has to say why. For people a reason is always optional.
- Arguments marked *optional* can be left out; the present value then stays as it is, unless the text says otherwise.
- An `id` names an entity of the project: `s2` a spectrum, `p41` a peak, `a7` an atom, `l12` a correlation.

## project

### project.set

Sets the title or the remarks of the project.

Undo: yes. AI: no. Reason: no.

| Name | Type |
|---|---|
| `title` | string, *optional* |
| `remarks` | string, *optional* |

## sample

### sample.set

Sets what is known about the substance: molecular formula in Hill order, charge, solvent, exact mass. For a salt give the formula of the ion alone, with its charge: `C5H14NO+` for choline. Fields left out stay as they are.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `formula` | string, *optional* |
| `charge` | integer, *optional* |
| `solvent` | string, *optional* |
| `exact_mass` | [ExactMass](#exactmass), *optional* |

### sample.formula_from_file

Takes the molecular formula that a file beside the measured data states. `offer` is its number in the report of the import. The other formulas that files state are turned down with it.

Undo: yes. AI: no. Reason: no.

| Name | Type |
|---|---|
| `source` | id |
| `offer` | integer |

### sample.decline_formulas

Turns down the molecular formulas that files beside the measured data state. The one entered stays.

Undo: yes. AI: no. Reason: no.

## data

### data.import

Takes files or folders into the project. The originals stay untouched.

Undo: yes. AI: no. Reason: no.

| Name | Type |
|---|---|
| `paths` | list of string |

### data.remove

Removes an imported source with its spectra, peaks and links.

Undo: yes. AI: no. Reason: no.

| Name | Type |
|---|---|
| `source` | id |

## spectrum

### spectrum.set_kind

Corrects what kind of experiment a spectrum is.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `spectrum` | id |
| `kind` | [SpectrumKind](#spectrumkind) |

### spectrum.show_version

Chooses which version of a spectrum is shown and used: raw, one of the vendor's, or `own`.

Undo: yes. AI: yes. Reason: no.

| Name | Type |
|---|---|
| `spectrum` | id |
| `part` | string |

### spectrum.process

Processes the raw data of a spectrum with the given steps; the result becomes its version `own`.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `spectrum` | id |
| `recipe` | [Recipe](#recipe) |

### spectrum.auto_phase

Finds the phase automatically and stores it in the recipe of the version `own`.

Undo: yes. AI: yes. Reason: no.

| Name | Type |
|---|---|
| `spectrum` | id |

### spectrum.reference

Shifts an axis so that the position `from` becomes `to` (ppm). `dimension` 0 is the slowest one. With `linked`, all spectra with this nucleus measured on the same sample follow.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `spectrum` | id |
| `dimension` | integer |
| `from` | number |
| `to` | number |
| `linked` | boolean |

## peaks

### peaks.pick

Picks peaks above a multiple of the noise, in the whole spectrum or a region. Peaks set or judged by a person or an AI stay. The threshold is relative to the noise, not to the strongest peak.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `spectrum` | id |
| `min_snr` | number |
| `region` | list of 2 × number, *optional* |

### peaks.add

Adds a peak. With `snap` it moves to the top of the nearest signal, at most `reach` away: a distance for each dimension, slowest first, in the unit of its axis; left out, some points of the spectrum. Where nothing stands out from the noise this is refused. Without `snap` the peak is set exactly there, and carries a note if there is only noise.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `spectrum` | id |
| `at` | list of number |
| `snap` | boolean |
| `reach` | list of number, *optional* |

### peaks.move

Moves a peak to another position, in the unit of its axis: ppm, outside NMR cm⁻¹, nm or m/z.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `peak` | id |
| `at` | list of number |

### peaks.set_role

Says what peaks are taken for: signal, solvent, impurity, artefact, unsure.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `peaks` | list of id |
| `role` | [PeakRole](#peakrole) |

### peaks.remove

Removes peaks and the links taken from them.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `peaks` | list of id |

## ranges

### ranges.add

Integrates a stretch of a 1D spectrum. `protons` states how many protons it stands for. A signal is integrated once: a stretch that is covered already is refused, one that overlaps a little ends where the other one begins.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `spectrum` | id |
| `from` | number |
| `to` | number |
| `protons` | number, *optional* |

### ranges.detect

Finds stretches with signals in a 1H spectrum and integrates them.

Undo: yes. AI: yes. Reason: no.

| Name | Type |
|---|---|
| `spectrum` | id |
| `min_snr` | number |

### ranges.set

Changes a stretch: limits, number of protons, multiplet, atoms. Fields left out stay as they are; with new limits the number of protons follows the area.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `range` | id |
| `from` | number, *optional* |
| `to` | number, *optional* |
| `protons` | number, *optional* |
| `multiplet` | [Multiplet](#multiplet), *optional* |
| `atoms` | list of id, *optional* |

### ranges.analyse

Determines pattern and coupling constants of a stretch. A pattern that is not certain is called `m`, with the reason and, if the lines are evenly spaced, their distance.

Undo: yes. AI: yes. Reason: no.

| Name | Type |
|---|---|
| `range` | id |

### ranges.calibrate

Sets the scale of the integrals of a spectrum: `range` stands for so many protons, all others follow by their area.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `range` | id |
| `protons` | number |

### ranges.remove

Removes stretches.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `ranges` | list of id |

## signals

### signals.assign

Says which atoms a signal of a 1D spectrum belongs to. `signal` is a peak or a stretch. A 13C peak gives the atom its shift, a 1H signal the shift of one of its protons. Without atoms the signal is released.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `signal` | id |
| `atoms` | list of id |

## atoms

### atoms.propose

Proposes an atom list from the formula, the 13C peaks, DEPT/APT and HSQC. Each proposal is marked as computed and keeps the alternatives the spectra do not exclude. Atoms already set by a person or an AI stay.

Undo: yes. AI: yes. Reason: no.

### atoms.add

Adds an atom. More than one value for `hydrogens` or `hybrid` leaves the question open; every combination that agrees with the formula is then searched.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `element` | string |
| `shift` | number, *optional* |
| `hydrogens` | list of integer |
| `hybrid` | list of [Hybrid](#hybrid) |
| `proton_shifts` | list of number |
| `peak` | id, *optional* |

### atoms.set

Changes an atom. Fields left out stay as they are; more than one value leaves a question open, and every combination is searched. `valence` is the number of bonds, where more than one is common: 2, 4 (sulfoxide) or 6 (sulfone, sulfonamide) for sulfur, 3 or 5 (nitro group, N-oxide; both written with N=O and without charges) for nitrogen, 3 or 5 (phosphate, phosphine oxide) for phosphorus. If nobody says anything, the usual number is assumed. `hybrid` speaks about the usual number; with 4, 5 or 6 bonds the double bonds follow from the group. `charge` is that of this atom; those of all atoms must add up to the charge of the substance. A nitrogen with a charge of +1 has four bonds, an oxygen with -1 has one.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `atom` | id |
| `shift` | number, *optional* |
| `hydrogens` | list of integer, *optional* |
| `hybrid` | list of [Hybrid](#hybrid), *optional* |
| `charge` | integer, *optional* |
| `valence` | list of integer, *optional* |
| `proton_shifts` | list of number, *optional* |

### atoms.clear_shift

Takes the shift from atoms, and with it the signal it came from. The atoms stay, with everything else known about them.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `atoms` | list of id |

### atoms.set_equivalents

Says how many equivalent atoms share the signal of an atom (2 for the CH pairs of a para-substituted ring). Atoms with the same line are taken for it first, then atoms of the same element about which nothing is known yet, then copies are created. With a smaller number the surplus is removed. All of them share the links.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `atom` | id |
| `count` | integer |

### atoms.name

Gives an atom another name, such as its position number in the literature (`C-4a`). Changes nothing else.

Undo: yes. AI: yes. Reason: no.

| Name | Type |
|---|---|
| `atom` | id |
| `label` | string |

### atoms.renumber

Numbers the atoms anew: carbons by falling shift, then the other elements. Names given by somebody stay.

Undo: yes. AI: yes. Reason: no.

### atoms.remove

Removes atoms and everything that refers to them.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `atoms` | list of id |

## links

### links.propose

Turns the cross-peaks of a 2D spectrum into links by comparing them with the shifts of the atoms, within the given tolerances in ppm. Cross-peaks that fit several atoms keep all of them. New links are held, not used, if they could be something else (one-bond leak, more than three bonds). Strong cross-peaks of an HMBC at a known proton but no known carbon become signals without a link: a carbon may be missing there.

Undo: yes. AI: yes. Reason: no.

| Name | Type |
|---|---|
| `spectrum` | id |
| `tolerance_indirect` | number |
| `tolerance_proton` | number |

### links.add

Adds a link. For HMBC and one-bond links `a` is the observed atom, `b` the atom carrying the proton; several atoms on a side mean "one of these".

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `kind` | [LinkKind](#linkkind) |
| `a` | list of id |
| `b` | list of id |
| `status` | [LinkStatus](#linkstatus) |
| `reach` | 2 × integer, *optional* |

### links.set

Changes links: use, hold or reject them, change the atoms or the number of bonds they may span. The usual numbers, 2 to 3 for HMBC and 3 for COSY, make it an ordinary correlation again, which a search with long-range couplings may stretch. Any other numbers hold as they are in every search.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `links` | list of id |
| `status` | [LinkStatus](#linkstatus), *optional* |
| `a` | list of id, *optional* |
| `b` | list of id, *optional* |
| `reach` | 2 × integer, *optional* |

### links.remove

Removes links for good; `links.set` with the status `rejected` keeps them visible.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `links` | list of id |

## bonds

### bonds.add

Fixes a bond between two atoms.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `a` | id |
| `b` | id |

### bonds.remove

Removes fixed bonds.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `bonds` | list of id |

## rules

### rules.add

Adds a rule: each of `atoms` has exactly, at least or at most `n` neighbours among `of`.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `atoms` | list of id |
| `count` | [Count](#count) |
| `n` | integer |
| `of` | [AtomSet](#atomset) |

### rules.remove

Removes rules about neighbours.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `rules` | list of id |

## fragments

### fragments.add

Adds a fragment that every candidate must or must not contain. It holds no charges: a nitro group is N with two double bonds to O, an N-oxide has N=O, a sulfoxide S=O.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `name` | string |
| `mode` | [FragmentUse](#fragmentuse) |
| `atoms` | list of [FragmentAtom](#fragmentatom) |
| `bonds` | list of [FragmentBond](#fragmentbond) |

### fragments.set

Changes a fragment. Fields left out stay as they are.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `fragment` | id |
| `name` | string, *optional* |
| `mode` | [FragmentUse](#fragmentuse), *optional* |
| `atoms` | list of [FragmentAtom](#fragmentatom), *optional* |
| `bonds` | list of [FragmentBond](#fragmentbond), *optional* |

### fragments.remove

Removes fragments.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `fragments` | list of id |

## search

### search.set

Changes how the next search works. `long_range` is the number of used links that may span more bonds than usual. `forbidden_rings` lists ring sizes no candidate may contain. Fields left out stay as they are.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `engine` | string, *optional* |
| `time_limit_s` | integer, *optional* |
| `max_solutions` | integer, *optional* |
| `long_range` | integer, *optional* |
| `forbidden_rings` | list of integer, *optional* |
| `bredt` | boolean, *optional* |
| `max_combinations` | integer, *optional* |
| `extra_lsd` | string, *optional* |

### search.set_manual_lsd

Replaces the generated LSD input by a text of your own, or returns to the generated one with an empty text.

Undo: yes. AI: no. Reason: no.

| Name | Type |
|---|---|
| `text` | string |

### search.start

Starts a search for all structures that satisfy atoms, used links, bonds, rules and fragments. Returns at once; the outcome appears in the run. `long_range` tries this once with so many used links that may span more bonds than usual, without changing the settings.

Undo: no. AI: yes. Reason: no.

| Name | Type |
|---|---|
| `long_range` | integer, *optional* |

### search.cancel

Stops a running search. What was found so far is kept and marked as incomplete.

Undo: no. AI: yes. Reason: no.

| Name | Type |
|---|---|
| `run` | id |

## rounds

### rounds.restore

Goes back to the entries an earlier search was made with: atoms, correlations, bonds, rules, fragments and settings become what they were then. Peaks, formula, notes and conclusions stay. One step, which undo takes back.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `run` | id |

## candidates

### candidates.rank

Ranks the structures of a run by their predicted 13C shifts, atom by atom.

Undo: no. AI: yes. Reason: no.

| Name | Type |
|---|---|
| `run` | id |

### candidates.judge

Favours or rejects a candidate, named by its InChIKey, or by InChIKey, a space and SMILES if tautomers share the InChIKey; without a verdict the judgement is taken back.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `key` | string |
| `verdict` | [Verdict](#verdict), *optional* |
| `reason` | string |

## conclusion

### conclusion.declare

Declares what can be said: a proposal, undecided between candidates, nothing fits, or not enough data. `key` is the InChIKey of the proposed candidate, followed by a space and its SMILES if tautomers share it. `run` is the search the conclusion rests on; without it that of the present entries. Only that the data do not suffice can be said without any search. `support` and `open` are sentences with the ids they rest on; `open` must name the strongest rival and every doubt that remains.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `kind` | [ConclusionKind](#conclusionkind) |
| `key` | string, *optional* |
| `support` | list of [Statement](#statement) |
| `open` | list of [Statement](#statement) |
| `run` | id, *optional* |

### conclusion.withdraw

Withdraws a conclusion.

Undo: yes. AI: yes. Reason: yes.

| Name | Type |
|---|---|
| `conclusion` | id |

## review

### review.record

Records the outcome of an attempt to refute a conclusion.

Undo: no. AI: yes. Reason: no.

| Name | Type |
|---|---|
| `conclusion` | id |
| `verdict` | [ReviewVerdict](#reviewverdict) |
| `findings` | list of [Statement](#statement) |

## notes

### notes.add

Writes a note on an entity or on the whole project.

Undo: yes. AI: yes. Reason: no.

| Name | Type |
|---|---|
| `about` | id, *optional* |
| `text` | string |

### notes.set

Changes a note; an empty text removes it.

Undo: yes. AI: yes. Reason: no.

| Name | Type |
|---|---|
| `note` | id |
| `text` | string |

## consent

### consent.give

Records the agreement to send data of this project to a recipient at an address. Replaces an earlier one for the same recipient and address.

Undo: no. AI: no. Reason: no.

| Name | Type |
|---|---|
| `recipient` | string |
| `address` | string |
| `kinds` | list of [DataKind](#datakind) |

### consent.withdraw

Withdraws an agreement. A run that rests on it ends.

Undo: no. AI: no. Reason: no.

| Name | Type |
|---|---|
| `consent` | id |

## app

### app.record

Outcome of a job, written by the app itself.

Undo: no. AI: no. Reason: no.

| Name | Type |
|---|---|
| `what` | string |

## Types

### AtomSet

Which atoms count as neighbours in a rule.

Either

| Name | Type |
|---|---|
| `among` | `"atoms"` |
| `ids` | list of id |

or

| Name | Type |
|---|---|
| `among` | `"element"` |
| `symbol` | string |

or

| Name | Type |
|---|---|
| `among` | `"hybrid"` |
| `value` | [Hybrid](#hybrid) |

or: Carbon atoms with this number of hydrogens.

| Name | Type |
|---|---|
| `among` | `"carbon_with_hydrogens"` |
| `count` | integer |

### ConclusionKind

What can be said at the end.

- `"proposal"`: One constitution is proposed.
- `"undecided"`: Several constitutions fit; the data do not decide.
- `"nothing_fits"`: Nothing found fits the data.
- `"not_enough_data"`: The data are not sufficient for a statement.

### Count

`"exactly"`, `"at_least"`, `"at_most"`

### DataKind

What is sent to an AI service. Agreed to one by one, so that a kind added later is asked for. Titles, file names, paths and comments of the data are never sent: they often name the compound.

- `"notes"`
- `"sample"`: Formula, charge, solvent, exact mass.
- `"peaks"`: Positions, intensities and integrals of the peaks, and stretches of spectra as numbers.
- `"pictures"`: Drawings of spectra and parts of them.
- `"structure"`: Atoms, correlations, rules, fragments, candidates and what was concluded.

### ExactMass

| Name | Type |
|---|---|
| `mz` | number |
| `ion` | string |
| `tolerance_ppm` | number |

### FragmentAtom

| Name | Type | |
|---|---|---|
| `element` | string | Element symbol, or `*` for any. |
| `hybrid` | list of [Hybrid](#hybrid) | Empty: any. |
| `hydrogens` | list of integer | Allowed numbers of attached hydrogens; empty: any. |
| `is` | id, *optional* | The atom of the problem this one is, if known. |
| `x` | number |  |
| `y` | number |  |

### FragmentBond

| Name | Type | |
|---|---|---|
| `a` | integer |  |
| `b` | integer |  |
| `order` | integer | 1, 2, 3; 4: part of an aromatic ring; 0: any. |

### FragmentUse

- `"required"`, `"forbidden"`
- `"off"`: Drawn, but not imposed.

### Hybrid

Number of double bonds an atom takes part in, as LSD counts it.

`"sp"`, `"sp2"`, `"sp3"`

### LinkKind

- `"one_bond"`: Carbon and its own proton.
- `"hmbc"`: Atom and a proton two or three bonds away.
- `"cosy"`: Two protons on neighbouring atoms.

### LinkStatus

Whether a link takes part in the search.

- `"used"`: Every candidate has to satisfy it.
- `"held"`: Believed or doubted, but not imposed; checked against the finished candidates.
- `"rejected"`: Not a correlation: artefact, noise, one-bond leak.

### Multiplet

| Name | Type | |
|---|---|---|
| `shift` | number |  |
| `pattern` | string | `s`, `d`, `dd`, `t`, `nonet`, `m`, `br s`. |
| `couplings` | list of number | Coupling constants in Hz, largest first. |
| `spacing` | number, *optional* | Distance of the lines in Hz where it is the same everywhere but no pattern is certain. Not a coupling constant yet. |
| `note` | [Text](#text), *optional* | Why there is no name, or what is missing in the measurement: a line cut in two, outer lines hidden in the noise. |

### PeakRole

What a peak is taken for.

- `"signal"`, `"solvent"`, `"impurity"`, `"artefact"`
- `"unsure"`: Nobody has decided, or it is doubtful.

### Recipe

Steps from raw data to a spectrum, one list per dimension, slowest first.

| Name | Type |
|---|---|
| `dims` | list of [DimRecipe](#dimrecipe) |
| `baseline` | [Baseline](#baseline) |

### Baseline

Either

| Name | Type |
|---|---|
| `method` | `"none"` |

or

| Name | Type |
|---|---|
| `method` | `"polynomial"` |
| `order` | integer |

or: Asymmetrically reweighted penalised least squares.

| Name | Type |
|---|---|
| `method` | `"smooth"` |
| `stiffness` | number |

### DimRecipe

| Name | Type | |
|---|---|---|
| `window` | [Window](#window) |  |
| `size` | integer | Points after zero filling; a power of two. |
| `phase0` | number |  |
| `phase1` | number |  |
| `pivot` | number | Position of the pivot as a fraction of the axis, 0 to 1. |
| `magnitude` | boolean | Show the magnitude instead of the phased real part. |

### ReviewVerdict

- `"holds"`: The attempt to refute it failed.
- `"objections"`: It may be right, but these objections remain.
- `"refuted"`: It contradicts the data.

### SpectrumKind

What was measured.

`"proton"`, `"carbon"`, `"dept45"`, `"dept90"`, `"dept135"`, `"apt"`, `"other1d"`, `"cosy"`, `"tocsy"`, `"noesy"`, `"roesy"`, `"hsqc"`, `"hmqc"`, `"hmbc"`, `"hsqc_tocsy"`, `"inadequate"`, `"other2d"`, `"mass_spectrum"`, `"infrared"`, `"raman"`, `"uv_vis"`, `"unknown"`

### Statement

A sentence with the entities it rests on.

| Name | Type |
|---|---|
| `text` | string |
| `refs` | list of id |

### Text

The same sentence in every language.

| Name | Type |
|---|---|
| `en` | string |
| `de` | string |

### Verdict

`"favoured"`, `"rejected"`

### Window

Either

| Name | Type |
|---|---|
| `shape` | `"none"` |

or

| Name | Type |
|---|---|
| `shape` | `"exponential"` |
| `hz` | number |

or: Lorentz-to-Gauss: `lb` in Hz (negative sharpens), `gb` position of the maximum, 0 to 1.

| Name | Type |
|---|---|
| `shape` | `"gaussian"` |
| `lb` | number |
| `gb` | number |

or: Sine bell shifted by `pi / ssb`; `ssb` 0 or 1 is the unshifted bell.

| Name | Type |
|---|---|
| `shape` | `"sine"` |
| `ssb` | number |

or

| Name | Type |
|---|---|
| `shape` | `"sine_squared"` |
| `ssb` | number |
