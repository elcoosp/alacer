# Claims register

Every product claim the README makes, mapped to where it is written, whether
it is proven, and what proves it. This ledger is the honesty contract of
M157 (`docs/roadmap-production.md`): a claim is either **verified** by a
repo artifact, or labelled **UNMEASURED** / **UNVERIFIED** with the reason.
Silence is not an option and neither is an unlabelled number.

The roadmap's own state claims (which milestone is done) live in the
ratchet, `docs/roadmap-production.toml`; this register tracks what the
project says it *is*, `scripts/check_claims.py` validates it in CI.

- **Verified**: the evidence paths exist and carry the claim.
- **UNMEASURED**: true by construction or source, but no measurement was run
  for it here (the reason names what would measure it).
- **UNVERIFIED**: could not be checked from this repository (the reason
  names what would verify it).

## Coverage

Every `##` section of the README appears here; `check_claims.py` refuses a
section without a row.

| Source | Section | Claims |
| --- | --- | --- |
| README.md | Quickstart | C003–C012 |
| README.md | Features | C013–C026 |
| README.md | Performance | C027–C034 |
| README.md | How it works | C035–C039 |
| README.md | Accessibility | C040–C045 |
| README.md | The Causality inspector | C046–C050 |
| README.md | Usage | C051–C055 |
| README.md | Examples | C056–C057 |
| README.md | Testing | C058–C060 |
| README.md | Status | C061–C066 |
| README.md | Learn more | C067–C071 |

## Ledger

| ID | Claim | Source | Status | Evidence |
| --- | --- | --- | --- | --- |
| C001 | Twelve crates, zero <code>unsafe</code>, 218 CI-gated benchmarks | README.md | verified | Cargo.toml benchmarks/baselines/baselines.json; 12 workspace members, `unsafe_code = "forbid"`, 218 recorded cases |
| C002 | proven cores — reactive_graph, taffy, parley, AccessKit, winit, wgpu — adopted as-is | README.md | verified | Cargo.toml |
| C003 | Requires Rust **1.99+** | README.md | verified | Cargo.toml rust-toolchain.toml |
| C004 | cargo run -p alacer --example counter | README.md | verified | crates/alacer/examples/counter.rs |
| C005 | A 360×200 window opens with a label and an _Increment_ button | README.md | verified | crates/alacer/examples/counter.rs; the example is built by CI |
| C006 | `ALACER_SOFTWARE=1` presents through softbuffer | README.md | verified | crates/alacer-platform/src/lib.rs |
| C007 | CI and the headless tests run this exact path: real pipeline, real event loop, no mock renderer | README.md | verified | crates/alacer-testing/src/lib.rs |
| C008 | cargo run -p alacer --example gallery | README.md | verified | crates/alacer/examples/gallery.rs |
| C009 | cargo run -p alacer --example counter_view | README.md | verified | crates/alacer/examples/counter_view.rs |
| C010 | cargo run -p alacer --example inspector_demo | README.md | verified | crates/alacer/examples/inspector_demo.rs |
| C011 | cargo test --workspace | README.md | verified | crates/alacer-testing/src/lib.rs |
| C012 | The full 144-example catalog lives in | README.md | verified | docs/examples.md crates/alacer/examples; 144 example files |
| C013 | Per-node `Change` masks (`STRUCTURE \| LAYOUT \| PAINT \| A11Y \| FOCUS`) | README.md | verified | crates/alacer-core/src/mask.rs |
| C014 | relayout is bounded by the dirty set (14.82× vs full rebuild at 10k nodes) | README.md | verified | benchmarks/baselines/baselines.json crates/alacer-layout/tests/w1_gate.rs |
| C015 | scrolling is translation-only, zero measure calls | README.md | verified | crates/alacer-layout/tests/w2_gate.rs |
| C016 | `role()` and `label()` are required trait methods | README.md | verified | crates/alacer-core/src/widget.rs |
| C017 | Updates ship as incremental AccessKit deltas | README.md | verified | crates/alacer-a11y/src/lib.rs |
| C018 | wgpu and tiny-skia/softbuffer render the same scene journal | README.md | verified | crates/alacer-render crates/alacer-platform |
| C019 | an equivalence fuzz pins partial repaints pixel-equal to full renders | README.md | verified | crates/alacer-testing/tests/partial_repaint_equivalence.rs |
| C020 | Hot reload, state intact. | README.md | verified | .github/workflows/ci.yml |
| C021 | The `hot-reload` feature swaps code via a `subsecond` binary patch | README.md | verified | Cargo.toml .github/workflows/ci.yml |
| C022 | The winit loop parks in `ControlFlow::Wait` between interactions | README.md | verified | crates/alacer-platform/src/lib.rs |
| C023 | a 50-event pointer storm routes as one coalesced dispatch (40.36×) | README.md | verified | benchmarks/baselines/baselines.json benchmarks/contracts.json |
| C024 | `unsafe_code = "forbid"` and `missing_docs = "deny"` workspace-wide | README.md | verified | Cargo.toml |
| C025 | clippy pedantic under `-D warnings` on every crate | README.md | verified | Cargo.toml .github/workflows/ci.yml |
| C026 | the crate layering DAG is CI-enforced | README.md | verified | scripts/check_dag.py .github/workflows/ci.yml |
| C027 | Measured on a declared rig (2-core Linux `x86_64`, rustc 1.99.1) | README.md | verified | benchmarks/rig.json |
| C028 | Incremental relayout — 10,000 nodes, 10% style churn | README.md | verified | crates/alacer-layout/tests/w1_gate.rs benchmarks/baselines/baselines.json |
| C029 | 10k-node churn vs egui 0.37, same host | README.md | verified | benchmarks/comparisons/results.json |
| C030 | 10k-node churn vs Masonry 0.4, same host | README.md | verified | benchmarks/comparisons/results.json |
| C031 | All 218 criterion cases are published baselines with budget contracts | README.md | verified | benchmarks/baselines/baselines.json benchmarks/contracts.json |
| C032 | the CI perf-contracts job fails on a same-host regression or an uncontracted bench | README.md | verified | scripts/check_perf_contracts.py .github/workflows/ci.yml |
| C033 | Comparison rows measure Alacer's _incremental relayout_ against each framework's _full frame/pass_ | README.md | verified | benchmarks/comparisons/results.json |
| C034 | The losses are published too: Masonry wins the text-jitter workload, and both competitors beat Alacer's full software-raster animation frame on this GPU-less rig. | README.md | verified | benchmarks/comparisons/results.json |
| C035 | The ten-pass pipeline then runs only what the masks demand | README.md | verified | docs/architecture.md crates/alacer-core/src/lib.rs |
| C036 | keyed children ride a longest-increasing-subsequence diff | README.md | verified | crates/alacer-view/src/lib.rs |
| C037 | Backends are true features: `backend-wgpu` and `backend-softbuffer` compile their own present paths | README.md | verified | crates/alacer-platform/Cargo.toml |
| C038 | a preference whose backend was compiled out refuses honestly at startup (`PlatformError::BackendUnavailable`) | README.md | verified | crates/alacer-platform/src/lib.rs |
| C039 | Twelve crates, one layered DAG | README.md | verified | Cargo.toml scripts/check_dag.py |
| C040 | `role()` and `label()` are `Widget` trait methods | README.md | verified | crates/alacer-core/src/widget.rs |
| C041 | Dirty nodes only; adapter activation answers with the full tree once, the steady state is the delta. | README.md | verified | crates/alacer-a11y/src/lib.rs |
| C042 | Caret and selection in UTF-16 units | README.md | verified | crates/alacer-core/src/events.rs |
| C043 | Values with ranges and steps, disabled/read-only/required/invalid states | README.md | verified | crates/alacer-a11y/src/lib.rs |
| C044 | The harness queries roles and names (`query(role).named(..)`), never widget internals. | README.md | verified | crates/alacer-testing/src/lib.rs |
| C045 | The full property-tier map, with its ADRs, lives in | README.md | verified | docs/architecture.md docs/adr |
| C046 | An opt-in seam records edge activations | README.md | verified | crates/alacer-inspect |
| C047 | serves at 127.0.0.1:9217 | README.md | verified | crates/alacer-inspect/src/attach.rs |
| C048 | Named refusals everywhere. | README.md | verified | crates/alacer-inspect |
| C049 | Rings stay quiet when nobody listens (the idle contract) | README.md | verified | crates/alacer-inspect |
| C050 | documented WebSocket protocol | README.md | verified | docs/inspector-protocol.md |
| C051 | The `rsx!` DSL compiles element trees into retained widgets | README.md | verified | crates/alacer-macro/src/lib.rs |
| C052 | elements, props, interpolated text, `key:`, `for`, `if`/`else` | README.md | verified | crates/alacer-macro/src/lib.rs |
| C053 | From [`counter_view.rs`](crates/alacer/examples/counter_view.rs) (abridged) | README.md | verified | crates/alacer/examples/counter_view.rs |
| C054 | Custom widgets declare their semantics at the type | README.md | verified | crates/alacer-macro/src/lib.rs |
| C055 | The shipped vocabulary: | README.md | verified | crates/alacer-widgets/src/lib.rs |
| C056 | Run any of the 144 with `cargo run -p alacer --example <name>`. | README.md | verified | docs/examples.md crates/alacer/examples |
| C057 | Every example, with the contract it exercises | README.md | verified | docs/examples.md |
| C058 | No mock event loop, no mock renderer: the harness runs the production pipeline. | README.md | verified | crates/alacer-testing/src/lib.rs |
| C059 | Snapshot baselines live in | README.md | verified | crates/alacer-testing/blessed |
| C060 | is the query API as a runnable walkthrough | README.md | verified | crates/alacer/examples/a11y_queries.rs |
| C061 | Alacer is **pre-1.0 (0.17.0)** | README.md | verified | Cargo.toml |
| C062 | M0 through M156 of the architecture roadmap have landed | README.md | verified | docs/architecture.md; §18 records M0–M156 complete |
| C063 | MSRV **1.99**, edition **2024** | README.md | verified | Cargo.toml |
| C064 | **Linux** (primary) | README.md | verified | .github/workflows/ci.yml |
| C065 | headless smoke tests (core, layout, view, widgets, a11y) | README.md | verified | .github/workflows/ci.yml |
| C066 | workspace check (all features) + headless smoke tests | README.md | verified | .github/workflows/ci.yml |
| C067 | two hundred and seventy-eight decision records | README.md | verified | docs/adr |
| C068 | Migrating from Iced | README.md | verified | docs/migration/from-iced.md |
| C069 | from egui | README.md | verified | docs/migration/from-egui.md |
| C070 | Inspector protocol | README.md | verified | docs/inspector-protocol.md |
| C071 | Performance dashboard | README.md | verified | benchmarks/dashboard/index.html .github/workflows/ci.yml |
