# Making a release

1. `python3 tools/version.py --set 0.2.0`, then `cargo check` so that `Cargo.lock` follows.
2. Write `changes/0.2.0.en.md` and `changes/0.2.0.de.md`: what is new, for the people who use the app. The app shows this text, as
   plain text, before anybody updates. `tools/release_page.py` makes the page of the release from it: a short line that stands alone
   becomes a heading.
   The list of known gaps is kept in `changes/known-gaps.json`; `python3 tools/gaps.py --write` puts it into these notes and the README. It
   refuses to touch the notes of a version that has a tag, so step 1 comes first.
   In `CHANGELOG.md` the date takes the place of "not yet released". *Unreleased* has to be
   empty: look whether a merge has brought back entries that stand under the version already.
   `python3 tools/skill.py` says whether the source of the instructions for the AI has moved on since they were compared with it.
3. Merge into `main` and wait until all checks are green.
4. Dry run: *Actions → Release → Run workflow* on `main`, or `gh workflow run release.yml --ref main`. Its summary lists every file.
5. `git tag v0.2.0 && git push origin v0.2.0`
6. When it is published: `gh workflow run real-update.yml -f from=<version before>`. On each system it installs the published version
   before, lets it renew itself from the real page, and opens a project of the old version with the new one.

`.github/workflows/release.yml` does the rest: it compares the numbers, builds the packages, installs and operates them on fresh
machines, collects and signs, looks at everything as a whole (`desktop/verify-release.mjs`), puts it into a draft and publishes the
draft in one moment.

The dry run is the same workflow up to that look. Its packages trust the real keys, so they are the ones people would get; they can
be loaded from the run as `dry-run`. It does not do four things, which therefore happen for the first time with the first tag: proof
of origin, draft, publication, and the update of an app that trusts the real keys. The signature of `update.json` is made and
checked in a dry run, then thrown away: nobody should hold a valid signature for something that was never released.

If a release fails after the draft was made, delete the draft on GitHub before starting the jobs again.

| File of the release | For |
|---|---|
| `…-mac-arm64.dmg`, `…-win-x64.exe`, `…-linux-x86_64.AppImage`, `….deb`, `….rpm` | people |
| `…-mac-arm64.zip` | the Mac app when it renews itself |
| `update.json`, `update.json.sig` | what the app asks for, and its signature |
| `lsd-3.5.3-corresponding-source.tar.gz` | source of LSD with build instructions, as the GPL asks |
| `….cdx.json` | bills of materials (CycloneDX): core, page, and the programs shipped with them (engines, chemistry runtime, Electron) |
| `SHA256SUMS` | checksums; `gh attestation verify <file> -R steinbeck/ailsa-desk` proves where a file was built, from 0.1.1 on also this one |

Versions `0.x` are ordinary releases on GitHub, not "pre-releases": the app asks for the latest release, and GitHub leaves
pre-releases out there.

## Updates

The app asks once whether it may look for new versions. Until then, and after a "no", it does not touch the network.

- `update.json` names version, text, size and SHA-512 of each package. It is signed with Ed25519. The app knows two public keys
  (`desktop/update-keys.json`): the one in use, whose private half is the secret `UPDATE_SIGNING_KEY` of the environment `release`,
  which only `main` and version tags may enter, and a
  reserve that has never been used. This works without a certificate from Apple or Microsoft and stays on top of one later.
- The address of a package is made from the version, never read from the file. Only `github.com` and the hosts GitHub keeps
  releases on can be reached.
- A package is checked while it is loaded. An older or equal version is never offered.
- The core ends first and saves. Then the new version takes the place of the old one: on the Mac and for the AppImage by renaming,
  on Windows through the installer. The old one is kept beside it until the page of the new one has appeared; if that fails
  twice, it comes back.
- Copies that cannot replace themselves (deb, rpm, an app in a folder without write permission or still on the disk image) say so and
  lead to the page of the release.
- Once the Mac app is signed by a developer, only an app signed by the same developer may replace it.

**If the key is lost or stolen:** replace the secret by the reserve key, make a release that knows a new reserve in place of the
lost one, and say so in its text. Releases signed with the lost key are still believed by older versions of the app; that is why the
reserve exists and why the key is not used for anything else.

**In tests** a pull request builds its packages with a key that exists only in that run, and once more under the next number.
`e2e/flows/09-update.mjs` plays the page of the releases on the test machine and lets the untouched app update itself.

## What people see without certificates

Taken from the documentation of Apple and Microsoft, not yet seen with our packages: files on a build machine do not carry the mark of a
download, so no warning appears there.

macOS says that the app was "not opened" because Apple could not check it. It can be allowed under *System Settings → Privacy &
Security → Open Anyway*. Windows shows "Windows protected your PC"; *More info → Run anyway* starts the installer. macOS also asks
for the login password after each update before the app may read a stored API key, because it ties stored secrets to the signature
of an app.
