#!/bin/bash
# Run the whole scenario against the installed package. Usage: run-e2e.sh electron|tauri
set -uo pipefail
. ci/where.sh "$1"
P=$PWD; [ "$RUNNER_OS" = Windows ] && P=$(cygpath -m "$PWD")
A=(--shell "$1" --app "$APP" --data "$P/data/cache" --out "$P/out" --python python)
W="$HOME/webdriver-build/Spike Tauri.app/Contents/MacOS/spike-tauri"
if [ "$RUNNER_OS-$1" = macOS-tauri ]; then A+=(--exe "$W" --release-exe "$EXE"); else A+=(--exe "$EXE"); fi
[ -n "${LSD:-}" ] && A+=(--lsd "$LSD")
mkdir -p out
if [ "$RUNNER_OS" = Linux ]; then e2e/linux/session.sh node e2e/run.mjs "${A[@]}"; else node e2e/run.mjs "${A[@]}"; fi
if [ "$RUNNER_OS" = macOS ]; then
  # What a user sees after downloading an app that is not notarised.
  Q="$HOME/Downloads/$APP.app"; mkdir -p "$HOME/Downloads"; ditto "/Applications/$APP.app" "$Q"
  xattr -w com.apple.quarantine "0083;$(printf %x "$(date +%s)");Safari;$(uuidgen)" "$Q"
  spctl -a -vv "$Q" 2>&1 | tee out/gatekeeper.txt; (open "$Q" >> out/gatekeeper.txt 2>&1 &) # "open" itself waits as long as the warning is on the screen
  sleep 8; screencapture -x out/40-gatekeeper.png; pkill -x open
fi
python - <<'PY' >> "$GITHUB_STEP_SUMMARY"
import json
r = json.load(open("out/results.json"))
print(f"### {r['shell']} on {r['platform']}\n\n| step | result | note |\n|---|---|---|")
for k, v in r["steps"].items(): print(f"| {k} | {'ok' if v['ok'] else 'FAIL'} | {(v.get('note') or '').replace('|', '/')[:300]} |")
print("\n```json\n" + json.dumps(r["data"], indent=1)[:6000] + "\n```")
PY
