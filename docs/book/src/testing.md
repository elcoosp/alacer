# Testing as a product

The testing harness ships as `alacer-testing` and is re-exported as
`alacer::testing`. It runs the **real** pipeline with a software rasterizer:
the ten passes, the scene journal, and the AccessKit sink, no mock renderer.
That is axiom A4, and it is why a headless test can trust what it sees.

The kit:

- **`TestHarness`** mounts a widget tree and drives input, ticks, and
  queries against the a11y tree.
- **Snapshots** are golden PNG renders and recorded tree states. `BLESS=1`
  regenerates them, and blessing is a reviewed act, never a silent
  overwrite.
- **Record/replay** captures a session as `.alc` and replays it
  deterministically.
- **Per-milestone exit suites** live in `crates/alacer-testing/tests/mNNN_exit_criteria.rs`.
  Each milestone's exit gate is a test file, and its scope ADR names it.
- **The corpus** is the benchmark contract: a new criterion case ships its
  baseline and its regression gate in the same commit.

```sh
cargo test --workspace              # headless, real pipeline, software raster
cargo test -p alacer-testing        # the harness and every milestone suite
BLESS=1 cargo test -p alacer-testing # regenerate reviewed snapshots
```

Read
[architecture §13.4 (testing as a product)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#134-testing-as-a-product-alacer-testing-day-one)
and the bug-report-to-test workflow in
[`docs/production/bug-report-as-test.md`](https://github.com/elcoosp/alacer/blob/main/docs/production/bug-report-as-test.md).
