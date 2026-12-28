# Holding results against known structures

`tools/evaluate/evaluate.py` compares what the application found with a structure that is known. It is for development: it shows
over many cases at once whether a change to picking, proposals or ranking helps.

```sh
uv run --project python python tools/evaluate/evaluate.py keys.json T01=run/T01.ailsadesk T02=run/T02.smi
uv run --project python python tools/evaluate/evaluate.py keys.json --folder run --json report.json
```

`keys.json` holds `{"T01": {"smiles": "..."}}`; further fields are ignored. A result is a project or a list of candidates, best
first: `.json`, `.csv` with a column `smiles`, or one SMILES per line.

```
case           rank  conclusion search            remarks
T01          1 of 6  right      solutions         0 of 45 correlations contradicted
T02            - of 0  none     no_solution       2 atoms with wrong H; 3 of 38 correlations contradicted
```

- **Rank** compares the first block of the standard InChIKey: the constitution, without stereochemistry. Some tautomers are the
  same by that measure. Stereoisomers of one constitution share a rank, an unreadable entry takes one up.
- **Conclusion** is `right` or `wrong` for a proposal. "Undecided", "nothing fits" and "not enough data" are shown as they are:
  they are not wrong answers.
- **Not in the ranking** has several causes, and the remark says which: among the solutions but ranked below those listed, not
  ranked, or not among the solutions at all.
- **Contradicted correlations** explain why the right structure is missing. The atoms of the project are laid onto the right
  structure so that as few used correlations as possible break their reach, and as few atoms as possible have the wrong number
  of hydrogens. With `--json`, each of them is named with the number of bonds it would span.
  - 0 proves that the entries allow the right structure as far as hydrogens and correlations go. Hybridisation, bonds and
    fragments are not looked at.
  - A number above 0 is the fewest found, usually from three different starts. It is not proven to be the least. Errors planted
    in the worked exercises were all found, and beside them one published COSY correlation that would span nine bonds.

The script does not know where keys come from. For the blind test the grading script named in
[BLIND-TEST.md](../BLIND-TEST.md) counts, not this one.
