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
  corpus/rsx_reconcile/          one seed per blessed M1 scenario
  corpus/edit_canon/            small editing op programs
```

## The targets

### `rsx_reconcile`

`rsx_reconcile` fuzzes the real `rsx!` reconcile path: the input bytes
decode into a churn script of keyed view frames, each frame patches the
retained tree through `alacer_view::ViewRoot::update`, and the target
fails when

- the patched tree's a11y snapshot diverges from a fresh mount of the same
  view (structure, order, identity, props and the words they carry), or
- the keyed ops fail to transform the old key list into the new one
  (`apply(old, reconcile(old, new)) == new`).

The shared decoder and oracle live in
`alacer-testing::rsx_seed` (`crates/alacer-testing/src/rsx_seed.rs`), so
the fuzz target and the M160 exit-criteria suite drive exactly the same
invariant.

### `edit_canon`

`edit_canon` (M172, ADR-0176) fuzzes the editing canon: the input bytes
decode into a bounded program of insert/delete, caret and selection moves,
word motions, select-all, copy/cut/paste through the in-memory clipboard
seam, undo/redo, and IME preedit commit/cancel. Each op is driven against
a real `TextInput` through the headless harness and compared after every
step with an independent reference model (a plain `String` + UTF-16
selection + its own journal, clipboard and hop arithmetic).

The shared decoder, model and oracle live in
`alacer-testing::edit_canon` (`crates/alacer-testing/src/edit_canon.rs`),
so the target and the M172 exit-criteria suite drive exactly the same
invariant. Every step asserts: the text equals the model, the reported
selection is in bounds and on scalar boundaries (and drops while an IME
preedit composes), word hops land on UAX #29 boundaries, the clipboard
round-trips, and undo/redo restores what it consumed.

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

`edit_canon` builds the harness (and so loads the system font database)
once per input, which AddressSanitizer keeps resident. Run it with a
raised RSS limit:

```sh
cargo +nightly-2026-12-06 fuzz run --target aarch64-apple-darwin edit_canon -- -max_total_time=60 -rss_limit_mb=8192
```

A crash leaves its input in `fuzz/artifacts/<target>/`; reproduce it with
`cargo fuzz run <target> artifacts/<target>/<file>`.

## The seed corpus

The blessed M1 snapshots (`crates/alacer-testing/blessed/m1_*.png`) are
the testing harness's 37 blessed scenarios. They are pixels, not view
trees, so a seed is the scenario's name folded into bytes rather than a
copy of the image: `corpus_seed(name)` in
`crates/alacer-testing/src/rsx_seed.rs` is FNV-1a over the name spelled as
the `ARX1` magic plus six rotated words. One seed per snapshot keeps the
linkage checkable, and the M160 suite asserts both the naming and the
bytes.

The payload decodes to a churn program: an opening keyed child list, then
four-byte steps (insert, remove, move, replace the element, rewrite the
text, rotate), each step a frame, capped at ten frames and twelve children.
Every child is keyed and unique within its sibling list, so the retained
tree always takes the keyed LIS path; nested `row` children exercise the
nested keyed path too.

libFuzzer appends its discoveries to `corpus/rsx_reconcile/` while it
runs. Remove the hash-named files before committing so the corpus stays
the 37 named seeds.

`corpus/edit_canon/` holds small op programs drawn from the editing
contract's scenarios (the full editing story, the word hops, clipboard +
undo, the IME composition and the preedit gate). The M172 suite asserts the
committed files carry exactly the programs `edit_canon::corpus()` declares;
regenerate them with `ALACER_WRITE_EDIT_CORPUS=1`. Clean libFuzzer's
hash-named discoveries the same way before committing.

## CI

The G14 job installs cargo-fuzz, runs the target for 60 seconds, and fails
on a crash. The job snippet is carried by ADR-0165 and the M160 report;
`.github/workflows/ci.yml` is wired when the gate lands.
