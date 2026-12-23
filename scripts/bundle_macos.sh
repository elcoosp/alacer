#!/bin/bash
# Builds a .app bundle for the counter example (M224, ADR-0272).
#
#   scripts/bundle_macos.sh [output-dir]
#
# A bundle is a directory contract: Contents/MacOS/<executable>,
# Contents/Info.plist (the identity and the a11y usage description) and
# Contents/Resources. Signing and notarization are human steps - the
# runbook is docs/production/macos-bundle.md.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
APP_NAME=${APP_NAME:-Alacer Counter}
EXECUTABLE=${EXECUTABLE:-alacer-counter}
OUT=${1:-$ROOT/target/macos/$APP_NAME.app}
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)

cargo build --release -p alacer --example counter --manifest-path "$ROOT/Cargo.toml"
BIN=$ROOT/target/release/examples/counter
[ -x "$BIN" ] || { echo "missing $BIN" >&2; exit 1; }

rm -rf "$OUT"
mkdir -p "$OUT/Contents/MacOS" "$OUT/Contents/Resources"
cp "$BIN" "$OUT/Contents/MacOS/$EXECUTABLE"
sed -e "s/@APP_NAME@/$APP_NAME/g" \
    -e "s/@EXECUTABLE@/$EXECUTABLE/g" \
    -e "s/@BUNDLE_ID@/counter/g" \
    -e "s/@VERSION@/$VERSION/g" \
    "$ROOT/scripts/macos/Info.plist" > "$OUT/Contents/Info.plist"
echo "bundled $OUT (version $VERSION)"
echo "next (human): codesign --force --options runtime --sign 'Developer ID Application: ...' '$OUT'"
