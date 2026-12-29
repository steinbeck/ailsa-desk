---
title: What remains
order: 6
places: remains
words: structures, solutions, search, LSD, limit, time, incomplete, assignment, one structure, no structure
---
After every step the app searches again in the background and says how many structures fit all entries. The structures come from [LSD](glossary.md#lsd), which lists *all* of them.

## How to read the number

- **6 structures:** different molecules. Below it may say how many assignments there are: the same molecule with the signals distributed differently.
- **1 structure:** no proof. It only means that everything else contradicts an entry, and entries can be wrong. Look at the deviation and at the [doubts](doubts.md).
- **No structure fits:** at least one entry is wrong or too strict. The view [Doubts](doubts.md) looks for the one.
- **At least 3000; the limit of assignments was reached**, or **time ran out after 8 s:** the search is incomplete. What was found fits, but there may be more. The number says nothing about what else is possible until more entries make the search complete.

## The candidates

They are ordered by how well their predicted ¹³C shifts, taken together, match yours. The smallest mean deviation can therefore stand further down. *5.4 behind* means that the measured shifts are less to be expected from this structure than from the first by 5.4 powers of ten; below 1 the shifts do not decide between the two. It is no probability that the first one is right. Dotted rings mark atoms that are off by more than usual. **Compare** puts up to three side by side.

A mean deviation of about 2 ppm is common for right structures. If even the first one is far worse, the right structure may not be in the list at all.

## Structure from the file

If you opened a record with a structure (NMReDATA), that structure stands above the candidates. The app says whether your entries allow it and where it stands in the list. The search does not know it: if it finds the structure as well, that is a point in its favour. If entries stand against it, look at them before you decide which of the two is wrong.

## Switch it off

For large molecules the search after every change can be a burden. Switch it off or change its limits in the [settings](action:settings), and search when you want to.
