# Chemistry service: protocol

The service is a child process of the application. It speaks [JSON-RPC 2.0](https://www.jsonrpc.org/specification)
over its standard input and output, one message per line (UTF-8, ended by `\n`). Everything that is not a message goes
to standard error.

## Starting and stopping

`runtime.json` in the runtime's directory names the program and its arguments:

```json
{ "executable": "python/bin/python3.14", "arguments": ["-I", "-B", "-X", "utf8", "-m", "ailsa_desk_chem"] }
```

Pass the arguments unchanged. `-I` shields the service from the user's Python settings and `-B` keeps it from writing
into the installed application. The working directory does not matter.

- `ping` is answered at once. Other calls are accepted at once as well, but wait until the libraries are loaded. The
  notification `$/ready` announces that.
- Calls run one after another in the order of their arrival; `ping` and `$/cancel` overtake them.
- To stop the service, close its standard input. It finishes the calls it has already received and exits with code 0.
  It also exits when it can no longer write to its standard output.
- RDKit works in single steps that cannot be interrupted. They normally take milliseconds, but a hostile structure or
  pattern can make one very long. A client that gets no answer to `ping` should kill the process and start a new one;
  the service keeps no state that could be lost.

Batches (arrays of requests) are not supported. The `id` must be a string or an integer.

## Notifications

| From | Method | Parameters |
|---|---|---|
| service | `$/ready` | `state` (`"ready"` or `"failed"`), `problem` (text or `null`), `seconds` |
| service | `$/progress` | `id` of the call, `stage` (a word), `done`, `total` (or `null`); at most ten per second |
| client | `$/cancel` | `id` of the call; the call then fails with `cancelled`, unless it has just finished |

## Errors

`error.code` and `error.data.kind` are stable; `error.message` is English text for a log or a details view.
`error.data.where` names the parameter at fault, for example `mols[3].atoms[0]`.

| Code | Kind | Meaning |
|---|---|---|
| -32700 | `parse_error` | the line is not JSON |
| -32600 | `invalid_request` | not a JSON-RPC 2.0 request, or its `id` is still in use |
| -32601 | `method_not_found` | |
| -32602 | `invalid_params` | |
| -32603 | `internal_error` | a defect in the service; the traceback is on standard error |
| -32800 | `cancelled` | the client cancelled the call |
| -32010 | `unavailable` | the libraries or models could not be loaded, for example because a file is damaged |
| -32011 | `invalid_structure` | the structure cannot be read, or an atom has an impossible valence |
| -32012 | `invalid_smarts` | |
| -32013 | `invalid_solutions` | not a solution file of LSD |

## Structures

Wherever a method takes a structure (`mol`), one of these forms will do:

```jsonc
{ "smiles": "CCO" }
{ "inchi": "InChI=1S/C2H6O/c1-2-3/h3H,2H2,1H3" }
{ "molblock": "…" }                                          // V2000 or V3000
{ "atoms": [{ "id": 1, "element": "C", "h": 3, "charge": 0 }, …],
  "bonds": [{ "a": 1, "b": 2, "order": 1 }, …] }             // order 1, 2 or 3; charge may be left out
```

With atoms and bonds the hydrogen counts are taken as given and never completed, and there is no stereochemistry. A
description returned by the service can be passed back as it is; the molblock in it then supplies structure and
coordinates, and `atoms` the ids.

A standard InChI leaves open where a mobile hydrogen sits. Amides are drawn as amides; other tautomers can differ from the
structure that the InChI was made from, and so can the places of charges. For 94 % of 57,232 structures of nmrshiftdb2 the
constitution came back unchanged. Prefer SMILES or a molblock where there is a choice.

Atom ids are integers chosen by the client. For SMILES, InChI and molblocks they are the positions of the atoms, counted
from 1. Explicit hydrogen atoms are folded into the counts of their neighbours, except where they show the configuration of
a double bond (`[H]/N=C/C`); the other atoms keep their numbers.
Structures may have up to 999 atoms.

A **description** contains:

| Field | Content |
|---|---|
| `atoms` | per atom `id`, `element`, `h` (attached hydrogens), `charge`, `aromatic`, `symmetry`, `x`, `y`. Atoms with the same `symmetry` are equivalent when stereochemistry is ignored; the value is the id of the first of them. Bonds are about 1.5 long, y points up |
| `bonds` | per bond `a`, `b`, `order` (alternating single and double bonds in aromatic rings), `aromatic`, `wedge` (`"up"`, `"down"` or `null`; the narrow end is at `a`) |
| `smiles`, `formula` | canonical SMILES, molecular formula |
| `inchi`, `inchikey` | standard InChI, or `null` if there is none |
| `molblock` | structure with these coordinates |

## Methods

### `ping`

Returns `service`, `version`, `protocol` (currently 1), `python`, `libraries` (name to version), `state`
(`"loading"`, `"ready"`, `"failed"`) and `problem`.

### `mol.from_smiles` · `mol.from_molblock`

`{ "smiles": "…" }` or `{ "molblock": "…" }` → description. 2D coordinates in the molblock are kept.

### `mol.layout`

`{ "mol": … }` → description with new 2D coordinates.

### `mol.to_sdf`

`{ "records": [{ "mol": …, "name": "…", "fields": { "name": "value" } }] }` → `{ "sdf": "…" }`. `name` and `fields` may be
left out. Line breaks in names and characters that would break the file format are replaced.

### `mol.substructure`

`{ "smarts": "…", "mols": [ … ], "max_matches": 100 }` → `{ "matches": [ … ] }` with, for each structure, a list of
matches, each a list of atom ids in the order of the pattern.

### `lsd.parse_solutions`

`{ "text": "…" }`, the content of the `.sol` file that LSD writes →

```jsonc
{ "solutions": [{ "number": 1, "mol": { "atoms": […], "bonds": […] }, "smiles": "…", "problem": null }],
  "complete": true }
```

Atom ids are LSD's atom numbers. `complete` is `false` when the file has no end mark, that is, when LSD was stopped or is
still running; an unfinished last solution is left out. If RDKit rejects a solution, `smiles` is `null` and `problem`
says why. A file without a solution section is an error: LSD then refused its input and did not search.

### `predict.c13`

`{ "mols": [ … ], "solvent": "CDCl3" }` →

```jsonc
{ "predictions": [[{ "atom": 1, "shift": 18.51, "sigma": 0.21, "interval90": [18.0, 19.02],
                    "usual95": 3.49, "status": "ok" }, …]],
  "solvent": "CDCl3", "model": { "name": "shiftpred", "version": "1.2.0", "tier": "accurate", "sha256": "…" } }
```

One list per structure with an entry per carbon. `solvent` may be left out or `null` when it is unknown; otherwise it is
one of CDCl3, CD3OD, DMSO, C6D6, Acetone, CD3CN, CD2Cl2, Pyr, D2O (common other spellings are accepted). `sigma` is the
model's own scale. `interval90` is the model's interval for 90 % of the measured shifts; in our own check it held 85.5 % of
them. Misses come in groups, so a right structure can well have several: use it as an error bar, not as a warning.
`usual95` is the deviation in ppm that 95 % of the carbons of the same kind stay below in right structures, or `null`
where there are no data; see [below](#usual-deviations). `status` says how well the training data cover the atom's
environment: `ok`, `low_support` or `unknown_environment`.

### `rank.candidates`

```jsonc
{ "candidates": [ … ],                                       // structures
  "observed": [{ "shift": 58.3, "atom": 2, "h": 2 }, …],
  "solvent": "CDCl3",
  "details": 100 }                                           // number of top entries with a table of atoms
```

`atom` is the id of the carbon that the line was assigned to, the same in all candidates, as with LSD solutions. Either
every line has one or none does; without them the lines are assigned to the predicted shifts in the most favourable way.
`h` is the number of attached hydrogens, if known. If it is missing but all candidates agree on it for that atom, their
value is used.

```jsonc
{ "ranking": [{
    "rank": 1,
    "candidate": 4,                // position in "candidates"; the best fitting of several numberings
    "same_structure": [0, 7],      // positions of candidates with the same constitution
    "smiles": "…", "inchikey": "…",
    "log_evidence": -30.97,        // decides the order
    "posterior": 0.89,             // see below
    "mae": 0.14, "max_error": 0.31, "worst_atom": 3, "compared": 13,
    "outside_usual95": 0,          // number of atoms with |error| above their usual95
    "atoms": [{ "atom": 1, "observed": 181.0, "predicted": 181.23, "error": 0.23, "sigma": 1.671,
                "interval90": [176.92, 185.55], "usual95": 5.46, "status": "low_support" }, …] }],
  "rejected": [{ "candidate": 9, "problem": "…" }],
  "usual_mae95": 2.87,             // 95 % of right structures have a smaller mae …
  "usual_outside95": 2,            // … and no more atoms outside than this
  "solvent": "CDCl3", "model": { … } }
```

- `error` is predicted minus observed, in ppm.
- The order follows shiftpred's evidence, which compares the sorted shifts within each hydrogen count. It does **not** use
  the assignment to atoms. `mae`, `max_error` and `atoms` do, so they can disagree with the order, and then deserve a look.
- `posterior` is the probability of a candidate **if one of the candidates is right**. It says nothing about that
  condition; a set of wrong candidates also has a first place. Judge the fit by comparing `mae` with `usual_mae95` and
  `outside_usual95` with `usual_outside95`.
- Candidates without any carbon to compare come last, with `null` instead of numbers.
- Tautomers are separate entries, because their predictions differ, although they can share an InChIKey.

## Usual deviations

`usual95`, `usual_mae95` and `usual_outside95` come from `ailsa_desk_chem/usual.json`: deviations between predicted and
measured shifts of right structures that the model had not seen in training. The file names its source and the number of
cases; `tools/chem-evaluation/usual.py` makes it and prints the numbers below.

| Kind of carbon | `status` | carbons | 90 % below | 95 % below (`usual95`) | 99 % below |
|---|---|---|---|---|---|
| sp3 | `ok` | 3378 | 2.07 ppm | 3.49 ppm | 6.29 ppm |
| sp3 | `low_support` | 4831 | 3.70 ppm | 5.15 ppm | 9.68 ppm |
| sp2, sp | `ok` | 5297 | 1.68 ppm | 2.51 ppm | 4.92 ppm |
| sp2, sp | `low_support` | 6422 | 3.80 ppm | 5.46 ppm | 12.07 ppm |

For `unknown_environment` there were no cases, so `usual95` is `null` and the atom does not count as outside. The mean
deviation depends on the size of the structure:

| Observed carbons | structures | median | 90 % below | 95 % below (`usual_mae95`) | 99 % below |
|---|---|---|---|---|---|
| 1 to 5 | 213 | 0.91 ppm | 3.67 ppm | 5.44 ppm | 8.42 ppm |
| 6 to 9 | 468 | 0.88 ppm | 2.47 ppm | 3.34 ppm | 5.03 ppm |
| 10 and more | 1040 | 0.95 ppm | 2.18 ppm | 2.87 ppm | 4.53 ppm |

How often a candidate exceeds these limits, with limits from one half of the data applied to the other half:

| | `outside_usual95` > 0 | `outside_usual95` > `usual_outside95` | `mae` > `usual_mae95` | one of the last two |
|---|---|---|---|---|
| right structures | 29 % | 4 % | 5 % | 7 % |
| right structures on rank 1 | 23 % | 2 % | 2 % | 3 % |
| wrong structures on rank 1 | 58 to 83 % | 10 to 29 % | 14 to 42 % | 16 to 44 % |
| best wrong structure when the right one is missing | 69 to 85 % | 16 to 35 % | 22 to 46 % | 25 to 49 % |

The lower figure holds if the wrong structure may be numbered as favourably as its hydrogen counts permit, the upper one if
the numbering is fixed. A structure generator lies between the two. The wrong structures are artificial isomers.

- One carbon outside its usual range is normal, even in a right structure. Only `usual_outside95` makes a limit of it.
- **A candidate within all limits is not confirmed.** More than half of the wrong ones are.
- Without atom numbers in `observed`, the limits are nearly useless: the most favourable assignment hides the deviations.
  They were exceeded by 3 % of 1400 right structures from the literature of 2024 and by 4 % of the best wrong ones.
