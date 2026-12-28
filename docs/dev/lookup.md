# Known compounds

The search for known compounds (dereplication) answers one question: *has somebody described a compound with these ¹³C
signals?* It stands beside elucidation and is kept apart from it.

| Part | What it does |
|---|---|
| `crates/desk-net` | large downloads: in pieces, resumable, checksum; proxy and certificates of the system. Knows nothing about databases |
| `crates/lookup` | reads the database, compares, reads typed lists of signals. Knows nothing about projects |
| `crates/desk-app/src/lookup/` | gets and removes the database (`install.rs`); the search, its note in the project, refusal of an AI (`ask.rs`) |
| `ui/src/lookup/`, `ui/src/i18n/texts.lookup.ts` | the window. It is opened by the action `lookup.open` in the menu "Tools" |

## Apart from elucidation

- The search is **no command** (`desk_core::command::Command`) and no query, so it is in no tool list. `lookup::search` takes the
  actor and refuses everybody but a person. When an AI run or a program from outside calls a tool that does not exist, the tool host
  tells the app (`Tools::unknown`); `lookup::asked_by_ai` recognises attempts to look something up by the name, records them and
  answers with the refusal.
- Only `desk-app` depends on `crates/lookup`; a test watches over it. Engines, model and `desk-ai` cannot call it.
- With a project open, each search leaves an entity `Lookup`: who, how many signals, formula, tolerance, database, and the
  conclusion that stood at that moment. `Lookup::came_before(conclusion)` tells a report whether whoever drew the conclusion could
  know the answer. It is a fact and outside undo. If it cannot be written, there is no answer.
- **What was found is not written down**, neither in the entity nor in the record, because AI runs read both.
- The app knows only of searches made while the project was open. A search without a project, in another program or on the web
  leaves no trace, and the report must not claim otherwise.

## The comparison

Ported from `ailsa/dereplication/matcher.py`. Signals choose in the order of rising shift; each takes the nearest free shift within
the tolerance (0.8 ppm below 80 ppm, 1.0 below 100, 1.2 below 160, 1.5 above, or a fixed one). The score is the root of the share
of signals that found a shift times the share of shifts that found a signal; hydrogens, if stated, change it by up to a fifth.
Order: score, mean deviation, name, row. The interface shows counts and deviations, never the score (D-10).

**Without a formula** one thing differs. AILSA always asks for one and lets missing shifts weigh less when there are fewer signals than
carbon atoms. Over all compounds that puts molecules with 80 carbon atoms first, because they have something near every signal. So
equal shifts count once, for equivalent atoms, and all others count fully. These searches use `shifts.bin`, a list of all shifts made
after the download (some 5 s, 117 MB) and made again if it is damaged.

Checked against AILSA with `tools/lookup/against_ailsa.py` on version 6 of the database (1,113,527 compounds):

| | queries | compared line by line | result |
|---|---|---|---|
| the command `ailsa dereplicate c13`, 4 measured spectra with 4 formulas each | 16 | 320 compounds | same order, scores, lines |
| its functions, with hydrogens and other tolerances | 39 | 589 compounds | same order, scores, lines |
| its functions over all formulas, equal shifts once | 4 | 80 compounds | same order, scores, lines |
| the same on the small database, in CI | 32 | 619 compounds | same order, scores, lines |

Time on an M2: 1 to 25 ms with a formula (up to 1,774 compounds), 50 to 250 ms without.

## The database

[doi:10.6084/m9.figshare.31073554](https://doi.org/10.6084/m9.figshare.31073554), version 6, made by the project
[AILSA](https://github.com/steinbeck/ailsa). It is never part of the app or of this repository; people download it from figshare.

| Part | Compounds | Shifts | Terms |
|---|---|---|---|
| COCONUT 2.0, December 2026 | 1,080,183 | **predicted** with shiftpred 1.2.0 (4,970 without) | CC0; Chandrasekhar et al., Nucleic Acids Res. 53, D634 (2025) |
| nmrshiftdb2 | 33,344 | measured | [nmrshiftdb2 Database License](https://nmrshiftdb.nmr.uni-koeln.de/nmrshiftdbhtml/nmrshiftdb2datalicense.txt), derived from the ODbL: notice wherever results are shown, share alike for databases made from it, software that needs it must be open source |

The window shows the notice of nmrshiftdb2 in the wording its licence proposes, before the download and under "About the data", and
marks each compound as measured (solid) or predicted (dashed). Entries of nmrshiftdb2 come with an InChI only. It leaves mobile
hydrogens open, so some 6 % of the drawings may show another tautomer or other charges than the entry; the window says so. The few
that RDKit refuses are shown as text. The record at figshare names no licence of its own
(asked on 2026-12-28), which is for the project AILSA to settle.

- **Address, size and MD5 are part of the app** (`Offer::current`). What is unpacked is known in advance, whoever controls the
  connection, and figshare is asked for nothing but the file. A new version of the database comes with a new version of the app.
- **Consent.** `lookup.download` wants `agreed: true`, which the window sends when the button with the size is pressed. Next to it stand
  who is contacted, what is sent and how much room is needed.
- **Where.** `<data>/reference/`, or the folder given by `--reference` or `AILSA_DESK_REFERENCE`. On Windows the shell passes a
  folder that does not roam with the profile. `install.rs` describes the files. A file `in-use` keeps a second running app away.
- **Interruptions.** Pieces of 64 MB; after a break, a pause, a crash or a restart the download goes on where it stopped. After six
  attempts without a single byte it stops and says why. It never starts by itself.
- **Room.** 4.7 GB afterwards. If archive and database do not fit together, each piece is deleted once it is unpacked, so that never
  more than 4.6 GB and one piece are needed; an interruption then costs a new download of the pieces that are gone.
- **Without a network** an existing `ailsa-derep.db` (read where it is) or `ailsa-derep.db.zip` can be chosen.

## Trying it out

```bash
cargo test -p desk-net -p lookup
cargo test -p desk-app --test lookup
AILSA_DESK_SMALL_DISK=<folder on a file system of 24 MB> cargo test full together   # a disk that really fills up
python3 tools/lookup/real_download.py target/debug/ailsa-desk-core <empty folder>   # the real file, killed three times
node ui/dev/lookup.mjs <folder for pictures> <address> <ailsa-derep.db>             # the window, step by step
```

Debug builds accept another download through `AILSA_DESK_LOOKUP_OFFER` (a JSON file with the fields of `Offer`).
