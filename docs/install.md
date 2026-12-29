# Installing Ailsa-Desk

This page describes the first preview, 0.1.0. The packages are on the [page of the release](https://github.com/steinbeck/ailsa-desk/releases/latest).

| | macOS | Windows | Linux |
|---|---|---|---|
| System | macOS 14 or later | Windows 10 (1903) or 11 | glibc 2.35 or later, such as Ubuntu 22.04, Debian 12, Fedora 36 |
| Tried on | macOS 26 | Windows Server 2025 | Ubuntu 24.04; Fedora 43 (in a container) |
| Processor | Apple silicon | x64 | x86-64 |
| Room on disk | 0.4 GB | 0.4 GB | 0.4 GB |
| Not supported | Intel | ARM | ARM |

If you use another system of the first line, please [tell us](https://github.com/steinbeck/ailsa-desk/issues/49) how it went.

The packages contain all that is needed: LSD, Surge, the prediction of shifts, an example. Nothing is downloaded at the first start.
The database of known compounds (4.7 GB) is optional and is fetched only if you ask for it.

## Why the system warns, and what to do

macOS and Windows know a program by the certificate of its maker. We do not have one yet, so both will say that they do not know this
app. The warning is right: from the file alone nobody can tell who built it. So check that first; it takes a minute.

### 1. Take the file only from the releases page

<https://github.com/steinbeck/ailsa-desk/releases/latest>. We do not offer it anywhere else.

### 2. Compare the checksum

Each release has a file `SHA256SUMS`. Download it into the same folder, then:

```sh
# macOS (Terminal)
shasum -a 256 --check --ignore-missing SHA256SUMS
# Linux
sha256sum --check --ignore-missing SHA256SUMS
```

```powershell
# Windows (PowerShell); compare the output with the line in SHA256SUMS
Get-FileHash .\Ailsa-Desk-0.1.0-win-x64.exe -Algorithm SHA256
```

This shows that the download is complete and is the file of the release.

### 3. If you want to be sure: check where it was built

Each file has a signed statement by GitHub that it was built by the workflow in this repository, from the source you can read there. In
version 0.1.0 only `SHA256SUMS` itself has none; that is not a sign of a changed file.
With the [GitHub command line](https://cli.github.com):

```sh
gh attestation verify <file> --repo steinbeck/ailsa-desk
```

If one of these checks fails, do not open the file, and [tell us](../SECURITY.md).

The next two sections follow what Apple and Microsoft describe. We have not yet seen these warnings with our own packages on an ordinary
computer; if the words on your screen differ, please [say so](https://github.com/steinbeck/ailsa-desk/issues/49).

## macOS

1. Open the `.dmg` and drag Ailsa-Desk to *Applications*.
2. Open it. macOS says that it could not verify the app. Choose **Done**, not *Move to Trash*.
3. Open **System Settings → Privacy & Security**, scroll down to *Security* and choose **Open Anyway** beside the name of the app. The
   button is there for about an hour after the attempt.
4. Confirm with **Open Anyway** and your password.

From then on the app opens like any other. Apple describes the same way
[in its guide](https://support.apple.com/guide/mac-help/open-a-mac-app-from-an-unknown-developer-mh40616/mac).

Please do not switch off Gatekeeper and do not remove the quarantine mark with a command, although some pages recommend it. The way
above makes an exception for this one app only.

macOS may ask for your login password after an update before the app can read a key you stored for an AI service. That, too, ends once
the app has a certificate.

## Windows

1. Start the installer. *Microsoft Defender SmartScreen* shows "Windows protected your PC".
2. Choose **More info**. Name and publisher appear; the publisher is unknown.
3. Choose **Run anyway**.

The app is installed for your user only and needs no administrator rights.

If **Smart App Control** is switched on (Windows Security → App & browser control), Windows blocks apps without a certificate, and
there is [no exception for a single app](https://support.microsoft.com/en-us/windows/smart-app-control-frequently-asked-questions-285ea03d-fa88-4d56-882e-6698afdb7003).
We do not recommend switching this protection off for our sake. Use another computer, or wait for the signed version.

On a computer managed by your institute both may be blocked. Ask your IT department; the checksum and the statement about the origin
help them to decide.

## Linux

```sh
sudo apt install ./Ailsa-Desk-0.1.0-linux-amd64.deb       # Debian, Ubuntu
sudo dnf install ./Ailsa-Desk-0.1.0-linux-x86_64.rpm      # Fedora
```

Or, without installing:

```sh
chmod +x Ailsa-Desk-0.1.0-linux-x86_64.AppImage
./Ailsa-Desk-0.1.0-linux-x86_64.AppImage
```

Prefer the `.deb` or `.rpm` where you can:

- The part of the app that shows spectra and texts runs in a sandbox, which limits the damage a hostile file could do. On systems that
  forbid ordinary programs to create namespaces, the AppImage runs with only part of it: the filter for system calls stays, but the page is
  not kept apart from other processes and from files. Ubuntu 24.04 is known to forbid it; we have measured this in containers, not on
  Ubuntu itself. The `.deb` brings what Ubuntu asks for.
- Only the packages register the file types.

The AppImage needs no `libfuse2`. Where it cannot mount itself, for example in a container, unpack it at the start:
`APPIMAGE_EXTRACT_AND_RUN=1 ./Ailsa-Desk-0.1.0-linux-x86_64.AppImage`.

## Updates

The app asks once whether it may look for new versions. Until then, and after a "no", it does not. If there is one, it shows what changed
and waits for your word. What it loads is checked against a signature of our own, so nobody else can pass you an update. The old version stays until the new one has started. Installed as `.deb` or `.rpm`, the app only tells you and leads to
the page of the release.

Project files of an older version stay readable; a newer project file is refused by an older app with an explanation. What changed is in
the [changelog](../CHANGELOG.md).

## Removing it

Remove the app the usual way of the system. Projects that never got a name, settings and a downloaded database stay in the folder of the
app, so that nothing is lost by accident:

| System | Folder |
|---|---|
| macOS | `~/Library/Application Support/Ailsa-Desk` |
| Windows | `%APPDATA%\Ailsa-Desk`, the database in `%LOCALAPPDATA%\Ailsa-Desk` |
| Linux | `~/.config/Ailsa-Desk` |

Delete it if you no longer need them. Keys for AI services are in the key store of the system under "Ailsa-Desk".
