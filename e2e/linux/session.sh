#!/bin/bash
# A small X11 desktop for one command: virtual screen, window manager, session bus, settings.
# Needs xvfb openbox xdotool xclip x11-utils x11-xserver-utils imagemagick dbus-x11, see .github/workflows/e2e.yml.
# Every desktop brings desktop-file-utils as well; without it the system does not know which program opens which file.
# Usage: session.sh COMMAND...   SCREEN=1600x1000x24 is the default size.
set -u
export DISPLAY=:97 XDG_RUNTIME_DIR=$(mktemp -d) XDG_CURRENT_DESKTOP=GNOME GTK_THEME=
unset GTK_THEME WAYLAND_DISPLAY
# Without a choice of backend the portal offers no settings, and no app learns about dark mode.
P=${XDG_CONFIG_HOME:-$HOME/.config}/xdg-desktop-portal; mkdir -p "$P"; [ -f "$P/portals.conf" ] || printf '[preferred]\ndefault=gtk\n' > "$P/portals.conf"
Xvfb $DISPLAY -screen 0 "${SCREEN:-1600x1000x24}" +extension GLX +extension RANDR -nolisten tcp >/dev/null 2>&1 & X=$!
for _ in $(seq 50); do xdpyinfo >/dev/null 2>&1 && break; sleep 0.1; done
# The session bus starts after the display exists: portals are started by the bus and inherit its environment.
xsetroot -solid '#4a5a63' 2>/dev/null; openbox >/dev/null 2>&1 & O=$!
sleep 1; dbus-run-session -- "$@"; code=$?
kill $O $X 2>/dev/null; exit $code
