#!/bin/bash
# Installs the package like a user, without any development tool, and prints the path of the program.
# Usage: install.sh <folder with the packages>
set -euo pipefail
from=$1
case "$(uname -s)" in
Darwin)
  volume=$(mktemp -d)
  hdiutil attach -nobrowse -readonly -mountpoint "$volume" "$from"/Ailsa-Desk-*.dmg > /dev/null
  ditto "$volume/Ailsa-Desk.app" /Applications/Ailsa-Desk.app
  hdiutil detach "$volume" > /dev/null
  codesign --verify --deep --strict /Applications/Ailsa-Desk.app
  echo "/Applications/Ailsa-Desk.app/Contents/MacOS/Ailsa-Desk"
  ;;
Linux)
  sudo apt-get update -qq
  sudo apt-get install -y ./"$from"/Ailsa-Desk-*.deb > /dev/null
  echo "/opt/Ailsa-Desk/ailsa-desk"
  ;;
*)
  setup=$(ls "$from"/Ailsa-Desk-*.exe)
  MSYS_NO_PATHCONV=1 "$setup" /S
  program="$LOCALAPPDATA/Programs/ailsa-desk/Ailsa-Desk.exe"
  for _ in $(seq 90); do [ -f "$program" ] && [ -f "$(dirname "$program")/Uninstall Ailsa-Desk.exe" ] && break; sleep 1; done
  sleep 3
  cygpath -m "$program"
  ;;
esac
