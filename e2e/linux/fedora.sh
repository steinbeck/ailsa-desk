#!/bin/bash
# The rpm on a fresh Fedora: installs it, solves the example in the app as an ordinary person, removes it, looks for leftovers.
# Runs as root inside a container, see .github/workflows/e2e.yml:
#
#   fedora.sh <repository> <folder with the packages> <folder for the results>
#
# A virtual screen with a window manager, not the desktop of Fedora: how the app looks there is not shown, and the dialogs of
# the system are left out.
set -uo pipefail
repository=$1 packages=$2 results=$3
. /etc/os-release
echo "$PRETTY_NAME"
bad=0
fail() { echo "FAIL  $*"; bad=1; }

useradd -m tester
dnf install -y -q "$packages"/Ailsa-Desk-*.rpm > /tmp/install.txt 2>&1 || { tail -20 /tmp/install.txt; exit 1; }
rpm -q ailsa-desk || exit 1
rpm -ql ailsa-desk | grep -q '/\.build-id/' && fail "the package brings links that every app with this Electron would bring"

# Only what the package itself asked for is there so far.
core=/opt/Ailsa-Desk/resources/bin/ailsa-desk-core
"$core" --version || fail "the core does not start"
missing=$(find /opt/Ailsa-Desk -type f -perm -u+x -exec ldd {} + 2> /dev/null | grep "not found" | sort -u)
[ -z "$missing" ] || fail "libraries are missing: $missing"

# The type of our projects and its icon.
echo > /tmp/probe.ailsadesk
gio info -a standard::icon /tmp/probe.ailsadesk | grep -q "standard::icon: application-x-ailsa-desk-project" \
  && [ -f /usr/share/icons/hicolor/48x48/mimetypes/application-x-ailsa-desk-project.png ] || fail "a project has no icon of its own"

# Now the tools of the test.
dnf install -y -q nodejs npm python3 xorg-x11-server-Xvfb openbox xdotool xclip xdpyinfo xsetroot ImageMagick dbus-daemon \
  > /tmp/tools.txt 2>&1 || { tail -20 /tmp/tools.txt; exit 1; }
node "$repository/desktop/check-engines.mjs" /opt/Ailsa-Desk/ailsa-desk || fail "the engines are not the ones their list names"
work=/home/tester/work
mkdir "$work" && cp -r "$repository/e2e" "$repository/resources" "$work/" && chown -R tester "$work"
su tester -c "cd $work && npm ci --prefix e2e --no-audit --no-fund --silent \
  && NO_DIALOGS=1 e2e/linux/session.sh node e2e/run.mjs --app /opt/Ailsa-Desk/ailsa-desk --out /home/tester/results --only 03" || fail "solving the example"
mkdir -p "$results" && cp -r /home/tester/results/. "$results/"

dnf remove -y -q ailsa-desk > /tmp/remove.txt 2>&1 || fail "removing: $(tail -5 /tmp/remove.txt)"
# The database of file types keeps its entry until it is made anew, which the next package with a file type does.
update-mime-database /usr/share/mime
left=$(find / -xdev \( -path /proc -o -path /home -o -path /tmp -o -path /var/cache -o -path "$repository" -o -path "$packages" \
  -o -path "$results" \) -prune -o -iname '*ailsa-desk*' -print 2> /dev/null)
[ -z "$left" ] && echo "nothing left" || fail "left behind: $left"
exit $bad
