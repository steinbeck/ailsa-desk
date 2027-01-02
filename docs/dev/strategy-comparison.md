# Old and new instructions on the same data

With version 0.1.4 the instructions of the AI (`strategy/`) take over what the AILSA skill knows and they did not
([skill-comparison.md](skill-comparison.md)). Whether they are at least as good as the old ones is measured here. **The rules were fixed on
2027-01-02 before the first run**, in a commit of their own; results are added below and change nothing above.

## Rules

- **Two arms, one program.** The same core, built from the same commit, with the checks that came from the skill in both. The only difference is
  `strategy/solver.md` and `strategy/reviewer.md`: those of 0.1.3 or the new ones. So what is measured is the instructions, not the checks.
- **Cases.** From the development half of the data sets in [proposals.md](proposals.md) (19 cases). The blind sets are not touched, and neither is the half
  kept for testing the proposals. Left out are cases with more than 25 heavy atoms (the limit of the blind test) and cases the proposals
  of the app solve alone, with the right structure on rank 1: there instructions have nothing to show. Of the rest five are drawn by
  `random.Random(20270102).sample(sorted(cases), 5)`.
- **Runs.** One for each case and arm, ten in all and no more. `tools/blindtest/run.py`, 60 minutes at most, model and effort as the app sets them,
  no help from a person, the folders with keys, other cases and other runs locked. Both arms of a case run on the same day.
- **Broken off.** A run that is ended from outside before a conclusion (quota, network, computer) is not a complete run. It is repeated once and
  reported. A run that reaches its 60 minutes is complete and has no conclusion.
- **Graded** by `tools/evaluate/evaluate.py` after all runs, with the first block of the InChIKey of the structure the conclusion names. Each
  run is one of: *right*, *wrong* (another structure is proposed), *open* (undecided, nothing fits, data not enough), *none* (no conclusion).

## The bar

The new instructions stay if **both** hold:

1. at least as many *right* as the old ones, and
2. not more *wrong* than the old ones.

Otherwise the old ones come back, the checks in the core stay, and the result is reported all the same.

Also reported, without a say in it: rank of the right structure, entries that contradict it, minutes, requests, tokens, and what in the records speaks
for or against single sentences of the instructions.

**What this can show.** Five pairs are few. A clear loss would be seen; a small gain or loss would not, and equal numbers do not prove that
the new instructions are better. The same model on the same case can end differently the next time.

## Result, 2027-01-02

**The bar is met, and the new instructions stay.** Both arms solved all five cases, and neither proposed a wrong structure. That says the new ones did no
harm here. It does not say that they are better: with five of five on both sides there was no room to show it.

| | 0.1.3 | new |
|---|---:|---:|
| right | 5 of 5 | 5 of 5 |
| wrong, open, without a conclusion | 0 | 0 |
| used correlations that contradict the right structure | 0 | 0 |
| bonds, rules and fragments entered as conditions, all cases | 20 | 5 |
| structures left when concluding, case by case | 3, 2, 6, 4, 3 | 220, 64, 78, 4, 292 |
| minutes, all cases (the longest) | 20 (8) | 39 (21) |
| requests to the model | 73 | 81 |
| tokens counted towards a limit | 608,000 | 643,000 |

In the order of the columns: D01, D02, D03, T03, T21. All ten conclusions rest on a complete search. No run was broken off or repeated, no question was asked.

**What changed in the way of working.** With the new instructions the AI entered a quarter of the hard conditions, as the skill demands: an oxygen or nitrogen
is not placed on a shift alone. So many more structures are left, and the order by 13C shifts has to carry more. It did in all five cases. In one of them
(T21) the first two candidates were not separated by the shifts; the AI said so, gave the correlation and the one-bond couplings that
decide between them, and named the experiment that would settle it. Whether fewer conditions pay is to be expected where one of them would have been wrong.
None was in these cases.

**The price is time.** 13 of the 19 minutes more went into one case, where the AI started the search with a longer coupling three times for 300 seconds each and it never
finished. The instructions say not to raise the limits again and again; here they were not followed. The use of the model hardly differs.

**Limits of this result.** The cases are published compounds the model may know. Three of the five (D01 to D03) had been run with the instructions of
December before and were right then as well. Both arms had the three cautions that came into the core with this version, so their effect cannot be
told from this: the one about rare bonds and small rings was shown to the AI in four cases of each arm, the one about a missing aromatic ring
once, with the old instructions, and the one about unreached carbons never.

**After the runs** a review of the app led to corrections in the core (an entered formula cannot be changed by an AI, a narrower caution about aromatic
rings, files of other samples). The instructions are those that were measured, version `8b6cbe2782b2`. The commit named in the run logs was
renumbered when the branch was moved; its content is that of `daa66d3e`.
