# Working on the interface

React, TypeScript and Vite in `ui/`. The page talks to the core only through `src/core/`; it knows nothing about files,
engines or Python.

## Where things are

| Folder | Content |
|---|---|
| `src/core/` | transport to the core, requests, copy of the project state, selection, actions, notices |
| `src/generated/` | types and list of commands written by `cargo run -p desk-app --bin generate-types -- ui/src/generated`; never edited |
| `src/panels/` | what is always there: atoms, what remains, record, next question, start screen |
| `src/stage/` | what changes in the middle: spectra, correlations, comparison, report |
| `src/spectrum/` | drawing and handling of spectra; `contours.ts` does not depend on React. `bench.ts`: settings being tried out, `marking.ts`: threshold and moving, `spectrumActions.ts`: tools and their keys |
| `src/workbench/` | the panel beside the plots: signals, integrals, processing, run, about |
| `src/molecule/` | drawing of structures (`Structure.tsx`) and fragments (`Fragment.tsx`), both on `draw.tsx`; `Editor.tsx` draws either with mouse or keys, what it does to a drawing is in `edits.ts` and tested without a browser |
| `src/conditions/` | window with everything demanded beside the correlations: rules, bonds, fragments, engine, limits, LSD input |
| `src/insight/` | what a result rests on: a structure of one's own, rounds, stability, what separates candidates |
| `src/parts/` | small controls on top of React Aria, icons |
| `src/lookup/` | the window for known compounds, see [lookup.md](lookup.md) |
| `src/ai/` | the bar of a run, the window that begins one, its instructions; `looks.ts`: words for what an AI only looked at. Where it looks and how the window follows is in `src/core/gaze.ts` |
| `src/around/` | what surrounds the work: search for actions, settings, help, tour |
| `src/i18n/texts*.ts` | every visible text in English and German; a file for each larger area, joined in `texts.ts` |
| `dev/` | for development and tests only |

## Rules

- **Everything that changes a project is a command** (`run("atoms.set", …)`), wrapped in `attempt()` so that a refusal is shown.
  The interface never keeps a second truth: state that belongs to the case comes from the core's events.
- **One list of actions.** What can be done is an entry in `src/core/actionList.ts` (`provideActions`): name, keys, when it is
  possible, other words to find it by. The search for actions (Cmd/Ctrl+K), the native menu, the keys and their tooltips
  (`keyHint`) come from it. Components ask `actionForKey(event, scope)` instead of comparing keys themselves.
- **Settings of the app** are in `usePreferences()`, changed with `setPreferences({ … })` and kept by the core in one file
  (`crates/desk-app/src/settings.rs`). A new one is added there. Never a secret.
- **One selection.** Whatever shows an atom, a peak or a correlation uses `useLit()` and `useHoverLit()` and reports clicks
  with `pick()`, pointers with `hover()`.
- **The past is the same window with other entities** (`src/core/past.ts`). Requests that change the project are refused in
  `client.ts` while it is shown; a new one is added to `CHANGING` there. Requests about something that may have been different then
  get `...asOf()`. Buttons that enter something are left out with `useIsPast()`.
- **The kind of line tells certainty** (solid, dashed, dotted, struck through, hollow). Colour only repeats it.
- **Look.** Only the variables of `src/theme.css`; no further colours, no shadows except on what floats, no cards around
  everything. System fonts, sentence case, no capitals for labels. Blue is measured, sand needs attention, magenta is what
  somebody chose or entered.
- **Words.** Terms of the chemist (correlation, shift, signal), never of the program. Say what happens on a button. An empty
  view says what to do. An error says what is wrong and what helps. German addresses the user with "Du".
- **Keyboard and screen readers.** Every action by keyboard, focus visible, targets at least 24 × 24 px, everything draggable also
  typable, live regions for results. Controls come from `react-aria-components`.
- **1280 × 800** has to be enough.
- Numbers use a decimal point in both languages, as in the literature; shifts of 1H and 13C with two digits.
- A button that asks the core for something new needs an action in the search (`core/caseActions.ts` for what acts on a choice), or
  `tests/actions.test.ts` wants to know why not.
- Words that go with a number stand right behind it in both forms: `{n} ⟨structure fits|structures fit⟩`. The core does the same in
  `text!("{} ⟨peak|peaks⟩", …)`. Where the whole sentence changes, an entry has a form of its own, `one`.

## Texts

`npm run check` runs `dev/check-texts.mjs`: both languages, the same values in both, "Du", the right quotation marks, no key
twice or unused, no text written into a component. Names and units that are the same everywhere are listed there.

## Help and tour

Articles are Markdown files in `docs/help/<language>/`, the same names in both languages; the web page uses them too. The head
says title, order, `places` (values of `data-help` in the window) and other words to find it by. Links go to other articles
(`doubts.md`), to an action of the app (`action:tour.start`) or to the web. `dev/check-help.mjs` follows all of them.

The tour is a list of steps in `src/tour/steps.ts`. A step is done when the state of the case says so. `node dev/tour.mjs <folder>`
goes through it as a person would and takes a picture of each step; with `--keyboard` it uses no mouse. If something it touches is
renamed, this is where it shows.

## Trying it out

```bash
cargo build -p desk-app --bin ailsa-desk-core
node ui/dev/bridge.mjs target/debug/ailsa-desk-core   # core behind a WebSocket on this computer, for a browser
npm --prefix ui run dev                               # http://127.0.0.1:5199
node ui/dev/solve.mjs /tmp                            # solves the example with clicks, one picture per step
```

`check-atoms.mjs`, `check-processing.mjs`, `check-signals.mjs`, `check-views.mjs`, `check-other-spectra.mjs`, `check-import.mjs` and
`check-head.mjs`, `check-correlations.mjs` in `ui/dev/` operate everything that is done with atoms and spectra, with mouse and keyboard, and say what they
expected. `check-doubts.mjs`, `check-insight.mjs` and `check-candidates.mjs` do the same for what is said beside a result, and
`check-damaged.mjs` for a project that lost the files of a spectrum; CI runs them, and
`solve.mjs`, with the development server. `AILSA_DESK_PAGE` names another address than the usual one. Restart Vite before them: after an edit the page may hold a module twice.

`AILSA_DESK_LSD`, `AILSA_DESK_CHEM_RUNTIME` and `AILSA_DESK_EXAMPLE` say where engine, chemistry runtime and example are. Look at
the pictures after every change, in light and dark, English and German. `npm run check` has to be clean.
