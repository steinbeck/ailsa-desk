#!/bin/bash
# Install version 0.0.1 the way a user would, without any development tool. Usage: install.sh electron|tauri
set -euxo pipefail
s=$1
case "$RUNNER_OS" in
macOS)
  put() { m=$(mktemp -d); hdiutil attach -nobrowse -readonly -mountpoint "$m" "$1" >/dev/null; mkdir -p "$2"; ditto "$m"/*.app "$2/$(basename "$m"/*.app)"; hdiutil detach "$m" >/dev/null; }
  put pkg/$s/*.dmg /Applications
  if [ $s = tauri ] && [ -d pkg/tauri-webdriver ]; then put pkg/tauri-webdriver/*.dmg "$HOME/webdriver-build"; fi
  ls -d /Applications/Spike*; du -sh /Applications/Spike* ;;
Windows)
  MSYS_NO_PATHCONV=1 "$(ls pkg/$s/*.exe)" /S
  for _ in $(seq 60); do ls "$LOCALAPPDATA"/Programs/spike-electron/*.exe "$LOCALAPPDATA"/"Spike Tauri"/*.exe 2>/dev/null && break; sleep 1; done; sleep 3
  du -sh "$LOCALAPPDATA"/Programs/spike-electron "$LOCALAPPDATA"/"Spike Tauri" 2>/dev/null || true ;;
Linux)
  sudo apt-get install -y ./pkg/$s/*.deb
  dpkg -L "$(dpkg-deb -f pkg/$s/*.deb Package)" > /tmp/files.txt; grep -v "locale\|bundle/python" /tmp/files.txt | sed -n 1,60p; dpkg-query -W -f '${Package} ${Installed-Size} KiB\n' "$(dpkg-deb -f pkg/$s/*.deb Package)" ;;
esac
