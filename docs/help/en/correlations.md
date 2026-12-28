---
title: Correlations and how certain they are
order: 5
places: links
words: HMBC, COSY, hold back, four bonds, long range, 4J, ELIM, artefact, satellite, ambiguous, cross table, dashed, dotted
---
Rows are carbons, columns are protons. Each field is the place where a cross-peak would lie, so you also see what is missing.

## The kind of line tells certainty

| Sign | Meaning |
|---|---|
| filled circle | used: two or three bonds |
| dashed circle | held back: seen, but not used |
| dotted circle | used, may reach up to four bonds |
| struck through | rejected, for example a satellite |
| ring with a dot | fits several atoms, one of them is meant |
| bar at the bottom | COSY, dashed if held back |
| diagonal line | the carbon that carries this proton (HSQC) |

The same kinds of line are used in the spectra.

## Change a correlation

Click a circle; the buttons at the bottom say what you can do. With the keyboard: arrow keys to move, `U` to use, `H` to hold back, `X` to reject. In an empty field `U` adds a correlation, a double-click does the same.

## Weak or doubtful?

HMBC couplings over four bonds happen, above all in aromatic rings, along double bonds and in chains shaped like a W. They look like any other cross-peak. If you use one as an ordinary correlation, the right structure is gone.

- **Hold back** if you do not know. You lose information, but nothing goes wrong. The app does this by itself with cross-peaks that are weak compared to the strongest one of the same proton.
- **Allow four bonds** if the peak is real but does not fit otherwise. It then still says that the two atoms are close. That is often worth more than deleting it.
- **Reject** only what is not a correlation at all.

The view [Doubts](doubts.md) shows what each choice would leave.
