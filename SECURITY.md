# Security

## Reporting a vulnerability

Please report it in private: **[Report a vulnerability](https://github.com/steinbeck/ailsa-desk/security/advisories/new)**. Only the
people responsible for the project can read it. Please do not open a public issue, and do not attach unpublished spectra.

What helps: the version, the system, what somebody could do with it, and a way to reproduce it. If a file triggers it, a made-up one is
best.

This is a small project without staff on call. We answer as soon as we can, tell you what we found, and name you in the advisory if you
want that.

## Which versions

Only the latest release and the main branch are maintained. Before 1.0 there are no corrections for older versions.

## What we are interested in

Ailsa-Desk opens files from strangers, starts programs, may talk to AI services and updates itself. So especially:

- a data or project file that runs code, leaves its folder, or crashes the app or fills the memory
- text in a file (title, comment, name) that makes an AI do something, or that acts in the window
- a way for another program, a web page or another user of the computer to use the app's commands
- a key for an AI service that turns up in a project, a log, a report or a message
- an update that is accepted although we did not publish it
- data that leave the computer without the person having started or agreed to it

LSD, Surge, RDKit and the other parts have their own projects. If the problem is in one of them, report it there, and to us if it can be
reached through a file or an action in Ailsa-Desk.

What stands against these, how it is checked and where the gaps are: [docs/dev/security.md](docs/dev/security.md).

## Known

The preview packages for macOS and Windows are not signed with a certificate the systems know. How to check a download all the same is in
[docs/install.md](docs/install.md).
