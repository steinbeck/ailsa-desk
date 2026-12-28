---
title: Comparing candidates
order: 8
places: compare
words: deviation, prediction, shift, MAE, ranking, shiftpred, HOSE, assignment, idea, hypothesis, SMILES, InChI, separate, common, too many solutions, favour, reject, next experiment
---
Choose two or three candidates on the right with **Compare**. Without a choice the first two are shown.

The table puts the carbons first in which the candidates differ most. There lies the question that decides between them. A row picked here is marked in all spectra.

## Test an idea of your own

Do you already have a structure in mind? Write it into the field at the top as SMILES or InChI and choose **Test**. With **Draw** you draw it instead; if you tested one before, the drawing starts from it. The app then says

- on which place it stands among the candidates, or
- which entries exclude it, how many bonds each of these correlations would span in it, and where the signal is.

Its deviation from the ¹³C shifts is shown in either case. If it fits the shifts better than every candidate and a single weak correlation stands against it, look at that signal first: it may be a coupling over four bonds.

## What separates two structures

Underlaid bonds are those not all of the structures shown have. Below stand the correlations that one structure can explain and another cannot, with the number of bonds between the two nuclei in each; **!** means out of reach. Correlations held back count here as well: they were not imposed, but one that fits only one of the structures is an argument. **Show signal** leads to it.

If the signals can be assigned in several ways, the number belongs to the assignment drawn. Where another one suits the correlation, that is noted.

**Favour…** and **Reject…** keep your judgement with its reason. It stands in the list of candidates and in the report and removes nothing.

## Many candidates

**All** sums them up. In the drawing, solid bonds are in every candidate, dashed ones only in some. Below stand the correlations that would divide the candidates best, with the number that would drop out. **Look there** shows the place in the spectrum. If there is a signal, add it; if there is none, that excludes nothing for certain.

Many candidates with a ring of three or four atoms? If nothing speaks for one, you can forbid such rings under [Further conditions](action:conditions.search).

## What the deviation means

The app predicts the ¹³C shift of every carbon in every candidate and compares it with yours. The mean deviation is the first thing to look at, the largest one the second: a single carbon that is 20 ppm off speaks against a structure even if the mean looks good.

- Differences of a few tenths of a ppm between two candidates decide nothing. The app says so where it applies.
- The prediction is less reliable for rare environments, such as small rings, unusual hetero atoms or metals.
- It knows no stereochemistry.

Shifts put candidates in order; they do not prove one. Look for a measured correlation that fits one candidate and contradicts the other.
