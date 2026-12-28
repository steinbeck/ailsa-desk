---
title: Record, undo, saving
order: 9
places: record
words: undo, redo, history, save, file, project, crash, backup, copy, journal
---
Every step appears in the record, with the reason if one was given. A click marks what the step was about.

- **Undo** takes back the last step, any number of times.
- The arrow at a step in the record takes back just this one. If later steps build on it, the app says so.
- Searches are facts and stay in the record.

## Saving

You need not save. Every step is on disk before the app shows it as done, even if the app or the computer stops right afterwards. At the next start you can go on where you stopped.

**Save as…** gives the project a name and a place. From then on the app keeps that file up to date. It may lie in a synchronised folder: it is always written as a whole. If the file was changed elsewhere in the meantime, both versions are kept.

A project is one file (`.ailsadesk`) with the spectra, all steps and all results. Pass it on, and the other person can follow every decision.
