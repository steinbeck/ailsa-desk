#!/bin/bash
# Does Squirrel.Mac accept a self-signed certificate that stays the same between versions?
# Signs the ad hoc builds again with a throwaway certificate and writes a second update folder.
# Usage: resign-macos.sh APP_0.0.1 APP_0.0.2 OUT_DIR
set -euo pipefail
T=$(mktemp -d); K=$T/spike.keychain-db; mkdir -p "$3/feed/builtin"
cat > "$T/c.cnf" <<C
[req]
distinguished_name=d
x509_extensions=e
prompt=no
[d]
CN=Spike Self Signed
[e]
keyUsage=critical,digitalSignature
extendedKeyUsage=critical,codeSigning
basicConstraints=critical,CA:false
C
/usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 30 -config "$T/c.cnf" -keyout "$T/k.pem" -out "$T/c.pem" 2>/dev/null
/usr/bin/openssl pkcs12 -export -inkey "$T/k.pem" -in "$T/c.pem" -out "$T/c.p12" -passout pass:spike
security create-keychain -p spike "$K"; security set-keychain-settings "$K"; security unlock-keychain -p spike "$K"
security import "$T/c.p12" -k "$K" -P spike -T /usr/bin/codesign >/dev/null
security set-key-partition-list -S apple-tool:,apple: -s -k spike "$K" >/dev/null
security list-keychains -d user -s "$K" $(security list-keychains -d user | tr -d '"')
security find-identity -p codesigning "$K"
H=$(security find-identity -p codesigning "$K" | sed -n 's/.*) \([0-9A-F]\{40\}\) .*/\1/p' | head -1)
for a in "$1" "$2"; do
  codesign --force --deep --sign "$H" --keychain "$K" "$a"
  codesign --verify --deep --strict "$a" && codesign -d -r- "$a" 2>&1 | tail -1
done
ditto -c -k --keepParent "$1" "$3/spike-electron-0.0.1-selfsigned.zip"
Z=spike-electron-0.0.2-selfsigned.zip; ditto -c -k --keepParent "$2" "$3/feed/builtin/$Z"
S=$(openssl dgst -sha512 -binary "$3/feed/builtin/$Z" | base64 | tr -d '\n')
printf "version: 0.0.2\nfiles:\n  - url: %s\n    sha512: %s\n    size: %s\npath: %s\nsha512: %s\nreleaseDate: '2026-12-28T00:00:00.000Z'\n" "$Z" "$S" "$(stat -f %z "$3/feed/builtin/$Z")" "$Z" "$S" > "$3/feed/builtin/latest-mac.yml"
rm -rf "$T"
