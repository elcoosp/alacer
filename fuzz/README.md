# alacer-fuzz

The cargo-fuzz scaffold for Alacer (M160, G14, ADR-0165). It is its own
workspace, deliberately outside the Alacer workspace (the root manifest
excludes it), so it builds on nightly with sanitizer flags while the
workspace stays on stable.

```
fuzz/
  Cargo.toml
  fuzz_targets/rsx_reconcile.rs   M160: the view layer's reconcile
  fuzz_targets/edit_canon.rs      M172: the editing canon vs a reference model
  fuzz_targets/inspect_wire.rs   M173: the inspector's client-facing parsers
  fuzz_targets/alc_replay.rs     M179: the .alc replay parser
  fuzz_targets/journal_equivalence.rs  M171: partial vs full render
  fuzz_targets/incremental_layout.rs  M170: layout dirty propagation vs a full rebuild
  corpus/journal_equivalence/    journal mutation programs
  corpus/rsx_reconcile/          one seed per blessed M1 scenario
  corpus/edit_canon/             small editing op programs
  corpus/inspect_wire/           documented protocol examples, valid and malformed
  corpus/alc_replay/             .alc fixtures, malformed and newer-version files
  corpus/incremental_layout/     bounded layout mutation programs
```

## The rsx_reconcile target

`rsx_reconcile` fuzzes the real `rsx!` reconcile path (M160, hardened by
M174): the input bytes decode into a bounded churn script of randomly
nested keyed view frames, each accepted frame patches the retained tree
through `alacer_view::ViewRoot::update`, and the target fails when

- the patched tree's a11y snapshot diverges from a fresh mount of the same
  view (structure, order, identity, props and the words they carry),
- the keyed sibling order differs, or
- the keyed ops fail to transform the old key list into the new one
  (`apply(old, reconcile(old, new)) == new`), at every nested list.

A frame whose sibling list repeats a key is the keyed contract's documented
refusal: `reconcile_checked` names it, the oracle records it, and it never
reaches the debug assertion or a patch.

The shared decoder and oracle live in
`alacer-testing::rsx_seed` (`crates/alacer-testing/src/rsx_seed.rs`), so
the fuzz target and the exit-criteria suites drive exactly the same
invariant.

## Run it locally

Nightly is required for the sanitizer flags:

```sh
cd fuzz
cargo +nightly-2026-12-06 fuzz run --target aarch64-apple-darwin rsx_reconcile -- -max_total_time=60
```

Drop `--target` on a host whose default target matches its architecture
(for example Linux x86_64). A quick pass without the wall clock:

```sh
cargo +nightly-2026-12-06 fuzz run rsx_reconcile -- -runs=1000
```

A crash leaves its input in `fuzz/artifacts/rsx_reconcile/`; reproduce it
with `cargo fuzz run rsx_reconcile artifacts/rsx_reconcile/<file>`.

## The seed corpus

The blessed M1 snapshots (`crates/alacer-testing/blessed/m1_*.png`) are
the testing harness's 37 blessed scenarios. They are pixels, not view
trees, so a seed is the scenario's name folded into bytes rather than a
copy of the image: `corpus_seed(name)` in
`crates/alacer-testing/src/rsx_seed.rs` is FNV-1a over the name spelled as
the `ARX1` magic plus six rotated words. One seed per snapshot keeps the
linkage checkable, and the M160 suite asserts both the naming and the
bytes.

The payload decodes to a bounded churn program: an opening list of
recursively nested keyed elements (up to four levels, 24 nodes and twelve
children per list), then four-byte steps (insert, remove, move, replace the
element, rewrite the text, rotate, duplicate a key, swap two elements) that
may target any nested list, each step a frame, capped at ten frames. Keys
are dense and unique per sibling list except when a step deliberately
duplicates one: that frame is refused by name. Nested keyed children
inside keyed children make the recursive LIS path the common case.

libFuzzer appends its discoveries to `corpus/rsx_reconcile/` while it
runs. Remove the hash-named files before committing so the corpus stays
the 37 named seeds.

## The inspect_wire target (M173)

`inspect_wire` fuzzes the inspector's client-facing parsers: the
WebSocket frame reader and the JSON control parse. The input decodes as
one seed (`alacer_testing::inspect_wire`): `AIW1`, one mode byte (0 = a
JSON control payload, 1 = a raw WebSocket stream), then the payload. A
raw stream is fed through `alacer_inspect::server::feed_client_bytes`
and decoded with `parse_client_frame`; each text frame's payload is
parsed as `alacer_inspect::wire::ClientMessage`. The target asserts the
roadmap row's invariants on every input:

- no panic;
- no unbounded allocation: the frame buffer never past
  `MAX_CLIENT_FRAME`, a declared length above `MAX_CLIENT_PAYLOAD` is
  refused before any payload vector exists;
- every malformed input is a named refusal (`InvalidData` with a reason,
  a `serde` error, or the non-finite-ask violation);
- a valid control re-encodes and parses back to an equal value.

The corpus is built from the documented protocol examples in
`docs/inspector-protocol.md`: every client control, masked text/ping/close
frames carrying them, and the malformed cases the rules name (unknown
kind, unknown tier, `null` and non-finite coordinates, negative cursor,
overflowing node id, wrong arity, truncated JSON, truncated frame,
oversized length prefix, invalid UTF-8, empty text, unknown opcode, two
frames in one stream).

## The alc_replay target (M179)

`alc_replay` fuzzes the `.alc` record/replay parser (`Recording::parse` and
its replay path). The input bytes are a candidate `.alc` payload. The
shared driver (`alacer_testing::alc_replay`) asserts that arbitrary bytes
never panic, that a header declaring any schema other than the supported
one is refused by version as the named
`RecordingRefusal::UnsupportedSchema` (before its steps parse), and that a
valid recording round-trips exactly and replays deterministically (two
replays end in the same accessibility tree; a replay that no longer
resolves is contained, because it is a failing regression test by design).

The corpus carries the committed `todo.alc`, an empty recording, a
schema-2 file, a schema-2 file with an unknown step kind, malformed JSON,
a coordinate-only session, and a non-finite number. See ADR-0180 and
`docs/production/bug-report-as-test.md`.

## The incremental_layout target (M170)

`incremental_layout` fuzzes the real layout engine's dirty propagation
against a full-rebuild oracle. The input decodes into a bounded program of
layout mutations (`alacer_testing::incremental_layout`): insert, remove and
reorder children, restyle a node, rewrite a text leaf, resize the viewport.
Every step is applied to a mounted persistent tree through
`alacer_layout::LayoutHost` with only the touched nodes marked dirty, then
the same logical tree is rebuilt in a fresh arena and engine. The target
fails when any node's absolute box differs beyond the documented
`GEOMETRY_EPSILON` (0.01 px), when a node has no bounds, or when the
persistent Taffy tree outgrows the live scene. The corpus holds a mixed
sequence covering all six operation kinds, a single insert, and a resize.

## CI

The G14 job installs cargo-fuzz, runs each target for 60 seconds, and fails
on a crash. The job snippet is carried by ADR-0165 (and ADR-0177 for
`inspect_wire`); `.github/workflows/ci.yml` is wired when the gate lands.

## The edit_canon target (M172)

`edit_canon` fuzzes the editing canon: the bytes decode into a bounded
program of insert/delete/selection/word-hop/clipboard/undo/redo/IME
operations, driven through the real text input against an independent
reference model (a plain string plus a UTF-16 selection). After every step
it asserts that the text and selection equal the model, that every
endpoint is in bounds and on a scalar boundary, that word hops land on UAX
#29 boundaries, that the clipboard round-trips, and that undo/redo is
involutive. The decoder, model and oracle live in
`alacer-testing::edit_canon`.

The harness loads the system font database and runs under AddressSanitizer,
which keeps per-input allocations resident: the default 2 GB RSS limit is
reached by the harness, not by a leak (a plain process plateaus flat). Run
with `-rss_limit_mb=8192`:

```sh
cargo fuzz run edit_canon -- -max_total_time=60 -rss_limit_mb=8192
```

## The journal_equivalence target (M171)

`journal_equivalence` fuzzes the scene journal's damaged partial repaint
against a full render of the same scene. The input bytes decode into a
bounded mutation program (`alacer_testing::journal_equivalence`): each
six-byte op adds, removes, restyles, transforms, re-clips or reorders one
retained node layer (or transforms and fades it), applied through the
public `SceneJournal` seam. After every op the damage is the union of the
touched layer's old and new primitive extents, merged by the real damage
model, and the repaint of exactly those regions must be pixel-equal to a
full render of the same snapshot.

Both present paths that work headlessly are driven:

- the **software** path always (`SoftwareRenderer`'s partial repaint onto a
  persistent framebuffer, versus `SoftwareRenderer::render`);
- the **`wgpu_headless`** path when the `gpu` feature is on (the default).
  wgpu has no scissored present, so the GPU oracle is the damage's coverage
  proof: outside the snapped damage regions the previous and the new GPU
  frame are byte-identical. A host with no headless adapter prints
  `GPU leg skipped` and returns; the software leg still ran.

The decoder is bounded: at most 24 ops, 6 live layers, 3 primitives per
commit, and every coordinate is clamped into a finite range around the
160×120 viewport. The corpus carries a layer churn, a style cycle, a
translate-and-clip program, a single-op seed and one longer mixed program;
libFuzzer's discoveries are hash-named files to delete before committing.

The software oracle compares bytes exactly. That exactness found a real
renderer divergence: the old scissor was a tiny-skia mask stage, and the
masked raster pipeline rounds anti-aliased coverage one channel unit away
from the unmasked full render even when the mask is fully opaque.
`SoftwareRenderer::render_partial` now draws the region's primitives into a
full-frame scratch target at their absolute coordinates with no scissor
mask and copies the region's rows back, so the repainted pixels are the
full render's bytes (ADR-0183).
