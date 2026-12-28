# The desktop app and its packages

`desktop/` is the window around everything else. It starts the core, passes its frames to the page and back, and offers what
only a native program can: menu, dialogs, files opened from outside. It holds no logic of the subject.

| File | Task |
|---|---|
| `src/main.ts` | start, window, end; the only file that ties the others together |
| `src/preload.ts` | the only door between page and shell, `window.ailsaDesk`; its interface is `ui/src/core/transport.ts` |
| `src/core.ts`, `src/frames.ts` | the core as a child process |
| `src/page.ts` | address of the page, content policy, everything that is refused |
| `src/menu.ts`, `src/words.ts` | native menu from the page's list of actions |
| `src/links.ts` | which addresses may be opened in the browser |
| `src/arrivals.ts` | files from a double click, "Open with", the Dock, the command line |
| `stage.mjs`, `electron-builder.mjs` | what goes into a package |

## Rules

- **Nothing from `node_modules` is shipped with the shell.** esbuild bundles our own code; Electron is the only foreign part.
- **The page is not trusted more than necessary.** No Node, sandbox, isolated context, no network, no navigation, no new
  windows, no permissions except copying to the clipboard. The shell answers only the main frame of its own page.
  One exception: where a Linux forbids ordinary programs to make namespaces, the start script of the AppImage, which
  electron-builder writes, adds `--no-sandbox`. Because of `app.enableSandbox()` the filter for system calls stays; what is missing is
  the view of its own on processes and files. The log and the details for a problem report then say "sandbox without namespaces".
  The deb brings a profile for AppArmor and has both.
- **Every new session starts without spelling languages.** Otherwise Chromium loads a dictionary from Google, whatever the windows say.
- **At the end the core is asked, not killed.** The shell closes its input and waits up to ten seconds; the core then writes the
  user's file. A core that was killed offers to restore the work at the next start.
- **The packaged app uses only what it brought along.** Variables `AILSA_DESK_*` count during development only.
- **A new address in the interface** has to be added in `src/links.ts`. A test compares both.

## Trying it out

```bash
npm --prefix ui ci && npm --prefix ui run build
cargo build -p desk-app --bin ailsa-desk-core
npm --prefix desktop ci && npm --prefix desktop start
```

`AILSA_DESK_CORE` names another core, `AILSA_DESK_RESOURCES` a folder with `engines/bin`, `chem` and `example`.

## Making a package

The archives of engines and chemistry come from the workflows *Engines* and *Python runtime*.

```bash
cargo build --release -p desk-app --bin ailsa-desk-core
cd desktop
node stage.mjs --core ../target/release/ailsa-desk-core --engines engines-macos-arm64.tar.gz --chem ailsa-desk-chem-aarch64-apple-darwin.tar.gz
npm run pack            # result in dist/
```

`.github/workflows/package.yml` does this for all systems: on `main` for the newest state, on a pull request when it touches packing,
installing or the locked versions, and by hand (*Actions → Packages → Run workflow*) for any branch. The core for Linux is built on Ubuntu 22.04,
so the packages need glibc 2.35 or later.

**Newer parts than electron-builder asks for.** `overrides` in `desktop/package.json` lifts `tar`, `minimatch` and `semver` above
known holes that electron-builder 26.18 still allows. They work only while packing and are not shipped. Older `minimatch` (3 and 5)
stays where it is: those are not affected, and their users need the old interface. When electron-builder is renewed, try without
the overrides first.

**Signing.** Without certificates the Mac app carries an ad hoc signature: it runs, but the Finder warns after a download. With
the secrets named at the top of `electron-builder.mjs` it is signed and notarised; nothing else has to change.

**What stays after removal.** The folder with projects that were never saved under a name is kept on purpose:
`~/Library/Application Support/Ailsa-Desk`, `%APPDATA%\Ailsa-Desk`, `~/.config/Ailsa-Desk`.

## End-to-end tests

`e2e/run.mjs` operates the *installed* app, without a special build: Playwright attaches to a debugging port that is opened on the
command line, and `e2e/lib/desk.py` moves the real mouse and presses real keys for menus, dialogs and dropped files.

```bash
npm ci --prefix e2e && python3 -m pip install --require-hashes -r e2e/requirements.txt
node e2e/run.mjs --app /Applications/Ailsa-Desk.app/Contents/MacOS/Ailsa-Desk --out /tmp/results --only 01
```

A flow is a file in `e2e/flows` that exports `title` and a function; it is found by itself. It gets `start()` for the app with a
data folder of its own, `step(name, act)`, `shot(page, name)` and `screen(name)` for pictures, `desk(…)` for mouse and keys.
`e2e/lib/plot.mjs` reads a spectrum from the picture and from the numbers on its axes. Results and pictures are artifacts of each
run. On Linux without a screen: `e2e/linux/session.sh node e2e/run.mjs …`.

Two traps: pointer events carry whole pixels, so compare with whole pixels; and Electron's page answers a little later than its
port, so attach only when the page is listed.
