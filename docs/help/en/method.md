---
title: From spectra to structure
order: 2
places:
words: how to, strategy, CASE, structure elucidation, student, workflow
---
A structure is a claim about which atom is bonded to which. The spectra support that claim, but many of their signals can be read in more than one way. The work therefore has two halves: collecting statements, and doubting them.

1. **Count.** The formula tells how many atoms there are and how many rings and double bonds ([DBE](glossary.md#dbe)). Every line in the ¹³C spectrum has to be a carbon, solvent or impurity.
2. **Sort.** DEPT and HSQC tell how many hydrogens each carbon carries. Hydrogens that no carbon carries sit on O or N.
3. **Join neighbours.** COSY shows which protons sit on neighbouring carbons.
4. **Join the pieces.** HMBC reaches over two or three bonds, also across carbons without hydrogen.
5. **Say what is obvious.** The search does not know shifts. That 200 ppm is a ketone has to be entered.
6. **Search.** The app lists *all* structures that fit, not only a good one.
7. **Compare.** Predicted shifts put the candidates in order. The deviation tells whether even the first one is good enough.
8. **Doubt.** Which entry would have to be wrong for the answer to be wrong?

Nearly every case leads back from step 6 or 7 to an earlier one. That is normal.

## Where mistakes come from

Mostly from the beginning, although they show at the end: a noise peak that was used, a coupling over four bonds taken for one over three, a hydrogen count decided too early. One wrong entry can exclude the right structure for good, and the rest then looks convincing. So leave open what you do not know, and [hold back](correlations.md) what you do not trust.
