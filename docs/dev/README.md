# Developer documentation

Start with [ARCHITECTURE.md](../ARCHITECTURE.md) and [CONTRIBUTING.md](../../CONTRIBUTING.md). Why things are as they are is in
[DECISIONS.md](../DECISIONS.md).

## Interfaces

| Page | Content |
|---|---|
| [commands.md](commands.md) | every command that can change a project, with arguments; generated from the code |
| [protocol.md](protocol.md) | how the interface talks to the core: frames, methods, events |
| [project-format.md](../project-format.md) | the project file |
| [PROTOCOL.md of the chemistry service](../../python/PROTOCOL.md) | RDKit and shift prediction over JSON-RPC |

## Parts

| Page | Content |
|---|---|
| [adding-an-engine.md](adding-an-engine.md) | connecting another structure generator |
| [ai.md](ai.md) | AI runs, services, the MCP bridge, connecting another service |
| [interface.md](interface.md) | working on the window: folders, rules, texts |
| [questions.md](questions.md) | where the app or an AI waits for a person, and why never two questions are open |
| [interaction.md](interaction.md) | what wheel, drag and keys do, and why |
| [lookup.md](lookup.md) | search for known compounds, and why it stands apart |
| [output.md](output.md) | pictures, report, text for journals, tables, structures |
| [packaging.md](packaging.md) | the desktop app around the page: rules, packages, end-to-end tests |
| [platform-checklist.md](platform-checklist.md) | habits of macOS, Windows, GNOME and KDE: kept, not kept, not checked |
| [releasing.md](releasing.md) | making a release, the dry run before it, updates and their keys |
| [site/README.md](../../site/README.md) | the website |
| [security.md](security.md) | threats, protection, how it is checked, known gaps |
| [maintenance.md](maintenance.md) | how issues, updates and releases are looked after; prepared, switched off |

## What was measured

| Page | Content |
|---|---|
| [lsd-behaviour.md](lsd-behaviour.md) | how LSD 3.5.3 really behaves: exit codes, limits, traps |
| [processing.md](processing.md) | methods for processing and measuring, compared with vendors' spectra, with gaps |
| [performance.md](performance.md) | how fast the app is, how that is measured, and what is not |
| [skill-comparison.md](skill-comparison.md) | the AILSA skill, source of the strategy, rule by rule: what became of each |
| [strategy-comparison.md](strategy-comparison.md) | old and new instructions of the AI on the same data: rules, bar, results |
| [proposals.md](proposals.md) | how atoms and correlations are proposed, measured on 34 known structures, with gaps |
| [tolerances.md](tolerances.md) | limits for all comparisons, fixed before the code was written |
| [BLIND-TEST.md](../BLIND-TEST.md) | protocol of the blind test of the AI, and its [results](../BLIND-TEST-RESULTS.md) |

## The crates as libraries

`spectro-io` (readers) and `spectro-dsp` (processing) know nothing about the app and can be used on their own from this repository. Their
documentation is made with `cargo doc -p spectro-io -p spectro-dsp --no-deps --open`. They are not on crates.io yet, and their
interfaces may change.
