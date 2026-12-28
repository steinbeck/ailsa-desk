#!/bin/bash
# A small X11 desktop for one command: virtual screen, window manager, session bus, settings.
# Usage: session.sh COMMAND...   SCREEN=1600x1000x24 is the default size.
set -u
if [ -z "${INNER:-}" ]; then exec env INNER=1 dbus-run-session -- "$0" "$@"; fi
export DISPLAY=:97 XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR:-$(mktemp -d)} XDG_CURRENT_DESKTOP=GNOME GTK_THEME=
unset GTK_THEME WAYLAND_DISPLAY
Xvfb $DISPLAY -screen 0 "${SCREEN:-1600x1000x24}" +extension GLX +extension RANDR -nolisten tcp >/dev/null 2>&1 & X=$!
for _ in $(seq 50); do xdpyinfo >/dev/null 2>&1 && break; sleep 0.1; done
xsetroot -solid '#4a5a63' 2>/dev/null; openbox >/dev/null 2>&1 & O=$!
sleep 1; "$@"; code=$?
kill $O $X 2>/dev/null; exit $code
