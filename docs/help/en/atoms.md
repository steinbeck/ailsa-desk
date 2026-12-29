---
title: The atoms
order: 4
places: atoms
words: hydrogen, hybridisation, CH, CH2, CH3, formula, balance, bond, MULT, BOND, DBE, multiplicity, valence, charge, salt, ion, nitro, N-oxide, sulfone, sulfoxide, phosphate, equivalent, symmetry
---
The list on the left is the backbone of the case. Every atom is named by its shift, because that is what you see in the spectrum. The small names (C1, O2) appear in the record and in the LSD input.

Each row shows hydrogens, hybridisation, fixed bonds and the number of HMBC partners. Doubtful partners, held back as noise or for less than a tenth of the strongest signal, stand after a plus: *5+2*. An exclamation mark says that a methyl group has more than four partners. At least one of them must then be further away than three bonds.

## Leave open what you do not know

Open an atom with the button at the end of its row, or with Tab and Enter. You can choose several hydrogen counts or hybridisations at once. The atom then has a dashed frame, and the search tries every combination that fits the formula. That costs time, but it does not exclude the right structure.

Below each choice stands why the app proposed it. Only what you change becomes a decision of yours; a new name changes nothing else.

## Sulfones, nitro groups, phosphates

¹H and ¹³C spectra do not show how many bonds a sulfur, nitrogen or phosphorus has. The app therefore treats the number of bonds like the number of hydrogens: you can enter it or leave it open.

| | Usual | Others |
|---|---|---|
| S | 2: thiol, thioether, thiophene | 4: sulfoxide; 6: sulfone, sulfonamide, sulfate |
| N | 3: amine, amide, imine, pyridine | 5: nitro group, N-oxide, both counted as N=O |
| P | 3: phosphine, phosphite | 5: phosphate, phosphonate, phosphine oxide |

In the list you read **S(II/IV/VI)** for an open question and **S(VI)** for an answer. If the formula allows another number and nobody has said anything, the app uses the usual one, asks you above, and repeats it under *Doubts*. Other groups, such as azides, need charges.

## Salts and ions

Enter the formula of the ion alone, with the charge at the end: C5H14NO+ for choline, C2H3O2- for acetate, C4H4O4 2- for a double charge. The counter-ion does not belong to it. Then say which atom carries the charge. An N⁺ has four bonds, an O⁻ one.

## Equivalent atoms

If several atoms share a signal by symmetry, enter their number in the form of one of them. The others then have its shift, its hydrogens and its correlations. If two atoms share a line by chance only, open the line with the tool **Assign** and press **also** at the second atom.

## Fix a bond

1. Click the first atom.
2. Click the second one with Ctrl, Cmd or Shift held. With the keyboard: Ctrl or Cmd and Enter.
3. Press **Bond the two atoms** below the list.

Typical is a C=O whose shift leaves no doubt. A bond you fix is an assumption like any other; it stands in the record and can be taken back.

## Balance

Below the list you read whether atoms and hydrogens add up to the formula, and how many [double bond equivalents](glossary.md#dbe) the formula has. As long as something is missing, a number of structures does not mean much. The app also says if the hybridisations ask for more double bonds than the formula allows, or if one sp² atom is left without a partner. The extra double bonds of sulfones, nitro groups and phosphates are not part of the double bond equivalents.
