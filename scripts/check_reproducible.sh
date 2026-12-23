#!/bin/bash
# Two clean builds of the same artifact must be byte-identical (M201, ADR-0270).
#
# The recipe the roadmap asks for: the pinned toolchain (rust-toolchain.toml),
# the lockfile (--locked), no incremental state, and path remapping so the
# checkout's absolute path never leaks into the binary. Two separate target
# directories make the builds independent.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK=$(mktemp -d "${TMPDIR:-/tmp}/alacer-repro.XXXXXX")
trap 'rm -rf "$WORK"' EXIT
export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-1700000000}
export CARGO_INCREMENTAL=0
# Remap both the checkout and the target dir: neither path may reach the artifact.
REMAP="--remap-path-prefix=$ROOT=/src"
for run in a b; do
  CARGO_TARGET_DIR="$WORK/$run" RUSTFLAGS="$REMAP --remap-path-prefix=$WORK/$run=/target" \
    cargo build --locked --release -p alacer --example counter --manifest-path "$ROOT/Cargo.toml" >/dev/null 2>&1
done
A=$(sha256sum "$WORK/a/release/examples/counter" | cut -d' ' -f1)
B=$(sha256sum "$WORK/b/release/examples/counter" | cut -d' ' -f1)
echo "run a: $A"
echo "run b: $B"
if [ "$A" != "$B" ]; then
  echo "NOT REPRODUCIBLE: the two builds differ" >&2
  exit 1
fi
echo "reproducible: the two builds are byte-identical"
