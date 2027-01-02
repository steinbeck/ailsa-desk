# Protocol of the core

`ailsa-desk-core serve` is the whole app without its window. The interface, tests and scripts talk to it over standard input
and output. This page describes the frames, the methods and the events. The commands that change a project have a page of their
own, [commands.md](commands.md); the bridge for AI clients is described in [ai.md](ai.md).

The protocol is internal: interface and core of one version belong together, and a method may change with any release. For
automation from outside use the MCP bridge or the project file ([project-format.md](../project-format.md)).

## Starting the core

```
ailsa-desk-core serve [--data DIR] [--resources DIR] [--reference DIR]
ailsa-desk-core mcp   [--data DIR]      bridge between an MCP client and the running app
ailsa-desk-core --version
```

| Option | Variable | Meaning |
|---|---|---|
| `--data` | `AILSA_DESK_DATA` | settings, working copies of projects, diagnostics; without it a folder below the temporary folder |
| `--resources` | `AILSA_DESK_RESOURCES` | what the package brings along: `engines/bin/`, `chem/`, `example/`, `licences.json` |
| `--reference` | `AILSA_DESK_REFERENCE` | where the database of known compounds is kept |
| | `AILSA_DESK_LSD`, `AILSA_DESK_SURGE` | one engine from another place |
| | `AILSA_DESK_CHEM_RUNTIME` | the chemistry runtime from another place |
| | `AILSA_DESK_EXAMPLE`, `AILSA_DESK_LICENCES` | the example, the list of components |

The core ends when its standard input is closed. Whatever was confirmed before is on disk.

## Frames

All numbers are little endian.

| Bytes | Content |
|---|---|
| 4 | length of everything that follows, `u32`; at most 64 MiB towards the core |
| 1 | kind: `0` JSON, `1` JSON with raw data |
| rest, kind 0 | one JSON message in UTF-8 |
| rest, kind 1 | length of the JSON (`u32`), the JSON message, the raw data |

## Messages

```json
{ "id": 7, "method": "run", "params": { "command": { "cmd": "atoms.set", "args": { "atom": "a4", "hydrogens": [1] } }, "why": "positive in DEPT-135" } }
{ "id": 7, "result": { "step": 31, "text": { "en": "…", "de": "…" }, "created": [] } }
{ "id": 8, "error": { "code": "not_found", "text": { "en": "…", "de": "…" } } }
{ "event": "committed", "entry": { … }, "undo": { … }, "redo": null }
```

- The caller chooses the `id`; each request gets one answer, a `result` or an `error`. An error is a refusal with a `code` for
  programs and a text for people in both languages. It never leaves a change half done.
- Methods that change something (`run`, `undo`, `redo`, `withdraw`, `project.…`, `settings.set`, `live.switch`, `example.open`) are
  carried out one after another in the order of their arrival. All others run at the same time, so answers may overtake each
  other.
- The interface acts as the person in front of it. An AI does not use these methods; it gets tools
  ([ai.md](ai.md)).
- Answers with raw data come as frames of kind 1. The JSON then carries the `id` beside its other fields and has no `result`.

## Methods

Types in capitals are in `ui/src/generated/`, written from the Rust types.

### Project

| Method | Parameters | Answer |
|---|---|---|
| `hello` | | version, and whether LSD, Surge and the chemistry service are there |
| `projects` | | `recent` and `unsaved`: lists of `Known` |
| `project.new` | | `Saved` |
| `project.open` | `path` | |
| `project.save` | `protected`, optional | `Saved`; writes the user's file now instead of at the next quiet moment |
| `project.save_as` | `path`, `replace`, `protected`, both optional | `Saved`; the project belongs to the new file from now on |
| `project.save_copy` | `path`, `replace`, `protected`, both optional | |
| `project.resume` | `path` | `Saved`; opens a working copy whose last steps never reached a file |
| `project.forget_unsaved` | `path` | deletes such a working copy |
| `project.forget_recent` | `path` | removes it from the list, not from the disk |
| `project.close` | | |
| `snapshot` | | `Snapshot`: all entities, last step, what undo and redo would do, damage, the running search |
| `example.open` | | like `run` with `data.import` for the supplied example |

A name without the ending `.ailsadesk` gets it. If a file with the final name exists, `save_as` and `save_copy` refuse with the code
`exists`, and if it is write-protected with `protected`; the text is the question for the person. After a yes the same request is sent
again with `replace: true` or `protected: true`. In `Saved`, `protected` says that the automatic saving has stopped at such a file.

### Changing it

| Method | Parameters | Answer |
|---|---|---|
| `run` | `command`: `Command`, `why`: text, optional | `step`, `text`, `created` (ids) |
| `undo`, `redo` | | `step`, `text` |
| `withdraw` | `step` | takes back one earlier step; refused with the reason if later steps built on it |
| `journal` | `after`, `limit` (5000), both optional | list of `Step` |
| `journal.about` | `ids` | numbers of the steps that changed these entities or something that points to them |
| `journal.entry` | `step` | `Entry` with its command and every change, or null |
| `journal.state` | `after`: number of a step, 0 for the beginning | all entities as they were after this step |
| `job.cancel` | `job` | |

### Results

`run` names a search; without it the search that follows every change is meant.

| Method | Parameters | Answer |
|---|---|---|
| `candidates` | `run`, `most` (24, at most 200) | `CandidateList`: structures with predicted shifts and deviations |
| `checks` | `run` | list of `Check`: what the result rests on and what speaks against it. It is about the candidate of the standing conclusion, or else about the first |
| `conclusion.draft` | `key`: name of the candidate (below), `run`: the search it is to rest on, both optional | `Draft` for the command `conclusion.declare`, with the doubts about this candidate |
| `conclusion.changed` | none | step of the standing conclusion if entries it was drawn from have changed since, otherwise `null` |
| `what_if` | `links`: ids | `WhatIf`: structures left for each reading of these correlations |
| `blame` | | `Blame`: which entries exclude every solution |
| `rounds` | | `Round[]`, oldest first: each search with what changed since the one before, how many structures dropped out or are new, and whether its entries are those of now |
| `stability` | | `Stability`: the result with none, one and two long-range couplings, whether the first candidate stays first, and the correlations with a reach of their own, which have no part in it |
| `stability.start` | | makes the searches that are missing for it, as a job of the kind `stability` |
| `compare` | `shown`: two or more `Candidate`s as drawn | `Compared`: correlations with a different number of bonds in them, those that separate them first, and the bonds not all of them have |
| `shared` | | `Shared` or null: what all candidates of the present entries have in common, and the correlations that would divide them |
| `idea` | `text`: SMILES or InChI, or `mol`: atoms and bonds | `Idea`: whether this structure satisfies the entries, its place among the candidates, what excludes it, its deviation from the shifts |
| `live.switch` | `on` | switches the search after each change on or off |
| `live.once` | | searches once although it is switched off |

A candidate is named by its `key`, a space and its `smiles`: tautomers can share an InChIKey. The `key` alone will do as long as only one
candidate has it. While a search is running, `live` and the events of its job tell the seconds used and allowed.

### Proposals

| Method | Parameters | Answer |
|---|---|---|
| `signals.outside` | | `Outside` or null: 13C signals that probably do not belong to the substance, with the reason. Changes nothing; `peaks.set_role` sets them aside |
| `atoms.insight` | | evidence and weights behind `atoms.propose`, for developers; its form may change |

### Conditions of the search

| Method | Parameters | Answer |
|---|---|---|
| `search.settings` | | `SearchSettings` in force, also those nobody has changed |
| `engines` | | list of `EngineInfo`: what each engine can use and what it would leave aside now |
| `isomers` | | `Isomers`: how many the formula has, counted by Surge |
| `conditions.list` | | list of `Named`: bonds, rules, fragments and settings by name, without a search |
| `conditions` | | `Conditions`: what would be left without each of them; one search for each |
| `conditions.try` | `command`: `Command` | `Effect`: what would be left after a command, without carrying it out |
| `engine.input` | `combination`, from 0, optional | `EngineInput`: what the engine is given, with the origin of each line |
| `lsd.check` | `text` | `InputByHand`: why an LSD input written by hand cannot be used, and which places outside its folder it opens |
| `fragments.blocks` | | list of `Block`: building blocks of the app and the skeletons that come with LSD |
| `fragments.block` | `key` | `Sketch`: one of them with coordinates |
| `fragments.read` | `text` | `Sketch` from SMILES with the part of SMARTS a fragment can hold |
| `fragments.arrange` | `atoms`, `bonds` | the atoms with new coordinates |
| `lsd.save` | `path`, `text`, `combination` | writes an LSD input with the files it names beside it; other files are never replaced |

### Spectra

| Method | Parameters | Answer |
|---|---|---|
| `spectrum.data` | `spectrum`, `after`: a step, optional | raw data: axes in the JSON, points as 32-bit floating-point numbers |
| `spectrum.preview` | `spectrum`, `recipe`: `Recipe`, `want` | raw data: result of settings that are only being tried out |
| `spectrum.suggest` | `spectrum`, `recipe`, optional | `Suggestion`: usual settings; with a recipe only its phases are determined anew |
| `spectrum.scans` | `spectrum`, `after`, optional | `Scans`: the single spectra of a mass spectrometry run; empty for files with one spectrum |
| `spectra.words` | `after`, optional | list of `SpectrumWords`: for each spectrum what it was recognised by and what the reader remarks, in both languages; `serious` remarks belong at the spectrum itself |
| `spectrum.resolution` | `spectrum`, `after`, optional | `Resolved`: resolution as measured, not as stored |
| `peaks.preview` | `spectrum`, `min_snr`, `region`, optional | what `peaks.pick` would find |
| `reference.signals` | `nucleus` | list of `KnownSignal`: shifts of solvents and standards |
| `picture` | `wish`: `PictureWish`, `format`: `png` or `svg` | raw data: the picture; size and a description in the JSON |
| `report` | none | `Report`: claims with what they rest on, checks, rival, assignment, correlations, searches, programs |
| `report.html` | `language`, `paper`: `a4` or `letter` | `html`: the report as one document without script and addresses, to be printed or saved |
| `engine.record` | `run` (none: the present entries) | `EngineRecord`: what the engine was given, line by line with the entity each line was written for, and how it ended |
| `journal_text` | `style`, `positions` | `JournalText`: text for the supporting information, and what does not add up |
| `export` | `export`: `Export`, `path` | writes a file; the ending of the name chooses the format. `Text` if the file could not hold everything, otherwise null |
| `project.save_clean` | `path` | `Cleaned`: writes a copy without AI transcripts and names from the files; what may still name something |
| `formula.offers` | | `FormulaOffer[]`: molecular formulas that files state, other than the one entered, and that nobody has answered yet. The one all files agree on is not among them: the import takes it. As long as the list is not empty, `ai.start` and `ai.resume` refuse with `formula_open` |
| `import.report` | `source` | `ImportReport`: what was found in an imported folder, what could not be read and why, and files opened together with it that failed |
| `record.structure` | | `FromFile` or null: the structure of the NMReDATA record the project began with, with the assignment of the project |

### Formula and other spectra

| Method | Parameters | Answer |
|---|---|---|
| `formula.ions` | | the usual ions, `[M+H]+` and others |
| `formula.suggest` | `mz`, `ion`, `tolerance_ppm`; `elements`, `most` (200), optional | formulas that fit the mass, with deviation and remarks; formulas left out are counted |
| `hints` | `after`, optional | marked peaks of mass, infrared and UV spectra (not Raman) with what they may mean; the search does not use them |

### AI

How a run works is in [ai.md](ai.md). One run at a time; its state is an entity of the project (`ai1`).

| Method | Parameters | Answer |
|---|---|---|
| `ai.services` | | list of `AiOffer`: the connections in the order we recommend, with what each takes and costs, and the limits a run starts with |
| `ai.needs` | `service`; `model`, optional | what would be sent and to whom, in words, and whether the person has agreed for this project, in this app on this computer; `elsewhere` if only somebody else has; `adds` what a program on the way adds by itself; `here` if the model runs on this computer and nobody has to agree |
| `ai.start` | `service`, `model`, `effort`, `message`, `limits`, `language`, all optional | `run` |
| `ai.review` | `conclusion`, `service`, `model`, `effort`, `limits`, `language`, all optional | `run`; a second AI tries to refute the conclusion that stands |
| `ai.resume` | `run`; `message`, `service`, `model`, `effort`, `limits`, optional | `run`; goes on with one that stopped for whatever reason. After a limit (`limit`) it needs a higher one |
| `ai.going` | | runs that are going on, with state and use, for a window that was just opened |
| `ai.transcript` | `run`, `after`: number of a line | what was said since; `after_step` is the last step of the record at that moment |
| `ai.call` | `run`; `call`: name of a call from the events or the transcript, or `step`: number of a step | `Called`: what the AI asked for and what it was told, word by word; null if there is none |
| `ai.instructions` | `run`, or `role`: `solver` (usual) or `reviewer`; `language` | `Instructions`: those a run was given, or those a new one would get, with the version that the run records |
| `ai.pause`, `ai.go_on` | | holds the next step, lets it happen |
| `ai.take_over` | | the person goes on by hand |
| `ai.hand_back` | `note`, optional | the AI goes on and is told what changed |
| `ai.say` | `text` | answer to a question, or a message in between |
| `ai.decide` | `agree`, `remark`, optional | whether the AI may change what a person decided |
| `ai.limits` | `usd`, `tokens`, both optional | new limits for the run |
| `ai.stop` | | |
| `ai.check` | `service` | `Checked`: whether a connection works, in words, and its models; nothing of a project is sent |
| `ai.try` | `service`, `model` | `Tried`: whether the model calls tools and sees pictures; two very small requests |
| `ai.service.set` | `service`: `Service`, `id`, none for a new one | `Kept`: its `id` and the settings |
| `ai.service.remove` | `service` | the settings; its key is removed as well |
| `ai.key.set` | `service`, `key` | the settings; the key goes into the key store of the system and is never given out |
| `ai.key.remove` | `service` | the settings |
| `ai.visitors` | | programs from outside that have knocked, `needs` while one waits for an answer; the answer yes is `consent.give` |
| `ai.visitor.decline` | `name` | the answer no, for this project |
| `ai.outside` | | how to make the tools known to other programs |

### Known compounds

Open to people only, see [lookup.md](lookup.md).

| Method | Parameters | Answer |
|---|---|---|
| `lookup.status` | | `LookupStatus` |
| `lookup.download` | `agreed`: true | `LookupStatus`; continues where it stopped |
| `lookup.pause` | | `LookupStatus` |
| `lookup.use_file` | `path` | `LookupStatus`; a database that is already on this computer |
| `lookup.remove` | | `LookupStatus` |
| `lookup.read` | `text` | `LookupReading`: signals found in typed text |
| `lookup.suggest` | | `LookupSuggestion` from the open project, or nothing |
| `lookup.search` | `LookupAsked` | `LookupAnswer` |
| `lookup.drawings` | `compounds` | list of `LookupDrawing` |

### App

| Method | Parameters | Answer |
|---|---|---|
| `settings.get` | | `Settings` |
| `settings.set` | the fields to change (JSON merge patch) | `Settings`; unknown fields are refused |
| `about.licences` | | components with licences, or nothing during development |
| `diagnostics.report` | `window`: names and values, optional | text of the report |
| `diagnostics.note` | `text` | notes an error of the interface for the report |

## Events

An event is a message without `id`. The interface keeps its copy of the project up to date with them; it never asks again.

| Event | When |
|---|---|
| `committed` | a step was carried out, by whomever; holds the journal entry with each entity before and after |
| `project_changed` | another project is open, or none; ask for `snapshot` |
| `saved` | whether the user's file contains everything done so far |
| `live` | news of the search that follows every change |
| `job` | progress and end of longer work; `running`, `finished`, `cancelled` or `failed` |
| `ai` | what happens in an AI run: words, steps, use, questions |
| `visitor` | a program from outside waits for an answer, or has got one |
| `chem_ready` | the chemistry service has started or ended |
| `lookup` | news of the database of known compounds |

## Trying it out

`ui/dev/bridge.mjs` puts a WebSocket in front of the core for a browser during development ([interface.md](interface.md)). The
frames are the same without the leading length. `crates/desk-app/src/wire.rs` holds the reading and writing of frames,
`crates/desk-app/src/rpc.rs` the methods. `tools/docs.py` checks in CI that this page names all methods and events.
