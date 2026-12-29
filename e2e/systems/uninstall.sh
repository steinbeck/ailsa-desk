#!/bin/bash
# Removes the app the way its system provides and fails if anything of it is left. The tests keep their data elsewhere, so
# the usual data folder must not exist either; a user's own is kept on purpose, because it can hold unsaved work.
set -uo pipefail
case "$(uname -s)" in
Darwin)
  mv /Applications/Ailsa-Desk.app "$(mktemp -d)/" # what the Finder does with "Move to Trash"
  sleep 2
  left=$(find /Applications "$HOME/Applications" "$HOME/Library" /Library/LaunchAgents /Library/LaunchDaemons /Library/PrivilegedHelperTools \
    -maxdepth 6 \( -iname '*ailsa-desk*' -o -iname '*ailsadesk*' \) -not -path '*/DiagnosticReports/*' 2> /dev/null)
  # Written by the system for every app that ever had a window.
  left=$(echo "$left" | grep -v -E '/(Preferences|Saved Application State|HTTPStorages|Caches|WebKit|com.apple.sharedfilelist)/|^$')
  ;;
Linux)
  sudo apt-get purge -y ailsa-desk > /dev/null
  left=$(sudo find / -xdev \( -path /proc -o -path /tmp -o -path "$GITHUB_WORKSPACE" -o -path /var/lib/docker -o -path /home/runner/work -o -path /var/cache/apparmor \) -prune -o -iname '*ailsa-desk*' -print 2> /dev/null)
  left+=$(grep -rl ailsa-desk /usr/share/applications/mimeinfo.cache /usr/share/mime/packages 2> /dev/null)
  ;;
*)
  folder="$LOCALAPPDATA/Programs/ailsa-desk"
  MSYS_NO_PATHCONV=1 "$folder/Uninstall Ailsa-Desk.exe" /S
  # Windows itself keeps the names of programs that were started through the shell (MuiCache); those are not ours.
  # The program goes on by itself and removes shortcuts and registry last, so wait until nothing is there any more.
  for _ in $(seq 40); do
    left=$(find "$LOCALAPPDATA/Programs" "$APPDATA" "$USERPROFILE/Desktop" -iname '*ailsa*' -not -path '*/Windows/Recent/*' 2> /dev/null)
    for key in 'HKCU\Software\Classes' 'HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall'; do
      left+=$(MSYS_NO_PATHCONV=1 reg query "$key" /s /f ailsa 2> /dev/null | grep -i ailsa | grep -v -E '\.exe\.(FriendlyAppName|ApplicationCompany) ')
    done
    [ -n "$left" ] || break
    sleep 2
  done
  ;;
esac
if [ -n "$left" ]; then
  echo "left behind:"
  echo "$left"
  exit 1
fi
echo "nothing left"
