#!/usr/bin/env bash
# Runs a command in a network of its own that leads nowhere, and fails if anything in it tried to get out.
#
#   sudo e2e/linux/alone.sh <folder for the record> <command> [arguments]
#
# Whatever is started there, the shell, the core, Python, the engines, sees an ordinary computer with an address and a name
# server. Every packet that would leave it ends in the record instead. First a program that does ask for something is run, to
# show that the record would see it. The command runs as the user who called sudo.
set -euo pipefail

out=$(realpath -m "$1")
shift
user=${SUDO_USER:?call this with sudo}
net=ailsa-alone
mkdir -p "$out"

ip netns add "$net"
mkdir -p "/etc/netns/$net"
echo "nameserver 10.20.30.1" > "/etc/netns/$net/resolv.conf"
trap 'ip netns delete "$net"; rm "/etc/netns/$net/resolv.conf"; rmdir "/etc/netns/$net"' EXIT
ip -n "$net" link set lo up
# A device without a cable: it takes every packet, and nobody answers.
ip -n "$net" link add out type dummy
ip -n "$net" address add 10.20.30.2/24 dev out
ip -n "$net" -6 address add fd00:20:30::2/64 dev out nodad
ip -n "$net" link set out up
ip -n "$net" route add default via 10.20.30.1 dev out
ip -n "$net" -6 route add default via fd00:20:30::1 dev out

# As the user, and without the name service of the computer outside, which could be reached through a file. The settings for
# names are often a link into its folder, so they are put there again.
inside() {
  ip netns exec "$net" bash -c '
    if [ -d /run/systemd/resolve ]; then
      mount -t tmpfs none /run/systemd/resolve
      for file in resolv.conf stub-resolv.conf; do cp "$0" "/run/systemd/resolve/$file"; done
    fi
    exec setpriv --reuid "$1" --regid "$2" --init-groups "${@:3}"' \
    "/etc/netns/$net/resolv.conf" "$(id -u "$user")" "$(id -g "$user")" \
    env HOME="$(getent passwd "$user" | cut -d: -f6)" USER="$user" LOGNAME="$user" "$@"
}

record() {
  ip netns exec "$net" tcpdump -i out -n -U -Z root -w "$1" 2> "$1.log" &
  recorder=$!
  for _ in $(seq 100); do grep -q "listening on" "$1.log" && return; sleep 0.1; done
  echo "the record does not start: $(cat "$1.log")" >&2
  exit 1
}

stop() {
  sleep 1
  kill -INT "$recorder"
  wait "$recorder" || true
}

# Lines "<seconds since 1970> <host>": from then on a person had agreed to talk to this host. The flow that says yes adds one.
export AGREED="$out/agreed.txt"
install -o "$user" -m 644 /dev/null "$AGREED"

# What the system itself says about its own address is not asked by any program.
seen() {
  { tcpdump -n -tt -r "$1" 'not icmp6 and not igmp' 2> /dev/null || true; } | awk -v agreed="$AGREED" '
    BEGIN { while ((getline line < agreed) > 0) { split(line, part, " "); since[part[2]] = part[1] } }
    { for (host in since) if ($1 + 0 >= since[host] + 0 && index($0, "? " host ". ")) next; print }'
}

record "$out/control.pcap"
inside timeout 2 getent ahosts example.org > /dev/null || true
inside timeout 2 bash -c 'exec 3<> /dev/tcp/192.0.2.1/443' 2> /dev/null || true
stop
if ! seen "$out/control.pcap" | grep -q "10.20.30.1.53" || ! seen "$out/control.pcap" | grep -q "192.0.2.1.443"; then
  echo "the record misses what a program asks for; it proves nothing" >&2
  seen "$out/control.pcap" >&2
  exit 1
fi

record "$out/network.pcap"
code=0
inside "$@" || code=$?
stop
found=$(seen "$out/network.pcap")
if [ -n "$found" ]; then
  echo "Something left the computer unasked:" >&2
  echo "$found" | head -50 >&2
  exit 1
fi
echo "Nothing tried to leave the computer; the control was seen."
exit "$code"
