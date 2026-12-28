#!/usr/bin/env python3
"""Collect packages of version 0.0.2 into one update server folder.

builtin/  what electron-updater expects (latest*.yml from electron-builder)
own/      manifest.json and manifest.sig (Ed25519) for the own updater of the Electron shell
tauri/    latest.json for tauri-plugin-updater
Usage: feed.py ELECTRON_OUT TAURI_BUNDLE KEY_PEM FEED_DIR VERSION
"""
import base64, glob, hashlib, json, os, platform, shutil, subprocess, sys

el, ta, key, out, version = sys.argv[1:6]
arch = {"arm64": "arm64", "aarch64": "arm64"}.get(platform.machine(), "x64")
plat = {"Darwin": "darwin", "Windows": "win32", "Linux": "linux"}[platform.system()]
for d in ("builtin", "own", "tauri"):
    os.makedirs(os.path.join(out, d), exist_ok=True)


def one(pattern):
    hits = glob.glob(pattern)
    assert len(hits) == 1, (pattern, hits)
    return hits[0]


for f in glob.glob(f"{el}/latest*.yml") + glob.glob(f"{el}/*.zip") + glob.glob(f"{el}/*.exe") + glob.glob(f"{el}/*.AppImage") + glob.glob(f"{el}/*.blockmap"):
    shutil.copy(f, f"{out}/builtin/")

pkg = one(f"{el}/*." + {"darwin": "zip", "win32": "exe", "linux": "AppImage"}[plat])
data = open(pkg, "rb").read()
shutil.copy(pkg, f"{out}/own/")
manifest = {"version": version, "files": {f"{plat}-{arch}": {"name": os.path.basename(pkg), "size": len(data), "sha512": base64.b64encode(hashlib.sha512(data).digest()).decode()}}}
with open(f"{out}/own/manifest.json", "w", newline="\n") as f:
    json.dump(manifest, f)
subprocess.run(["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", f"{out}/own/manifest.json", "-out", f"{out}/own/manifest.sig"], check=True)
assert os.path.getsize(f"{out}/own/manifest.sig") == 64

pkg = one(ta + {"darwin": "/macos/*.app.tar.gz", "win32": "/nsis/*-setup.exe", "linux": "/appimage/Spike*.AppImage"}[plat])
name = os.path.basename(pkg).replace(" ", "-")
shutil.copy(pkg, f"{out}/tauri/{name}")
target = {"darwin": "darwin", "win32": "windows", "linux": "linux"}[plat] + ("-aarch64" if arch == "arm64" else "-x86_64")
with open(f"{out}/tauri/latest.json", "w") as f:
    json.dump({"version": version, "platforms": {target: {"signature": open(pkg + ".sig").read(), "url": f"http://127.0.0.1:8099/tauri/{name}"}}}, f)
for root, _, files in os.walk(out):
    for n in files:
        print(os.path.join(root, n), os.path.getsize(os.path.join(root, n)))
