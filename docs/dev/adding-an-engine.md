# Adding a structure generator

Ailsa-Desk runs structure generators ("engines") behind one trait, `case_engine::engine::Engine`. Two are built in: LSD
(`crates/case-engine/src/lsd/`), which uses correlations and knows which atom is which, and Surge
(`crates/case-engine/src/surge.rs`), which knows the molecular formula only. This page describes what a third one has to do.

A complete engine of about 100 lines, written for the tests and without an external program, is `Naive` in
`crates/case-engine/tests/common/mod.rs`. It is a good starting point.

## The contract

An engine gets a `Problem` and lists structures.

1. **It must list every structure that satisfies what it uses of the problem.** If it cannot (limit, clock, crash), it has
   to say so. A missing structure is the one error the app cannot detect.
2. **It may list too many.** The app checks every structure against the whole problem and removes what violates it, visibly.
   So when an engine cannot express a statement, give it a weaker one, never a stronger one.
3. **It lists each assignment separately** if it knows the atoms: the same constitution with two signals exchanged is two
   structures. Different places of double bonds in the same skeleton may be listed once or several times; the app takes
   them as one candidate.

Equivalent atoms (`AtomSpec::class`) are the statement neither built-in engine can use: LSD lists every numbering and the app
sorts them out afterwards, so very symmetric molecules such as adamantane run into the solution limit (see
[lsd-behaviour.md](lsd-behaviour.md#symmetric-molecules-a-known-gap)). An engine that uses the classes while it generates would
close that gap.

Rule 2 is easy to break without noticing. LSD turns a COSY correlation into a bond while reading, before its tolerance for
long couplings applies. Passing the tolerance on as it stood was therefore a stronger statement for COSY, and structures were
lost until a comparison with `Naive` showed it. Do that comparison (see "Tests").

## The trait

```rust
pub trait Engine: Sync {
    fn name(&self) -> &'static str;
    fn abilities(&self) -> Abilities;
    fn unavailable(&self) -> Option<String>;
    fn input(&self, problem: &Problem, assignment: &Assignment, max_solutions: u32) -> Result<Input, Unable>;
    fn run(&self, task: &Task<'_>, take: &mut dyn FnMut(Structure)) -> End;
    // Optional; the default says that nothing can be split.
    fn split(&self, problem: &Problem, assignment: &Assignment) -> Option<Vec<Problem>>;
}
```

| Function | What it has to do |
|---|---|
| `abilities` | `uses`: the parts of a problem it can use, at least in a weaker form. Everything else appears in `SearchResult::unused`, with a note whether the check of the app covers it. `assigns_atoms`: node `i` of a structure is atom `i` of the problem. |
| `unavailable` | A reason if it cannot run here, usually because the program is missing. The search then ends as `not_run`. |
| `input` | What the engine will be given, as lines for people to read: an input file, a command line. Each line names the statement it came from. `weakened` lists the ids of statements passed on in a weaker form or not at all. `Unable` says why the engine cannot work on this problem: too many atoms, an element it does not know, charges. Use the variant that fits, not `Other`: the app turns each into a sentence for a chemist (`desk-app/src/reasons.rs`). If all combinations are refused, the search ends as `refused`; if only some are, they count as not searched, never as "nothing fits". |
| `run` | Runs once and hands each structure to `take`. |
| `split` | If the engine gets a weaker statement than the problem makes, the problems with stronger statements that make up the whole: a proton on atom 9 *or* 10 becomes one with 9 and one with 10. A part may still contain a weaker statement and is then split again. The search gives the whole two seconds; if that is not enough, it runs the parts side by side and shares the time out among them until all are done. Every solution has to be a solution of one of them, and theirs have to be solutions of the problem. |
| `blamed` | Optional. The entries an explanation of a contradiction is about, as a guess. The search tells the engine these alone; only if they still contradict each other, and none of them can be left out, does the person read their names. |

### Atoms, hydrogens, open alternatives

Hydrogen counts, hybridisations and the numbers of bonds of S, N and P may be open in a problem. For an engine with `assigns_atoms`, the
search calls `input` and `run` once for each combination that agrees with formula and valences; `assignment` holds the values, and
`AtomSpec::valence` the number of bonds, so the engine never sees an open question. An engine without `assigns_atoms` is run once for each
way to read the numbers of bonds, with an empty `assignment`; its structures are compared with the problem by kinds of atoms (as many
CH3, CH2 ... as required). A number of bonds other than the usual one stands for a group (`formula::group`); an engine that cannot say
where double bonds lead lists more, and the check removes the rest. Links, bonds and rules name atoms and cannot be checked then.
They are reported as unused and unchecked, and the functions in `insight` refuse such an engine.

### Ending

`End` has no value for "probably done". Choose the first that is true:

| Value | When |
|---|---|
| `Refused(text)` | The program did not accept the input. |
| `Contradiction(text)` | It accepted it and found that nothing can satisfy it. Counts as a complete search without solution. |
| `Cancelled`, `TimeLimit` | `task.cancel` was set, or `task.deadline` passed. Return within about a second and leave no process behind. Start the program with `process::start`: then it also ends if the core is killed. |
| `SolutionLimit` | There are, or may be, more than `task.max_solutions`. |
| `Failed(text)` | It crashed, or the output breaks off or cannot be read. |
| `Complete` | None of these, and there is evidence for it: a closing line, a count that matches. An empty output is no evidence. |

Structures handed over before a premature end are kept and shown as incomplete.

### Rules for external programs

- One folder per run is given in `task.folder`; it exists, is empty and is removed later. Write nowhere else.
- Start programs with `process::start`: no shell, no window on Windows, standard input closed. Read standard output **and**
  standard error, in threads of their own (`process::collect`), or a full pipe stops the program.
- Paths may contain spaces and any letters.
- Set `task.found` now and then, so that people see progress.
- Do not link or copy code under a licence the app cannot carry. A separate program called through files is fine; its licence
  text and, where required, its source go into the package (`third_party/`).

## Tests

Copy the pattern of `crates/case-engine/tests/surge.rs`:

1. **Same answer as an engine that tries everything.** Small molecules (six or seven heavy atoms), the same problem for the
   new engine, for `Naive` and for LSD; the candidates must be equal, and with assigned atoms every single assignment.
   Vary one part of the problem at a time, then all at random: each kind of link with and without a reach of its own, the
   general tolerance, bonds, rules, fragments, forbidden rings, equivalent atoms, open hydrogen counts. See
   `lsd_and_trying_everything_agree_on_random_problems` in `tests/insight.rs`.
2. **Known structures.** Run the problems of `tests/engines/known/` as `tests/known.rs` does for LSD. This found errors that small
   random problems did not, such as elements with an unusual valence.
3. **Published numbers**, where they exist.
4. **Every ending**: solution limit, clock, cancellation, refused input, missing program, output that breaks off.

The path of the program comes from a variable (`AILSA_DESK_LSD`, `AILSA_DESK_SURGE`). Without it a test says that it was
skipped; `AILSA_DESK_REQUIRE_ENGINES` turns that into a failure.

```sh
AILSA_DESK_LSD=/path/to/lsd AILSA_DESK_SURGE=/path/to/surge cargo test -p case-engine
```

## Connecting it to the app

Call `search::search_with(&engine, ...)` instead of `search::search`, which is LSD. In the app itself the engine is chosen by name
in the search settings; `crates/desk-app/src/engines.rs` holds names, versions and places of the programs, and the window with the
conditions of the search (`ui/src/conditions/SearchPage.tsx`) shows for each engine what it would leave aside. Questions about
single entries (`insight`, "what does this condition carry?") are always answered by LSD, because they need named atoms.
