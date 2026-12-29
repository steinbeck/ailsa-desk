# The project file

A project is one file with the ending `.ailsadesk`. It holds everything: the original data files, every step with its reason,
what the engine was given and what it answered. It opens on another computer without the folder the data came from, and with
any SQLite tool without this app.

Format version **2**. Until version 1.0 of the app the format may change; the app reads older files, see
[Versions](#versions-of-the-format).

## Container

An [SQLite 3](https://www.sqlite.org/fileformat2.html) database.

| Header field | Value |
|---|---|
| `application_id` | `0x4144534B` (`ADSK`) |
| `user_version` | version of this format |

An app that finds a higher `user_version` than it knows refuses the file and says why.

The schema is not trusted: triggers and views in a project are never carried out.

## Tables

```sql
CREATE TABLE meta      (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE journal   (step INTEGER PRIMARY KEY, at TEXT NOT NULL, command TEXT NOT NULL, entry TEXT NOT NULL,
                        sha256 TEXT NOT NULL);
CREATE TABLE files     (sha256 TEXT PRIMARY KEY, bytes INTEGER NOT NULL, zstd BLOB NOT NULL) WITHOUT ROWID;
CREATE TABLE artefacts (owner TEXT NOT NULL, name TEXT NOT NULL, media TEXT NOT NULL, zstd BLOB NOT NULL,
                        PRIMARY KEY (owner, name)) WITHOUT ROWID;
CREATE TABLE transcript (run TEXT NOT NULL, line INTEGER NOT NULL, json TEXT NOT NULL,
                         PRIMARY KEY (run, line)) WITHOUT ROWID;
```

| Table | Content |
|---|---|
| `meta` | `app`: name and version of the program that created the file; `upgraded from format 1`: the one that upgraded it |
| `journal` | one row per committed step, numbered from 1 without gaps; `entry` is JSON, `sha256` the SHA-256 of its UTF-8 bytes |
| `files` | the imported files, unchanged, compressed with Zstandard, under their SHA-256; equal content is kept once |
| `artefacts` | what belongs to an entity but not into the journal, compressed with Zstandard |
| `transcript` | what was said in AI runs, one JSON object per line, never with keys, see [ai.md](dev/ai.md) |

### Artefacts

| Owner | Name | Content |
|---|---|---|
| a source (`src1`) | `finds.json` | what the readers found in it |
| | `import.json` | the import report: what was read, what was not, and why |
| a search (`r3`) | `input.json` | input of the engine for each combination of open alternatives, each line with its origin |
| | `candidates.json` | the structures that passed the check, with the numbers of what was removed |

## The journal

The present state is not stored. It is what remains when the changes of all entries are applied in order, from an empty
project on. Undo is an entry of its own that applies the changes of an earlier one backwards.

```json
{
  "step": 31,
  "at": "2026-12-28T13:02:11Z",
  "actor": { "who": "human" },
  "kind": { "kind": "do" },
  "command": { "cmd": "links.set", "args": { "links": ["l17"], "status": "held", "a": null, "b": null, "reach": null } },
  "why": "weak, could span four bonds",
  "text": { "en": "…", "de": "…" },
  "changes": [ { "id": "l17", "before": { "type": "link", … }, "after": { "type": "link", … } } ]
}
```

| Field | Meaning |
|---|---|
| `at` | RFC 3339, UTC |
| `actor` | `who` is `human`, `ai` (with `run` and `model`) or `app` |
| `kind` | `do`, or `undo`, `redo` or `withdraw` with the step they refer to in `of` |
| `command` | the command as given, see [commands.md](dev/commands.md); older projects may contain commands that no longer exist |
| `text` | what happened, for people |
| `changes` | entities before and after; `before` is null if the entity was created, `after` if it was removed |

### Entities

Every entity has a `type` and an `id`. The letters of the id name the kind; numbers are never used twice in a project.

| Id | Type | |
|---|---|---|
| `project` | `project` | title, remarks |
| `sample` | `sample` | formula, charge, solvent, exact mass |
| `src1` | `source` | an imported folder or file with paths, sizes and SHA-256 of its files |
| `s1` | `spectrum` | experiment, axes, versions with their processing, referencing, noise |
| `p1` | `peak` | |
| `i1` | `range` | integral, multiplet |
| `a1` | `atom` | shift, charge; hydrogens, hybridisation and number of bonds, each with the values allowed, basis and origin. No number of bonds (`valence: null`): the usual one, and nobody has said so |
| `l1` | `link` | correlation: atoms on both sides, status, reach |
| `b1`, `n1`, `f1` | `bond`, `rule`, `fragment` | what is required or forbidden |
| `search` | `search` | settings and limits |
| `r1` | `run` | a search with its outcome |
| `k1`, `j1` | `ranking`, `judgement` | |
| `o1`, `v1` | `outcome`, `review` | conclusion, attempt to refute it |
| `t1` | `note` | |
| `ai1`, `c1` | `ai_run`, `consent` | AI runs; agreement to send data |
| `q1` | `lookup` | that somebody searched for known compounds, not what was found |

Exact types: `crates/desk-core/src/model/`, in TypeScript `ui/src/generated/Entity.ts`.

`origin` says where a value comes from: `measured`, `computed` (with routine and settings), `human`, `ai` (with run and model),
`imported`.

## Reading it without the app

```sh
sqlite3 case.ailsadesk "SELECT step, at, json_extract(entry, '$.actor.who'), json_extract(entry, '$.text.en') FROM journal"
```

```python
import json, sqlite3
import zstandard  # pip install zstandard

db = sqlite3.connect("file:case.ailsadesk?mode=ro", uri=True)
state = {}
for (entry,) in db.execute("SELECT entry FROM journal ORDER BY step"):
    for change in json.loads(entry)["changes"]:
        if change["after"] is None:
            state.pop(change["id"])
        else:
            state[change["id"]] = change["after"]

for source in (e for e in state.values() if e["type"] == "source"):
    for file in source["files"]:
        (packed,) = db.execute("SELECT zstd FROM files WHERE sha256 = ?", (file["sha256"],)).fetchone()
        content = zstandard.ZstdDecompressor().stream_reader(packed).read()
        print(file["path"], len(content))
```

Paths inside a project come from whoever made the data. Never join them to a folder without checking them first.

## How the app writes it

The app works on a copy in its own folder, where each step is on disk before the window shows it as done. It writes your file as
a whole, to a temporary name first, when things have been quiet for a moment and at the end. So the file may lie in a synchronised
or network folder. If somebody else changed it in the meantime, both versions are kept.

## Versions of the format

| Version | App | Difference |
|---|---|---|
| 1 | before the first release | no `sha256` in `journal`; `transcript` may be missing |
| 2 | 0.1 | |

**Older files.** The app opens its own copy and upgrades that. Your file stays as it is until there is something new to save; before it is
replaced, it is copied beside itself as `Name (format 1).ailsadesk`. If this copy cannot be made, your file is not replaced.

**What a step did counts, not what its command was called.** The state follows from `changes` alone. A command that is not known, or has
other arguments now, is shown in the record with its text and cannot be undone; everything else works. Fields that are not known are
ignored, and a field added later has a default for older files.

**For developers.** `crates/desk-core/tests/data` holds a project for each version, written by the app of that time. Every later version has
to read all of them with everything in them. A change that older apps cannot read raises `FORMAT` in
`crates/desk-core/src/store.rs`, gets a step in `UPGRADES`, and a new sample.

## Damaged files

A step whose checksum does not match, a gap in the numbers, a file cut short or a page of the database that cannot be read are noticed
when the project is opened. The app then does not open the file itself but looks through its pages one by one, also without the help of
SQLite, and puts a new project together:

- Every step, imported file, artefact and line of a transcript that can be read and matches its checksum is taken over.
- A lost step is replaced by a note of the app. The changes of later steps say what the entities were before; what they show of the lost
  step is restored. The numbers of the other steps stay.
- Entities that stand on something lost, such as a correlation to an atom that is gone, are taken out.
- In a file of format 1, which has no checksums, a step that contradicts the ones before is kept and named, so that it can be checked.

The window and the last step of the record say what was lost. Steps lost at the end of the file leave no trace, so nobody can count them.
The damaged file is never changed or replaced; the new project gets a name of its own.
