# How LSD 3.5.3 and outlsd behave

What the application has to know when it runs LSD, measured with the programs that `engines.yml` builds. Statements
marked with a check mark are asserted on macOS arm64, Windows x64 and Linux x86_64 by `tests/engines/check_engines.py`; if one
changes, the build fails. The rest was measured once and says where. The command language itself is described in the
[LSD manual](https://nuzillard.github.io/LSD/MANUAL_ENG.html); this page lists what is not there or differs from it.

## In short

- One folder per run. Write the input there, start `lsd input.lsd` with that folder as working directory, stdin closed.
- End every input with `EXIT`. Without it a `LIST` in the last line makes LSD run forever.
- Remove `#` from comments. LSD does not mind, `outlsd` then rejects the solutions.
- Write UTF-8 without a byte order mark. LF or CRLF, both work.
- Follow progress with `solncounter`, stop with an empty file `stoplsd`, kill only if that fails.
- Decide how the run ended from the closing line on stderr. The exit code cannot tell "stopped with solutions" from "no solution".
- To see whether a limit cut something off, ask for one solution more than wanted.
- Take only SMILES (`outlsd 5`) or the plain connection table (`outlsd 10`) from `outlsd`. Its coordinates are slow and
  differ between systems.

## Starting LSD

| Call | Effect |
|---|---|
| `lsd input.lsd` ✓ | writes `input.sol` next to the input and `solncounter` into the working directory |
| `lsd /absolute/path/input.lsd` ✓ | the same: `.sol` next to the input, `solncounter` in the working directory |
| `lsd < input.lsd` ✓ | solutions go to stdout, mixed with the summary; no `.sol` file |
| `lsd`, `lsd --version` | no version switch. The first line of stderr is always `LSD-3.5.3`; the exit code is -1 |

- The name of the solution file is the input name with `.lsd` replaced by `.sol`. Any other extension stays:
  `x.txt` gives `x.txt.sol`. An existing file is overwritten.
- Two runs in the same working directory overwrite each other's `solncounter` and both react to the same `stoplsd`.
- File names may contain spaces and any Unicode letters, in the command line and inside the input (`DEFF`, `COUF`, `STOF`) ✓.
  On Windows this needs Windows 10 1903 or later: our build declares UTF-8 as its code page. `DEFF` accepts forward
  slashes and backslashes there.
- Paths of more than 300 characters work. On Windows that was measured on the build machine, where long paths are switched
  on; by default Windows stops at 260 characters. Keep run folders short.
- LSD and `outlsd` are console programs. A Windows application with a window of its own has to start them with
  `CREATE_NO_WINDOW`, or a console window flashes up (general Windows behaviour, not measured here).
- If the solution file cannot be created, LSD prints `Cannot create file: ...` and returns -1. If `solncounter` cannot be
  written, it carries on silently.

## Where the output goes

| Stream or file | Content |
|---|---|
| stdout | summary of the input (formula, atoms, bonds, unsaturation, mass), **error messages**, output of `VERB` and `HIST` |
| stderr | four lines of banner, `Reading fragment file: ...`, then the **closing line** |
| `<name>.sol` | `# From file: <input as given>.`, a copy of the input, a line `#`, then `OUTLSD` and the solutions, at the end `0` |
| `solncounter` | one number and a line feed |

All of it has LF line ends on all systems ✓ (our Windows build switches the C library to binary mode).

## How a run ends

| What happened | Exit code | Closing line on stderr |
|---|---|---|
| finished, solutions found ✓ | 1 | `1 solution found.` or `N solutions found.` |
| finished, nothing found ✓ | 0 | `No solution found.`, then six lines of advice and `Max stack level : N` |
| `MAXS` reached ✓ | 0 | `Aborted by user (too many solutions) after N solutions.` |
| `MAXT` reached ✓ | 0 | `Aborted by user (time limit) after N solutions.` |
| stop file ✓ | 0 | `Aborted by user (STOP file detected) after N solutions.` |
| stop file already there at the start ✓ | 0 | `Please remove the stoplsd file.` |
| error in the input ✓ | -1 | none; the message is on stdout |
| input file missing ✓ | -1 | none; stdout says `Cannot open file: <name>` |

- The exit code -1 is 255 on macOS and Linux and 4294967295 (`0xFFFFFFFF`) on Windows ✓.
- N is singular for 0 and 1: `after 0 solution.`, `1 solution found.`
- `MAXS n` with exactly n solutions also ends with "Aborted ... after n solutions" and exit code 0. Only `MAXS n+1` shows
  that the list is complete ✓ (43 solutions: `MAXS 43` "Aborted", `MAXS 44` "43 solutions found.").
- `MAXT n` counts whole seconds of the wall clock, so a run lasts between n-1 and n seconds. It does not cover reading
  the input.
- The solutions come in the same order every time and on every system ✓. A run cut off by a limit contains the first part
  of the full list ✓.
- After an abort with no solution the file ends with `#` and `0`, without `OUTLSD`.

## Errors in the input

stdout starts with two lines, followed by a list of the commands read so far in LSD's internal form:

```
error 102 - 2 commands read
Unknown command name: FORM
```

The number in the first line is the number of commands read, not a line number; comments and blank lines do not count.
Examples, all checked ✓:

| Error | Cause | Second line |
|---|---|---|
| 100 | byte order mark, lower-case command | `Bad first character in command name.` |
| 102 | unknown command | `Unknown command name: FORM` |
| 112 | list number above 19 (the manual says 20) | `List index 20 is too high.` |
| 117 | more than 300 commands | `The number of commands is limited to 300.` |
| 199 | no atoms | `Try again, but this time with a molecule!` |
| 211 | atom number above 99 (the manual says 100) | `The atom indexes are limited to 99 (is 100).` |
| 391 | the atoms cannot be bonded completely | `Odd total sum of valences (is 9).` |
| 401 | fragment file missing | `Cannot open file none that defines fragment F1.` |
| 420 | a given bond closes off a fragment | `Attempting to bind atoms 1 and 3 leads to non-connected solutions.` |

After an error the `.sol` file exists and holds only the copy of the input ✓. `solncounter` is not created if the error was found
while reading; a check that comes later (391) leaves it with `0` ✓. An old `solncounter` stays: delete both files before a run.

## Traps in the input

- **`LIST` in the last line without `EXIT`**: LSD loops at full load, before any time limit applies ✓. The
  upstream build does the same.
- **A fragment without `LINK`**, that is a single sub-atom, matches every structure, even if the element does not occur ✓.
  Forbidding "one chlorine atom" this way forbids everything. A fragment needs at least two linked sub-atoms.
- **`#` in a comment**: LSD solves, `outlsd` answers `This is not a file for OUTLSD.` ✓, because it takes the first `#` for the
  end of the copied input.
- **4J correlations** without `ELIM` give no solution; with `ELIM 1 4` the right structure appears ✓.
- **`ELIM` never touches a COSY correlation without a range.** LSD turns it into a bond while reading. To let one be longer,
  write the range (`COSY 8 14 3 4`); up to four bonds that works without `ELIM`, beyond that it needs one.
- **`ELIM n` counts pairs of atoms**, not correlations: `HMBC 9 12` and `HMBC 12 9` use up one exception together. A
  correlation written with a range is not eliminated. So one single correlation can be allowed to be longer, exactly: write
  `2 3` behind all other HMBC correlations, `2 4` behind this one, and `ELIM 1 4`.
- **Correlations of the same two atoms are combined**: the length has to satisfy all of them. If none can (`HMBC 2 3 3 3` and
  `COSY 2 3`), LSD stops with error 258, which means "no solution".
- **An atom that correlates with itself** is error 241, also as one of several in parentheses.
- **An empty list** (`CH2 L1` without any CH2) is error 261.
- **An element symbol in a fragment** covers atoms of the usual valence only: phosphorus(V) needs `P5`.
- **`ELIM` needs a length of 0 or at least 4**, otherwise error 380.
- **A bond stated twice** is error 282. The same bond from `BOND` and `COSY` is fine.
- **Contradictions found while reading** come as errors, although the input is well formed and simply has no solution: 283 (an
  atom would need more neighbours than it has room for), 390 (odd number of sp2 atoms), 391 (odd sum of valences), 392 (too
  few bonds to connect all atoms), 420 (a bond closes a part off).
- **Few constraints can take longer than many.** For C14H18O2 with all atoms decided, a full set of correlations takes 10 to
  20 ms. Without any correlation the *first* solution took 35 s in one case and more than 60 s in another.
- **`SKEL`** looks for the skeleton library in the folder `Filters` of the working directory and stops with error 430 if it is not
  there. Give the location first: `PATH "/absolute/path/share/lsd/Filters"` ✓.
- **`PART 1`** writes incomplete structures. `outlsd 5` refuses them.
- Duplicates are removed by InChI (`DUPL 2`, the default). In all test cases the solutions are distinct as canonical SMILES, too;
  alternating double bonds of a benzene ring are not counted twice. In a cyclobutadiene both ways to place them come out; the
  app takes them as one candidate (`Structure::identity`).

## Symmetric molecules: a known gap

LSD has no statement for "these atoms are equivalent". The app hands it what follows from the symmetry for single correlations
and checks the symmetry itself on the finished structures. For very symmetric molecules LSD therefore lists far more than is
kept and reaches the limit first. Measured with adamantane, C10H16, its two signals given as 4 equivalent CH and 6 equivalent CH2,
with the HMBC and COSY correlations between them:

| Limit | From LSD | Kept after the check | Time |
|---|---|---|---|
| 3000 (search after each change) | 3001 | 0 | 0.2 s |
| 20000 (search in the record, default) | 20001 | 0 | 0.9 s |
| 200000 | 200001 | 1 | 16 s |

The outcome is `SolutionLimit`, never "no solution": nothing wrong is said, but nothing is found either. Few signals for many atoms
are the sign. What helps today is to state part of the skeleton as bonds or as a fragment. A remedy would be to leave out
numberings that differ only by exchanging equivalent atoms before LSD writes them.

## Following a run

- `solncounter` starts at `0` as soon as the input is read ✓ and only grows ✓. LSD rewrites it about ten times a second
  (8 to 17 different values per second measured), not for every solution, so it lags behind the solution file. At the end of a run
  that was not killed it is exact ✓.
- LSD truncates the file and writes it again. A reader now and then finds it empty (about once in 3000 reads); keep the last
  value then. Reading it while LSD writes caused no sharing error on Windows (2261 reads).
- The solution file is written in blocks. While LSD runs, it ends in the middle of a record.
- Speed and size: 7000 to 13000 solutions per second for 20 heavy atoms, about 830 bytes per solution. 100000 solutions make a
  file of 83 MB and need 57 MB of memory (macOS), because LSD keeps an entry for every structure to recognise duplicates.

## Stopping a run

1. **Stop file.** Create `stoplsd` in the working directory, or the file named by `STOF`. LSD ended within 0.12 s in all measurements, also
   when it finds nothing, and every solution counted is in the file ✓. LSD leaves the stop file behind ✓, and the next run in the
   folder refuses to start ✓: delete it.
2. **Kill** (`SIGKILL`, `TerminateProcess`). The last block is lost. `outlsd` converts every complete structure in the file
   and ignores the rest ✓, exit code 0.
3. **Not `SIGINT`.** LSD handles it like the stop file, but in 5 to 20 % of the attempts it was ignored and LSD ran on, with the
   upstream build as well. `SIGTERM` ends the process like a kill.

## outlsd

`outlsd <mode> < name.sol`. It reads stdin and writes stdout, messages included; stderr stays empty.

| Mode | Output | Time per solution (20 heavy atoms) |
|---|---|---|
| 1 | list of bonds |  |
| 5 | SMILES, one per line, in the order of the solutions, not canonical ✓ | 0.01 to 0.04 ms |
| 6 | 2D coordinates, LSD's own format | 0.3 to 0.7 ms |
| 7 | SDF, 2D coordinates | 0.3 to 0.7 ms |
| 8 | SDF, 3D coordinates without hydrogen atoms | 0.8 to 2.2 ms |
| 9 | SDF, 3D coordinates with hydrogen atoms | 0.8 to 2.2 ms |
| 10 | SDF, all coordinates zero | 0.02 to 0.06 ms |

- Modes 1, 5 and 10 give the same bytes on all systems. Modes 6 to 9 give a different drawing on each system: for the same 90
  structures, atoms of the macOS and the Linux output lie up to 8 units apart. The program draws random numbers from
  the C library, which differ.
- Exit code 0 on success, 1 with a usage text for an unknown mode ✓. Modes 2, 3 and 4 print that the format is obsolete and
  return 0.
- No solutions, an error in the run, or a `#` in a comment: `outlsd: This is not a file for OUTLSD.` on **stdout**, exit code 1 ✓.
  Look at the exit code before reading lines as SMILES.
- A file that ends in the middle of a record is no error: complete structures come out, exit code 0 ✓.

## Surge

- `surge -S <formula>` writes one SMILES per line to stdout, `surge -u <formula>` only counts. The summary goes to stderr; the last of
  the three numbers in `>Z generated 24901 -> 136509 -> 452458 in 0.06 sec` is the number of isomers.
- For the same atom types and no correlations LSD and Surge give the same structures ✓ (C8H14O: 52 of 8796 isomers).
