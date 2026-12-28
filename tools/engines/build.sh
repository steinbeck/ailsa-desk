#!/bin/sh
# SPDX-License-Identifier: MIT
# Build and pack the engines for the machine this runs on. Linux builds happen inside the pinned container.
#   tools/engines/build.sh <macos-arm64|windows-x86_64|linux-x86_64> [work folder] [output folder]
set -eu
target=$1
cd "$(dirname "$0")/../.."
work=${2:-target/engines}
out=${3:-$work/dist}
python=${PYTHON:-python3}
mkdir -p "$work" "$out"
"$python" tools/engines/engines.py fetch --target "$target" --work "$work"
if [ "$target" = linux-x86_64 ]; then
  image=$("$python" -c 'import json; print(json.load(open("third_party/engines.lock.json"))["toolchains"]["linux-x86_64"]["image"])')
  docker run --rm --network none -u "$(id -u):$(id -g)" -v "$PWD:/repo:ro" -v "$(cd "$work" && pwd):/work" -w /repo "$image" \
    /opt/python/cp312-cp312/bin/python tools/engines/engines.py build --target "$target" --work /work
else
  "$python" tools/engines/engines.py build --target "$target" --work "$work"
fi
"$python" tools/engines/engines.py pack --target "$target" --work "$work" --out "$out"
