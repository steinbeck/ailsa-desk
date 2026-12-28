#!/bin/bash
# Refuse manipulated updates first, then update for real. Usage: run-update.sh electron|tauri
set -uo pipefail
. ci/where.sh "$1"; s=$1; export SPIKE_PYTHON=python
P=$PWD; [ "$RUNNER_OS" = Windows ] && P=$(cygpath -m "$PWD")
fresh() {
  if [ "$RUNNER_OS" = Linux ]; then rm -rf "$HOME/apps"; mkdir -p "$HOME/apps"; cp pkg/$s/*.AppImage "$HOME/apps/spike.AppImage"; chmod +x "$HOME/apps/spike.AppImage"; EXE=$HOME/apps/spike.AppImage
  elif [ "$RUNNER_OS" = macOS ]; then rm -rf "/Applications/$APP.app"; bash +x ci/install.sh $s >/dev/null 2>&1
  else ci/install.sh $s >/dev/null 2>&1; fi
}
go() { # mode, extra arguments
  fresh; R=(node e2e/update.mjs --shell $s --exe "$EXE" --feed "$P/${FEED:-pkg/feed}" --out "$P/out" --mode "$@")
  if [ "$RUNNER_OS" = Linux ]; then e2e/linux/session.sh "${R[@]}"; else "${R[@]}"; fi | tee -a out/all.txt
}
mkdir -p out
if [ $s = electron ]; then
  go own --tamper package --expect refuse; go own --tamper manifest --expect refuse; go own
  go builtin
  if [ "$RUNNER_OS" = macOS ] && [ -d pkg/selfsigned ]; then
    fresh() { rm -rf "/Applications/$APP.app"; ditto -x -k pkg/selfsigned/spike-electron-0.0.1-selfsigned.zip /Applications; codesign -dvv "/Applications/$APP.app" 2>&1 | grep -i 'authority\|signature'; }
    mkdir -p out/selfsigned; FEED=pkg/selfsigned/feed; P0=$P; go builtin; mv out/electron-builtin.json out/selfsigned/ 2>/dev/null
  fi
else
  go tauri --tamper package --expect refuse; go tauri
fi
grep '^{' out/all.txt | sed 's/^/    /' >> "$GITHUB_STEP_SUMMARY"
