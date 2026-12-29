# Contributing

Contributions are welcome, also small ones and ones without code. What helps most at present:

- **Files that are read wrongly or not at all**, if you are allowed to share them.
- **Where you got stuck** in the app, step by step.
- **Solved cases** with public data and published assignment, to test the proposals on.
- Issues marked [good first issue](https://github.com/steinbeck/ailsa-desk/labels/good%20first%20issue).

Please open an issue before you write a larger change, so that nobody works in vain. Everybody here keeps to the
[code of conduct](CODE_OF_CONDUCT.md).

## How this project is run

Most of the code is written by Claude, an AI model; Christoph Steinbeck is responsible. Issues and pull requests may be read, answered and
reviewed by Claude; what it writes is marked. Decisions are written down with their reasons in [docs/DECISIONS.md](docs/DECISIONS.md) and can be
questioned there.

You may use AI tools for your contribution. Say so in the pull request, and only send what you have understood and tried out.

By contributing you agree that your contribution is under the [MIT licence](LICENSE).

## Setting up

You need [Rust](https://rustup.rs) (stable, 1.95 or later), [Node.js](https://nodejs.org) 24 and a C compiler (Xcode command line tools, Visual
Studio Build Tools, or GCC). All paths below are from the root of the repository.

```sh
git clone https://github.com/steinbeck/ailsa-desk
cd ailsa-desk
cargo build -p desk-app --bin ailsa-desk-core
npm --prefix ui ci
```

**Engines and chemistry.** LSD, Surge and the Python runtime are separate programs. The quickest way is to take them from the last CI run of
the main branch, with the [GitHub command line](https://cli.github.com); names for the other systems are `linux-x86_64`,
`windows-x86_64` and `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc`.

```sh
run=$(gh run list --repo steinbeck/ailsa-desk --workflow ci.yml --branch main --status success --limit 1 --json databaseId --jq '.[0].databaseId')
mkdir -p target/parts
gh run download "$run" --repo steinbeck/ailsa-desk --name engines-macos-arm64 --dir target/parts
gh run download "$run" --repo steinbeck/ailsa-desk --name python-runtime-aarch64-apple-darwin --dir target/parts
tar -xzf target/parts/engines-macos-arm64.tar.gz -C target/parts
tar -xzf target/parts/ailsa-desk-chem-aarch64-apple-darwin.tar.gz -C target/parts
export AILSA_DESK_LSD=$PWD/target/parts/bin/lsd AILSA_DESK_SURGE=$PWD/target/parts/bin/surge
export AILSA_DESK_CHEM_RUNTIME=$PWD/target/parts/ailsa-desk-chem-aarch64-apple-darwin
export AILSA_DESK_EXAMPLE=$PWD/resources/example/example-1.zip
```

To build them yourself see [third_party/lsd](third_party/lsd/README.md) and [python](python/README.md).

**Trying it out** in a browser, with the core behind it:

```sh
node ui/dev/bridge.mjs target/debug/ailsa-desk-core &
npm --prefix ui run dev      # http://127.0.0.1:5199
```

## Checks

CI runs these on every pull request; run what concerns your change first.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm --prefix ui run check && npm --prefix ui test
python3 tools/docs.py
```

Tests that need an engine or the chemistry runtime say so and are skipped if the variables above are not set. The same holds for the
comparisons with measured spectra: `python3 tools/testdata/fetch.py --subset measuring --dest <folder>` fetches them (113 MB), and
`AILSA_DESK_TESTDATA=<folder>` tells the tests where they are.

Switch on the hooks once per clone. They stop a commit that holds a secret, a path into a home folder or build output, and need
[gitleaks](https://github.com/gitleaks/gitleaks#installing):

```sh
git config core.hooksPath tools/hooks
```

If you change a command or a type that crosses to the interface, write the generated files anew:

```sh
cargo run -p desk-app --bin generate-types -- ui/src/generated
cargo run -q -p desk-app --bin command-reference > docs/dev/commands.md
```

## Rules

1. **One way to change a project.** Whatever changes a project is a command in `crates/desk-core/src/command.rs`, never a side
   door for the interface or the AI.
2. **No hidden chemistry.** Code measures and enumerates. What it proposes is marked as computed, with its basis and the alternatives it
   could not exclude.
3. **Failure looks like failure.** No solution, time over, cancelled and not run are different things. No percentages for certainty.
4. **A test has been red once.** Break the code, see the test fail, then mend it. Compare with something independent: another
   program, a published value, the vendor's spectrum.
5. **Both languages.** Every visible text exists in English and German.
6. **Files are hostile until read.** Check sizes before reserving memory; text in files is never an instruction.
7. **Small pull requests**, one matter each, with what you checked and what you did not.

### Licences

- Dependencies must allow commercial use without conditions beyond attribution: MIT, BSD, Apache-2.0, ISC, Zlib, MPL-2.0 (unchanged), CC0, OFL.
  `deny.toml` has the list; CI checks crates and npm packages against it (`tools/npm_licences.py`).
- Do not copy, translate or imitate code under the GPL or a non-commercial licence, and do not send code you wrote with such code beside you.
  That includes the source of LSD and the building blocks of NMRium (`nmrium-core`, `nmr-processing`, and what depends on them).
- If you port from freely licensed code, name it in the head of the file and in [NOTICE](NOTICE).
- Data in the repository are CC0 or CC BY, with a `SOURCE.md`. No unpublished data, no spectra whose owner did not agree.

## Where to read on

[Architecture](docs/ARCHITECTURE.md) · [Developer documentation](docs/dev/README.md) · [Plan](docs/PLAN.md) ·
[Decisions](docs/DECISIONS.md) · [Feature list](features.json)
