# Proposals for atoms and correlations

How `atoms.propose` and `links.propose` (`crates/desk-app/src/propose/`) read the spectra, how well they do, and where they fail.

A proposal becomes a condition every candidate has to satisfy. A wrong one excludes the right structure for good and nobody notices; an
open question or a correlation held back only leaves more candidates. So a proposal decides only what is practically certain.

## Atoms

Each signal of the 13C spectrum may be foreign or stand for one to three carbons with 0 to 3 hydrogens. All readings are weighed together:

| Evidence | What it says |
|---|---|
| 13C shift | how often carbons at this shift carry 0 to 3 hydrogens and are sp, sp2 or sp3, counted in 60,000 structures drawn at random from COCONUT 2.0 (CC0), shifts predicted (`tools/proposals/carbon_kinds.py`) |
| 13C height | compared with the usual line of carbons with and without hydrogen in this spectrum; lines beyond the number of carbons show how high foreign ones are |
| DEPT-135, DEPT-90, APT | sign and presence, for weak lines with less weight |
| HSQC, HMQC | presence, sign if edited, one or two proton shifts; a missing cross-peak says more in a good spectrum |
| 1H integrals | hydrogens in a stretch against those of all signals with a cross-peak there; the scale is chosen so that stretches and formula fit |
| Formula | carbons and hydrogens add up; some carbons may be unseen, some hydrogens sit on O, N, S |

The readings of all signals are tied by integrals and formula and settled by passing messages between them (`weigh.rs`). `conclude.rs` turns
them into atoms: a number of hydrogens is excluded below 3 %, a hybridisation below 2 %, several carbons per signal need 90 % (70 % if
carbons would otherwise remain unseen). What stays open lists the likely alternative first, because the search tries them in this order.
These percentages are thresholds inside the program. They are not tested as probabilities and are never shown to people.

Before that the spectra are brought together (`evidence.rs`):

- **Which spectrum**, if there are several of a kind: a plausible axis, processed by the vendor, high contrast. An HSQC whose indirect
  dimension is a quarter turn off is taken last.
- **Shifted axes.** The offset of DEPT, HSQC and HMBC against the 13C spectrum, and of 1D against 2D proton shifts, is found by letting many
  signals vote and applied only if most of them agree. The shift of an atom is always that of the 13C spectrum.
- **Signs.** DEPT, APT and edited HSQC turned over as a whole are read the other way if that agrees better with the shifts. The basis of an atom
  names the direction the line has in the picture and which carbons point that way there.
- **Solvents:** the one a person entered counts, otherwise the one whose multiplet the 13C spectrum shows, otherwise that of the file. The lines
  are recognised by number and spacing, also on an axis that is off by up to 4 ppm. Integrals beside the solvent line in the 1H spectrum are
  not used.
- **Cross-peaks with a doubt** (edge, streak of noise, no 1H signal there, far below another in the same column or row) count little.
- **Two equal halves:** half as many signals as carbons and half the hydrogens.
- **Two carbons at one place** with one proton signal each become two atoms that are not equivalent.
- **Carbons only the HSQC shows:** a strong cross-peak where the 13C spectrum has no line, usually under the solvent, becomes a carbon if
  one is missing and the DEPT, where measured, shows it too.
- **Carbons the HSQC does not separate:** the cross-peak may be of either; then neither is taken for one without hydrogen, and
  correlations of that proton name both.
- **A DEPT-90 that shows CH2 and CH3 as well** is left aside.
- **Hidden protons:** a stretch with one hydrogen too many beside a CH2 that lacks one.

Atoms other than carbon come from the formula (`propose/hetero.rs`). For up to two S, N or P the number of bonds is left open where the
formula has the partners for a sulfone, a nitro group or a phosphate. With more of them S and N keep the usual number, unsaid, and
`checks.rs` names it; P gets five bonds. The charge of a cation goes to a nitrogen, that of an anion to an oxygen, unless the charges
present already add up.

`signals.outside` proposes which 13C signals to set aside, with the reason and without changing anything; `atoms.propose` leaves them out by
itself and says so. `atoms.insight` returns evidence and weights, for looking into a case.

## HMBC

Held back at first:

- a correlation below a share of the strongest one of the same proton: 40 % for CH3, 30 % for sp2 CH, 25 % for other CH and CH2. A methyl
  group turns freely, its couplings over two and three bonds are alike; at other saturated carbons they follow the angles and vary most;
- where several protons are possible, the strongest correlation of all of them is the measure;
- a peak on the foot of a more than five times stronger one of the same carbon, in streaks of noise, on feet and bulges in the indirect dimension.

Cross-peaks of a known proton where no carbon is known are kept as signals without a correlation if they would be used at once with one there: at
least 15 × noise and the share above, no streak, side lobe or foot. Without the share, 13 of 15 development cases had
some, mostly remains beside very strong methyl signals; with it 7 have, 5 of them at a 13C line that belongs to no atom. The
doubts put those first. Whether a carbon is missing there was not checked against the structures.

If carbons have no signal of their own, a correlation to a line that is higher than usual may belong to one hidden under it; then both are
named as alternatives.

Correlations of the 19 development cases that carry no other warning, by share:

| Share of the strongest | Correlations | longer than three bonds |
|---|---|---|
| below 0.10 | 105 | 70 |
| 0.10–0.20 | 38 | 18 |
| 0.20–0.30 | 26 | 5 |
| 0.30–0.40 | 35 | 2 |
| above 0.40 | 399 | 8 |

## COSY

Used only if seen on both sides of the diagonal, if the two carbons can be neighbours, and if it is not much weaker than others. Two carbons
cannot be neighbours if both are CH3; if one is =CH2 and the other saturated; if a CH3 above 1.55 ppm meets a CH2; if the signal of a CH3 or
an sp2 CH is not split. An atom has no more partners than it has room for; of three protons that all couple with each other the weakest
coupling is held back; between two sp2 CH less than 40 % of the strongest is taken for a coupling over four bonds. An sp2 CH with several
saturated partners of like strength but room for fewer keeps none of them: allylic couplings can be as strong as those of neighbours.

## Results

34 data sets from nmrXiv with known structures (CC0 or CC BY), Bruker, JEOL and JCAMP-DX. Before the first run they were divided: 19 for
development, 15 for testing. **The rules were made and tuned on the development half, so its numbers are too good.** The test half was
looked at only as sums; which cases fail there and why is not known. It was run four times: with the first complete
version, after a merge, with the last round of rules and after one more change to them; the second and the fourth run gave the same
sums as the one before.

"Before" is the version that used one rule after the other. Search with LSD, at most 1000 combinations, 60 s, eight cases side by side.

| | development, before | now | test, before | now |
|---|---|---|---|---|
| cases with a proposal for the atoms | 9 of 19 | 19 | 5 of 15 | 15 |
| hydrogens right / open / wrong | 76 / 5 / 35 | 253 / 32 / 3 | 45 / 19 / 9 | **153 / 32 / 9** |
| HMBC used, of these longer than three bonds | 150, 3 | 439, 2 | 114, 15 | **312, 9** |
| COSY used, of these no neighbours | 22, 6 | 63, 1 | 10, 1 | **45, 5** |
| right structure satisfies all entries (exact check) | 0 | 17 | 0 | **8** |
| right structure among the first 200 | 0 | 8 | 0 | **3** |

What this means: on the test half one in eighteen of the decided hydrogen counts is wrong, one in 35 of the used HMBC correlations is too long and
one in nine of the used COSY couplings is none between neighbours; 13 atoms sit on signals that belong to no carbon of the structure, and as
many carbons are missing. The last round of rules brought the development half from 13 to 17 cases without a contradiction and the test half
from 8 to 8: what still fails there is something the development half does not show. In 7 of the 15 test cases at least one entry excludes the right structure. **The proposals are a start that people have to go through, not a
result.** Whether the right structure satisfies all entries is decided by the exact check of the core (`exact.py`). The other counts depend on an
assignment made by `judge.py`; where the source gives none, a correlation may be counted as too long although it is right, or the other
way round. A first version of this page took the last row but one from `judge.py` too, which was wrong for three of the 34 cases.

Two more sets have published assignments, both with an APT instead of 13C and DEPT: anethole and galanthamine (nmrXiv P22). All carbons are
found with the published number of hydrogens, none is open, whether or not the solvent is entered (`crates/desk-app/tests/published.rs`; it needs
the public test data and is skipped without them).

## Known gaps

- Many cases still end with thousands of structures or at a limit, because short correlations are held back.
- Couplings over four bonds that are as strong as others are not recognised; nothing in the spectrum tells them.
- One development case is a JEOL HSQC with echo/antiecho selection that is read as States, which mirrors its signals.
- A spectrum that shows mainly another substance is not refused (one development case looks like a fatty acid).
- Open alternatives multiply. A search takes up to 1000 combinations and the one after each change up to 200, the likely ones first; what ends them is
  the time limit, and then the result is called incomplete. Of the 19 development cases 16 need at most 248. How long that takes was measured on a
  server only, not on an ordinary computer.
- Triple bonds are allowed only where a partner is in sight, isothiocyanates between 126 and 140 ppm; other rare groups may be excluded.

## Doing it again

```text
python tools/proposals/run.py <core binary> <folder with cases> <output> --combinations 1000
python tools/proposals/exact.py <core binary> <folder with cases> <keys.json> <exact.json>
python tools/proposals/judge.py <output> <keys.json> --exact <exact.json> --half development --details
```

The data are not part of the repository. `run.py` never sees the keys. New rules are made with `--half development`; `--half test` is
for milestones, and only the last line is to be read.
