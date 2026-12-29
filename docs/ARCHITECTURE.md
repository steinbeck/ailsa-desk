# Architecture

How Ailsa-Desk is put together, as the code stands. Why it is like this is in [DECISIONS.md](DECISIONS.md), where it is going in
[PLAN.md](PLAN.md).

## The parts

```
┌──────────────────────────────┐   ┌───────────────────────────┐
│ ui/  interface               │   │ AI run · MCP client       │
│ TypeScript, React            │   │ desk-ai                   │
└──────────────┬───────────────┘   └─────────────┬─────────────┘
               │ frames, JSON                    │ tools
┌──────────────▼─────────────────────────────────▼─────────────┐
│ desk-app    open project, jobs, live search, checks, protocol │
├───────────────────────────────────────────────────────────────┤
│ desk-core   model · commands · transactions · journal · store │
├─────────────┬─────────────┬─────────────┬─────────────────────┤
│ spectro-io  │ spectro-dsp │ case-engine │ desk-render         │
│ readers     │ processing, │ problem,    │ pictures            │
│             │ measuring   │ check       │                     │
└─────────────┴─────────────┴──────┬──────┴─────────────────────┘
                                   │ files, command line, JSON-RPC
                    ┌──────────────▼───────────────┐
                    │ programs of their own:       │
                    │ LSD · Surge · Python (RDKit, │
                    │ shiftpred)                   │
                    └──────────────────────────────┘
```

| Part | Task | Knows nothing about |
|---|---|---|
| `crates/desk-core` | entities, commands, transactions, journal, project file | windows, networks, engines |
| `crates/desk-app` | the program `ailsa-desk-core`: open project, jobs, import, search after each change, checks, methods for the interface | how anything looks |
| `crates/spectro-io` | readers for spectroscopic files, conventions for axes and signs | the rest of the program |
| `crates/spectro-dsp` | transform, phase, baseline, noise, peaks, cross-peaks, multiplets, contours | the rest of the program |
| `crates/case-engine` | the problem to solve, structure generators behind one trait, exact check of every structure, questions about a problem | projects, spectra |
| `crates/desk-render` | SVG and PNG of spectra and structures | projects |
| `crates/desk-ai` | AI services, one way to run an AI, MCP bridge, keys in the store of the system | chemistry |
| `crates/desk-ai-check` | stand-ins for AI services, and tests with them; never shipped | |
| `crates/leash` | a guard that ends the programs we started when we are killed | what the programs do |
| `crates/desk-net` | large downloads that can be interrupted | what is downloaded |
| `crates/lookup` | search for known compounds by their shifts | projects; engines and AI do not know it |
| `python/ailsa_desk_chem` | RDKit and prediction of 13C shifts, a process of its own | projects |
| `ui/` | the page in the window: React, WebGL 2 for contours | files, engines, Python |
| `desktop/` | the window around it: Electron, menu, dialogs, files from outside, packages | anything of the subject |
| `e2e/` | operates the installed app on all three systems | |

The core stays a program of its own: everything of substance runs and is tested without a window. Why the shell is Electron is decision
D-02.

## One way to change a project

```
Command ──► Transaction ──► journal entry on disk ──► state ──► event to the window
   ▲            │
 person,        └── refused: nothing changed, and the reason in words
 AI, test
```

- A **command** (`crates/desk-core/src/command.rs`) is a typed value such as `links.set`. Interface, AI, MCP clients and tests issue
  the same ones. TypeScript types, tool descriptions for the AI and the [reference](dev/commands.md) are generated from this one
  definition.
- It runs in a **transaction** that creates, changes and removes **entities** (atom, peak, correlation, ...) and records each before
  and after.
- The committed transactions form the **journal**. The state is the journal applied from the start. Undo, redo, taking back a single
  earlier step, crash recovery, the live view and "what changed since the AI last looked" all come from it.
- Every entity carries its **origin**: measured, computed, set by a person, judged by an AI, imported.
- `guard.rs` protects people's decisions: an AI's command is refused with the news if it touches something that changed since it
  looked, and changes what a person has set only after that person agreed.

Longer work (searches, predictions, downloads, AI runs) runs beside this. Only start and outcome enter the journal; what an AI does to
the case are commands like any other.

## From signals to structures

1. `spectro-io` lists what a folder, archive or file contains and reads it into a `Dataset` with physical axes. The files go
   unchanged into the project.
2. `spectro-dsp` picks peaks; `desk-app/src/propose.rs` proposes atoms and correlations. Proposals are marked as computed and
   keep the alternatives the data do not exclude.
3. `desk-core/src/problem_of.rs` turns the state into a `Problem`: atoms with allowed hydrogens and hybridisations,
   correlations with allowed numbers of bonds, bonds, rules, fragments.
4. `case-engine/src/search.rs` runs the engine once for each combination of open alternatives that agrees with the formula. LSD gets
   the strongest statement it can express **that is not stronger than the entry**.
5. `case-engine/src/check.rs` compares every structure with the exact problem and removes what violates it, with a count.
6. The chemistry service predicts shifts; `desk-app/src/candidates.rs` ranks.
7. `desk-app/src/checks.rs` says what the result rests on and what speaks against it.

A search ends in one of eight ways: `not_run`, `refused`, `no_solution`, `solutions`, `solution_limit`, `time_limit`, `cancelled`,
`failed`. An incomplete search is never reported as "no solution", and what is left after the check of an incomplete search is
called incomplete, whatever the number.

## Processes

| Process | Started by | Talks through |
|---|---|---|
| window (Electron) | the person | |
| `ailsa-desk-core serve` | the window | standard input and output, [protocol.md](dev/protocol.md) |
| `ailsa-desk-core guard` | the core, first of all | a pipe: which programs run. When it closes, the guard ends them and itself |
| LSD, `outlsd`, Surge | the core, one folder per run | files, command line, exit code |
| chemistry service | the core, at the start, in the background | JSON-RPC on standard input and output, [PROTOCOL.md](../python/PROTOCOL.md) |
| Claude Code | the core, if a person starts an AI run with it | its standard streams and our MCP bridge, [ai.md](dev/ai.md) |
| `ailsa-desk-core mcp` | an MCP client | standard input and output; a local socket to the core |

LSD is under the GPL. It is never linked, translated or copied into this code (decision D-13).

## Trust

In full, with the checks: [security.md](dev/security.md).

- **Files from outside** are data. Readers check every size against the length of the file before they reserve memory, follow no path
  out of the source, and are fuzzed (`fuzz/`). Titles, comments and names in them are never instructions and by default never
  reach an AI.
- **The network** is used after an explicit action only: an AI run, the download of the database of known compounds, updates.
  No telemetry.
- **Keys** are kept in the store of the operating system (`desk-ai/src/secret.rs`), never in projects, settings or logs.
- **AI** gets commands and questions as tools and nothing else: no shell, no files, no web, no database of known compounds.

## Data on disk

| | |
|---|---|
| Project file | one SQLite database, [project-format.md](project-format.md) |
| Working copy | in the app's own folder; the project file is written from it as a whole |
| Settings | one JSON file in the same folder, never with secrets |

## Building and checking

[CONTRIBUTING.md](../CONTRIBUTING.md) has the commands. CI builds LSD, Surge and the Python runtime from pinned sources, hands them to
the tests and runs these on macOS arm64, Windows x64 and Linux x86_64.
