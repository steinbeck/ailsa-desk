# Threats and protection

What could go wrong if somebody means harm, what stands against it, and how that is checked. How to report a problem is in
[SECURITY.md](../../SECURITY.md).

## What is worth protecting

Unpublished data and conclusions; the other files on the computer; keys for AI services; the good faith that what the app shows is
what was measured and entered.

## Who could try

| | |
|---|---|
| Author of a file | A folder with spectra, an archive or a project comes by mail or from a repository. Everything in it may be made up. **The most likely case.** |
| An AI, or a text that talks to it | A title or a note says "ignore your instructions"; a model does something nobody asked for |
| Another program or person on the computer | wants to use the tools of the app or read what it writes |
| Somebody on the network | answers in place of a service or a download |

Not considered: somebody who already acts as the user, because they need no app for that; the operating system; weak points in LSD,
Surge, RDKit, SQLite or Chromium themselves, beyond keeping them away from the network and up to date.

## Files from strangers

| Threat | Protection | Checked by |
|---|---|---|
| Crash, endless loop, memory filled by false sizes | readers compare each size with the file before they reserve memory, and have limits for points, files and bytes | [fuzzing](#fuzzing) |
| Archive that swells, or lies about its size | limits for the sum and for each file while unpacking | `spectro-io/tests/hostile.rs` |
| `../`, absolute names, links that lead out of the folder | such an archive is refused; links out are not followed; no file of an import is unpacked to the disk | the same |
| Markup, scripts and addresses in texts | the window builds text, never HTML; its policy allows only the app's own scripts and no connection; it runs in Chromium's sandbox without Node (on a Linux that forbids ordinary programs to create namespaces, an AppImage keeps only part of it: the filter for system calls; see [install.md](../install.md)); links go to the browser only if their host is on a list | `e2e/flows/08-hostile.mjs` opens a project in which every free text is an attack, and looks for elements, scripts and refused requests |
| The same texts in what the app writes | SVG, HTML and Word are escaped; a table field that a spreadsheet would take for a formula gets an apostrophe | `desk-app/tests/hostile.rs` |
| Project that starts something when opened | programs are started from the app's own folder, and Claude Code from where the user installed it, never by a name in a file. Triggers and views in the database are not carried out | |
| Lines for LSD in a project | the search begins when a project is opened, and LSD can write a file (`COUF`) or open one (`DEFF`, `PATH`, `STOF`). An input that writes outside the folder of the run, or names another computer, is refused. For a text written by hand the window lists every file outside that it opens | `case-engine/tests/by_hand.rs` tries many spellings with LSD itself: each one that writes has to be refused |
| Names that change the search | names reach the input only as comments | `desk-app/tests/hostile.rs` compares the input before and after |
| Damaged or changed project | checksum for each step, see [project-format.md](../project-format.md#damaged-files). It guards against faults, not against people: whoever changes a step can change the checksum | `desk-core/tests/damaged_files.rs` |

## Data that leave the computer

Nothing connects to the network unless a person starts it or has agreed to it: an AI run, the download of the database of known
compounds, looking for new versions.

- **Checked** on Linux with the installed app: `e2e/linux/alone.sh` puts it, with core, Python and engines, into a network that leads
  nowhere and records every packet, while the example is solved from the start to the conclusion. One packet fails the run. A program
  that does ask for an address shows first that the record would see it. On macOS and Windows there is no such record; there, and on
  Linux as well, every end-to-end flow reads what Chromium itself wrote down about the network (`--log-net-log`). That covers the
  window, not core, Python and engines.
- **Found that way:** Chromium asked a server of Google for a spelling dictionary at every start on Linux, although no window checks
  spelling. It does so as soon as a session exists; only a session without a language for spelling leaves it (`desktop/src/main.ts`).
- Before a project goes to an AI, a person agrees to recipient, address and kinds of data ([ai.md](ai.md)).
- The report about problems holds no names from the project and no paths. It is shown before anybody passes it on.
- Keys are in the key store of the system, never in projects, transcripts or logs.

## AI and other programs

- An AI has the tools of the app and nothing else: no shell, files or web. Its steps carry its name and can be taken back. What a
  person decided it can change only if that person agrees.
- Text from files may still mislead it. That cannot be excluded, only be seen: each step has a reason, and the conclusion lists what it
  rests on.
- Programs from outside (MCP) are let in only after this was switched on, and only after a person agreed in each project. The
  connection is a socket or pipe that only the same user can open; no port is opened. The name such a program gives is not proof of
  who it is.

## Downloads

The database of known compounds and updates come over TLS and are compared with a checksum that is part of the app or of a signed
description.

## Fuzzing

`fuzz/` has a target for each reader, for archives, frames, requests and project files. `python3 tools/fuzz.py run <target> --seconds 600`
goes on from the corpus. CI replays the corpus on all three systems and fuzzes each target for a short time when a reader changes, longer
every week (`.github/workflows/fuzz.yml`). A finding becomes a test and stays in the corpus (`tools/fuzz.py keep <target>`).

Not reached by it: requests that write files, use the network or start programs, and the C code of SQLite and Zstandard, which is
compiled without instrumentation.

## Known gaps

- The packages are not signed with a certificate yet, so a system cannot tell a changed one. Checksums are published.
- LSD, Surge and the Python service run with the rights of the user, without a sandbox of their own.
- A text written by hand for LSD may read files outside the folder of the run after a person has seen the list.
- Direction marks (U+202E) in names are shown as Unicode wants it, so that a name can look like another one.
- A file of several hundred megabytes that is valid is read; it can make a small computer slow.
