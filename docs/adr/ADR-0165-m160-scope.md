# ADR-0165: M160 scope — the cargo-fuzz scaffold and the `rsx_reconcile` target

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M160 (release train R0)
- **Companion suite:** `crates/alacer-testing/tests/m160_exit_criteria.rs`
- **Companion oracle:** `crates/alacer-testing/src/rsx_seed.rs`
- **Fuzz crate:** `fuzz/` (`fuzz_targets/rsx_reconcile.rs`)

## Decision

The roadmap's robustness exit names cargo-fuzz targets among the CI-gated
proofs, and G14 is their contract: each target runs 60 seconds, no crash.
M160 lands the scaffold the later targets (M170 layout, M171 render, M172
edit canon, M173 inspector wire, M174 the hardened reconcile) build on,
and its first target is the one this milestone owns: the view layer's
keyed reconciliation.

**The crate.** `fuzz/` is a cargo-fuzz crate in the standard layout:

```
fuzz/Cargo.toml                  [package.metadata] cargo-fuzz = true, [workspace]
fuzz/fuzz_targets/rsx_reconcile.rs
fuzz/corpus/rsx_reconcile/       one seed per blessed M1 scenario
```

It declares its own `[workspace]` and the Alacer root manifest excludes
it, so the nightly sanitizer build never joins the stable workspace. The
one dependency is `libfuzzer-sys` plus the harness crate
(`alacer-testing`) that owns the shared decoder and oracle.

**The target.** `rsx_reconcile` fuzzes the real path, not a lookalike: the
input bytes decode into a churn script of keyed `rsx!` frames, each frame
patches a retained tree through `alacer_view::ViewRoot::update` over the
default element registry, and every frame asserts the §6.4 equivalence
property:

- the patched tree's a11y snapshot equals a fresh mount of the same view;
- `apply(old, reconcile(old, new)) == new` at every keyed sibling list.

The tree is bounded (ten frames, twelve children) so one input stays a
fast unit, and every child is keyed and unique within its sibling list, so
the retained tree always takes the keyed LIS path. Nested `row` children
exercise the nested keyed path. No panic is the first invariant; no
divergence is the second.

**Geometry is not this target's oracle.** The a11y comparison drops
`TreeNode::bounds`: bounds are the layout tier's contract, and M170's
`incremental_layout` target owns the dirty-propagation-vs-rebuild geometry
oracle. This target owns identity, structure, order, props and the words
they carry. Scoping it this way is not a tolerance: it keeps each target's
invariant owned by the milestone that can explain a failure. (Running the
corpus through the oracle did surface a childless-root bounds difference
between a patch and a rebuild; it is recorded here for M170 rather than
hidden by a threshold.)

**The corpus.** The harness's blessed scenarios are the source: the M1
corpus is 37 named `rsx!` scenes blessed as PNGs. Because a blessed file
is pixels, a seed is generated from the scenario's name, not copied from
the image: `corpus_seed(name)` is FNV-1a over the name spelled as the
`ARX1` magic plus six rotated words. One seed per `m1_*.png`, named after
its snapshot. The M160 suite asserts the one-to-one naming and the exact
bytes, so the corpus's provenance is checkable, not folklore.

**The CI gate (G14).** The job installs cargo-fuzz and runs the target for
60 seconds, failing on any crash:

```yaml
  fuzz-smoke:
    name: fuzz smoke (G14, M160)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@nightly
      - uses: taiki-e/install-action@cargo-fuzz
      - run: cargo fuzz run rsx_reconcile -- -max_total_time=60
        working-directory: fuzz
```

On the recorded Apple Silicon host the 60-second run completed 12,484
executions with no crash. The exact count is not a contract; the exit is.

## Consequences

- The later fuzz rows add targets to one crate instead of re-scaffolding:
  a target is a `[[bin]]`, its corpus a directory, its oracle a shared
  module.
- The oracle is shared code, not a test-only copy: the fuzz target and the
  M160 suite decode the same bytes and assert the same invariant, so a
  seed's meaning cannot drift between them.
- A new frame operation is a coordinated change by construction: the
  decoder, the apply step and the corpus generator live in one module and
  the suite drives every committed seed.
- **Not done here.** No CI workflow edit (`.github/workflows/ci.yml` is
  wired when the gate lands; the snippet above is the contract). No
  ratchet or status update. No layout oracle: the geometry leg is M170's,
  as recorded above. No mutation of the corpus during a run is committed;
  libFuzzer's discoveries are cleaned before each commit.
