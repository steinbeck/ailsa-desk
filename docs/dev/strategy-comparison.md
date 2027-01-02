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
