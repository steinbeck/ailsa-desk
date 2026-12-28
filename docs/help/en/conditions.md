---
title: Conditions of the search
order: 10
places: conditions
words: fragment, substructure, neighbour, rule, bond, ring, Bredt, Surge, LSD input, PROP, LIST, DEFF, GOODLIST, BADLIST, skeleton, terpene, SMILES, SMARTS
---
Beside the correlations you can demand more of a structure. The window with [the conditions](action:conditions.rules) opens from **What remains**. Beside each condition it says how many structures there would be without it. If nothing fits any more, the conditions without which something would fit stand out.

A condition is an assumption. Write down what it rests on; the reason stays with it and appears in the record.

## Rules about neighbours

A rule is a sentence: *C13 has exactly one CH neighbour*. It is useful when a multiplet says how many neighbours there are, but not which ones.

## Fragments

[A fragment](action:conditions.fragments) is a piece every structure must contain, or must not contain. There are three ways to make one:

- **Take it** from the list of building blocks. The terpene skeletons in it come with [LSD](glossary.md#lsd).
- **Type it** as SMILES or simple SMARTS: `CC(=O)O`, `[CH3]c1ccccc1`, `C~N`. A `C` stands for any carbon, whatever hydrogens it has.
- **Draw it**. Choose a tool and click, or pull a bond out of an atom. All of it works with the keyboard; **Keys** below the drawing says how.

What you do not know stays open. An atom without hydrogens stated may have any number, a dotted bond may be of any order, and `*` is any element. If you know which signal an atom belongs to, choose the atom and say so under **This atom is**. That often excludes more than the fragment itself.

An aromatic ring is one with six electrons going around, as in benzene, furan or pyridone. Azulene and its like are not recognised; draw them with bonds of any order.

If you are not sure, switch the fragment off and compare the numbers.

## Engine and limits

LSD uses everything you enter. Surge lists all isomers of a formula and knows no correlations; it shows how large the haystack is. Under [Search](action:conditions.search) you also find time, number of solutions, long-range couplings and rings.

## The LSD input

[The input](action:conditions.input) is written anew after every step. Each line says which entry it comes from. If you change the text yourself, the search takes your text and nothing else, and the app cannot say any more whether a structure fits your entries. One press leads back.
