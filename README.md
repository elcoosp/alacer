<div align="center">
  <img src="https://cdn.jsdelivr.net/gh/elcoosp/alacer@main/docs/logo.png" alt="Alacer Logo" width="300"/>
  <p>
    <strong>A retained-mode Rust GUI framework where reactivity, layout, paint, and accessibility share one invalidation currency.</strong><br/>
    Widgets live in a retained arena; every write queues per-node change masks that layout, paint, and the AccessKit tree consume independently — a click repaints one label, not a window. Built for Rust desktop apps that must be screen-reader accessible, hot-reloadable, and idle-cheap. Twelve crates, zero <code>unsafe</code>, 218 CI-gated benchmarks; proven cores — reactive_graph, taffy, parley, AccessKit, winit, wgpu — adopted as-is.
  </p>
  <p>
    <a href="https://github.com/elcoosp/alacer/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/elcoosp/alacer/ci.yml?style=flat-square&label=CI" alt="CI status"/></a>
    <a href="Cargo.toml"><img src="https://img.shields.io/badge/version-0.17.0-3D5A80?style=flat-square" alt="Workspace version 0.17.0"/></a>
    <a href="rust-toolchain.toml"><img src="https://img.shields.io/badge/rust-1.99%20%7C%20edition%202024-000000?style=flat-square&logo=rust" alt="Rust 1.99, edition 2024"/></a>
    <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-2E7D32?style=flat-square" alt="Dual MIT OR Apache-2.0 license"/></a>
    <a href="crates/alacer-platform"><img src="https://img.shields.io/badge/render-wgpu%20%2B%20softbuffer-6A4C93?style=flat-square" alt="wgpu and software render backends"/></a>
    <a href="crates/alacer-a11y"><img src="https://img.shields.io/badge/a11y-AccessKit-4B32C3?style=flat-square" alt="AccessKit accessibility"/></a>
  </p>
  <p>
    <a href="#quickstart">Quickstart</a> •
    <a href="#features">Features</a> •
    <a href="#performance">Performance</a> •
    <a href="#how-it-works">How it works</a> •
    <a href="#accessibility">Accessibility</a> •
    <a href="#the-causality-inspector">Inspector</a> •
    <a href="#examples">Examples</a> •
    <a href="#status">Status</a>
  </p>
</div>

## Quickstart

Requires Rust **1.99+** (`rust-toolchain.toml` pins the workspace toolchain). A GPU driver for wgpu — or none at all with `ALACER_SOFTWARE=1`.

```bash
git clone https://github.com/elcoosp/alacer
cd alacer
cargo run -p alacer --example counter
```

A 360×200 window opens with a label and an _Increment_ button. Each click is one write batch, and the scheduling contract collapses it into exactly one layout and paint cycle — nothing else in the tree pays for it.

<div align="center">
  <img src="https://cdn.jsdelivr.net/gh/elcoosp/alacer@main/crates/alacer-testing/blessed/counter_clicked_once.png" alt="The Alacer counter after one click, rendered by the software backend"/>
  <img src="https://cdn.jsdelivr.net/gh/elcoosp/alacer@main/crates/alacer-testing/blessed/m1_34_slider.png" alt="An Alacer slider widget"/>
  <img src="https://cdn.jsdelivr.net/gh/elcoosp/alacer@main/crates/alacer-testing/blessed/tri_state_group.png" alt="A tri-state checkbox group in Alacer"/>
  <p><sub>Real frames from the software backend, pinned pixel-for-pixel as CI snapshot baselines: the counter after one click, the slider, a tri-state checkbox group.</sub></p>
</div>

> [!TIP]
> `ALACER_SOFTWARE=1` presents through softbuffer — VMs, CI, no-GPU machines. CI and the headless tests run this exact path: real pipeline, real event loop, no mock renderer.

```bash
cargo run -p alacer --example gallery        # the whole widget vocabulary in one window
cargo run -p alacer --example counter_view   # the same counter as an rsx! view
cargo run -p alacer --example inspector_demo # counter + the Causality inspector
cargo test --workspace                       # headless: real pipeline, software raster
```

The full 144-example catalog lives in [docs/examples.md](docs/examples.md).

## Features

- **One invalidation currency.** Per-node `Change` masks (`STRUCTURE | LAYOUT | PAINT | A11Y | FOCUS`); effects queue masks and never mutate widgets. A write that lands where the value already is queues nothing — an idle frame.
- **Incremental everything.** The Taffy tree is built once and never cleared; relayout is bounded by the dirty set (14.82× vs full rebuild at 10k nodes); scrolling is translation-only, zero measure calls.
- **Accessible by construction.** `role()` and `label()` are required trait methods — an unnamed widget does not compile. Updates ship as incremental AccessKit deltas; tests query the a11y tree, not internals.
- **Two backends, one journal.** wgpu and tiny-skia/softbuffer render the same scene journal; an equivalence fuzz pins partial repaints pixel-equal to full renders. Backends are true cargo features with honest startup refusals.
- **Hot reload, state intact.** The `hot-reload` feature swaps code via a `subsecond` binary patch — never state — with exactly one scoped re-render, pinned by a CI suite that patches real before/after binaries.
- **Idle-cheap, storm-proof.** The winit loop parks in `ControlFlow::Wait` between interactions: an idle window costs zero CPU. Raw input is frame-batched — a 50-event pointer storm routes as one coalesced dispatch (40.36×).
- **Zero unsafe, no allow-list.** `unsafe_code = "forbid"` and `missing_docs = "deny"` workspace-wide; clippy pedantic under `-D warnings` on every crate; the crate layering DAG is CI-enforced.

## Performance

Measured on a declared rig (2-core Linux `x86_64`, rustc 1.99.1), published in [`benchmarks/baselines/baselines.json`](benchmarks/baselines/baselines.json):

| Contract                                             | Measured                              | Enforced by                                                 |
| ---------------------------------------------------- | ------------------------------------- | ----------------------------------------------------------- |
| Incremental relayout — 10,000 nodes, 10% style churn | **14.82×** vs full rebuild            | ≥ 2× gate, `alacer-layout/tests/w1_gate.rs`                 |
| 50-event pointer storm                               | **1** coalesced dispatch (**40.36×**) | `input_storm_batching` budget                               |
| 10k-node churn vs egui 0.37, same host               | 1.10 ms vs 20.7 ms (**18.8×**)        | 5-run medians, [`benchmarks/rig.json`](benchmarks/rig.json) |
| 10k-node churn vs Masonry 0.4, same host             | 1.10 ms vs 4.57 ms (**4.2×**)         | [`scripts/run_comparison.py`](scripts/run_comparison.py)    |

> [!IMPORTANT]
> Comparison rows measure Alacer's _incremental relayout_ against each framework's _full frame/pass_ — every row in [`results.json`](benchmarks/comparisons/results.json) carries its scope. The losses are published too: Masonry wins the text-jitter workload, and both competitors beat Alacer's full software-raster animation frame on this GPU-less rig.

All 218 criterion cases are published baselines with budget contracts: the CI perf-contracts job fails on a same-host regression or an uncontracted bench. See the [performance dashboard](benchmarks/dashboard/index.html) and [`contracts.json`](benchmarks/contracts.json).

## How it works

A frame starts with state: handlers write signals in one batch, and the flux bridge turns each write into masks on the affected nodes. The view layer diffs the new `rsx!` tree against the old one and patches the retained arena in place — keyed children ride a longest-increasing-subsequence diff. The ten-pass pipeline then runs only what the masks demand: incremental layout over the persistent Taffy tree, parley text shaping, paint into the scene journal, incremental AccessKit updates. The platform presents through wgpu or softbuffer and parks between interactions.

```mermaid
flowchart LR
    S["Signals<br/>one write batch"] -->|"effects queue masks"| A["Retained widget arena<br/>alacer-core"]
    V["rsx! view<br/>alacer-view"] -->|"reconcile in place"| A
    A -->|"LAYOUT"| L["Incremental layout<br/>alacer-layout, persistent taffy"]
    A -->|"PAINT"| T["Text shaping + glyphs<br/>alacer-text, parley + swash"]
    L --> R["Scene journal<br/>alacer-render"]
    T --> R
    R -->|"damage regions"| P["alacer-platform<br/>winit loop"]
    P --> W["wgpu backend"]
    P --> B["softbuffer backend<br/>tiny-skia, software"]
    A -->|"A11Y"| K["AccessKit TreeUpdates<br/>alacer-a11y"]
    A -.->|"opt-in inspect seam"| I["Causality inspector<br/>alacer-inspect, WebSocket"]
```

Twelve crates, one layered DAG ([`scripts/check_dag.py`](scripts/check_dag.py) enforces it in CI):

| Crate             | Role                                                                                                                          |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `alacer`          | public facade: prelude, `pipeline_default()`, `mount_view()`, `run_window()`, the hot-reload seam                             |
| `alacer-core`     | arena, `Change` masks, flux bridge, ten-pass pipeline, input coalescer, history, keymap, gesture/scroll/value/clipboard seams |
| `alacer-view`     | `rsx!` tree reconciliation in place; keyed LIS diff                                                                           |
| `alacer-macro`    | the `rsx!` DSL and `#[derive(Widget)]`                                                                                        |
| `alacer-layout`   | persistent Taffy tree; incremental relayout; translation-only scrolling                                                       |
| `alacer-text`     | parley shaping, swash glyphs, ICU-backed UAX #29 segmentation                                                                 |
| `alacer-render`   | the scene journal: per-node layers, damage, the frame ledger                                                                  |
| `alacer-platform` | the winit loop; wgpu + softbuffer present paths; the arboard clipboard engine                                                 |
| `alacer-a11y`     | the AccessKit sink: incremental `TreeUpdate`s                                                                                 |
| `alacer-widgets`  | the widget vocabulary                                                                                                         |
| `alacer-inspect`  | the WebSocket server + embedded client                                                                                        |
| `alacer-testing`  | the headless harness: snapshots, a11y-tree queries                                                                            |

Backends are true features: `backend-wgpu` and `backend-softbuffer` compile their own present paths; single-backend and pipeline-only builds are CI-checked shapes, and a preference whose backend was compiled out refuses honestly at startup (`PlatformError::BackendUnavailable`). `hot-reload` links the subsecond runtime; `ci-bundle` is every non-default shape in one word.

## Accessibility

Accessibility is not a layer bolted on — it is the tree's own vocabulary, mapped to AccessKit so real screen readers can walk it:

- **Required naming.** `role()` and `label()` are `Widget` trait methods; `#[derive(Widget)]` generates the pair. An unnamed widget does not compile.
- **Deltas, not rebuilds.** Dirty nodes only; adapter activation answers with the full tree once, the steady state is the delta.
- **A complete editing canon.** Caret and selection in UTF-16 units, ICU-backed UAX #29 word runs, clipboard, undo/redo as typed runs, IME composition, secure entry, live announcements — every refusal is a named species, never a silent drop.
- **The tree carries the facts.** Values with ranges and steps, disabled/read-only/required/invalid states, selection, disclosure, sort order, set position — plus tables, trees, menus, tabs, dialogs, and landmarks. The AT reads "42 of 0..100, step 5", not a bare number.
- **Tests read the tree.** The harness queries roles and names (`query(role).named(..)`), never widget internals.

The full property-tier map, with its ADRs, lives in [docs/architecture.md §11](docs/architecture.md) and [docs/adr/](docs/adr/).

## The Causality inspector

An opt-in seam records edge activations, provenance-tagged signal writes, per-frame pass ledgers, and a dirty-node mask heatmap, streamed over a [documented WebSocket protocol](docs/inspector-protocol.md) to an embedded client:

```bash
cargo run -p alacer --example inspector_demo   # serves at 127.0.0.1:9217
```

- **One record per fact, never per event.** Focus moves, edits, shortcut consults, clipboard trips, value writes, gestures (100 moves = 2 records), scrolls, AT text writes, frame refusals, view patches, theme swaps, OS-setting flips — all on one trail.
- **Named refusals everywhere.** Every dropped or refused ask answers with a stable species and the rider who refused — "why did nothing happen?" is answerable from the log alone.
- **Bounded, silent, secret-free.** Rings stay quiet when nobody listens (the idle contract); payloads ride as lengths and scalar counts, never text that could be a secret. Replay, stats, subscribe, and hit/find/region/path asks serve reconnecting panels.

## Usage

The `rsx!` DSL compiles element trees into retained widgets — elements, props, interpolated text, `key:`, `for`, `if`/`else`. From [`counter_view.rs`](crates/alacer/examples/counter_view.rs) (abridged):

```rust,ignore
fn counter_view(
    count: alacer_core::FluxRwSignal<i32>,
    binding: &RenderBinding<String>,
) -> ViewNode {
    let binding = binding.clone();
    rsx! {
        column { gap: 12.0, padding: 16.0,
            label { binding: binding }
            button {
                text: "Increment",
                on_click: move || {
                    alacer_core::flux::Flux::batch_of(|| {
                        let current = count.try_get_untracked().unwrap_or_default();
                        count.set(current + 1);
                    });
                }
            }
        }
    }
}
```

Reactive text lands through `RenderBinding`s; the full wiring — `pipeline_default()`, `mount_view()`, `run_window()` — is in the example, and [`counter.rs`](crates/alacer/examples/counter.rs) assembles the same app without the DSL. Custom widgets declare their semantics at the type:

```rust,ignore
#[derive(Widget)]
#[widget(role = "button", label = "Save")]
struct SaveButton;
```

The shipped vocabulary: `Label` · `Button` · `TextInput` · `Checkbox` · `Slider` · `SpinButton` · `Progress` · `Radio` · `RadioGroup` · `Link` · `Heading` · `Tab` · `TabList` · `TabPanel` · `Toolbar` · `Switch` · `Meter` · `Dialog` · `Tree` · `TreeItem` · `Tooltip` · `MenuBar` · `Menu` · `MenuItem` · `Image` · `Landmark` · `Column` · `Row` · `Spacer` · `List` · `Table` · `Panel` · `Canvas` — each with its required role and label, reading shared theme constants.

## Examples

Run any of the 144 with `cargo run -p alacer --example <name>`. Start here:

| Example                                              | Shows                                                                              |
| ---------------------------------------------------- | ---------------------------------------------------------------------------------- |
| `counter` / `counter_view`                           | one signal → masks end to end; the same app as an `rsx!` view                      |
| `gallery`                                            | the whole widget vocabulary in one window                                          |
| `todo` / `data_table`                                | the canons: a11y tree, record/replay, grid slots, keyboard navigation              |
| `text_input`                                         | the full editing canon: selection, words, clipboard, undo/redo, IME, secure mode   |
| `scrolling_list`                                     | clipped viewport, translation-only scrolling (try `ALACER_SOFTWARE=1`)             |
| `input_storm`                                        | frame-batched input: at most one routed pointer event per frame                    |
| `focus_traversal`                                   | the Tab walk across the widget order                                                       |
| `focus_trap`                                        | a modal's focus scope: the walk cannot leave it                                            |
| `focus_direction`                                   | geometry-read arrow navigation                                                            |
| `shortcut_map`                                       | window shortcuts that rebind live, wherever focus sits                             |
| `theme_swap` / `follow_os`                           | runtime palette swaps; a composer that follows dark mode, motion, contrast, accent |
| `hot_reload`                                         | live code swap, state survives (build with `--features hot-reload`)                |
| `inspector_demo`                                     | the counter with the Causality inspector at `127.0.0.1:9217`                       |
| `slider`                                             | the value tier: a draggable read/write control                                      |
| `progress`                                           | the reported value as a read-only word                                              |
| `disabled`                                           | the availability tier as a consumer's vocabulary                                    |
| `frame_ledger`                                       | the frame's public counters, read after a settle                                    |
| `a11y_echo`                                          | the adapter's echo riding the causal log                                            |
| `at_text_writes`                                     | AT-initiated text writes through the door                                           |
| `app_text_writes`                                    | app-initiated text writes through the same door                                     |
| `route_drops`                                        | dropped input routes, each a named species                                          |
| `scroll_trail`                                       | the scroll's story on the causal log                                                |
| `scroll_units`                                       | the AT's scroll units, named                                                        |
| `wheel_lines`                                        | the wheel's coalesced runs and their line count                                     |
| `step_pages`                                         | the value tier's steps and page moves                                               |
| `content_clamp`                                      | clipped content and the clamp's story                                               |

Every example, with the contract it exercises: [docs/examples.md](docs/examples.md).

## Testing

```bash
cargo test --workspace                       # headless: real pipeline + software rasterizer
ALACER_BLESS=1 cargo test -p alacer-testing  # re-bless PNG snapshots after an intentional change
```

No mock event loop, no mock renderer: the harness runs the production pipeline. Snapshot baselines live in [`crates/alacer-testing/blessed/`](crates/alacer-testing/blessed/); [`a11y_queries.rs`](crates/alacer/examples/a11y_queries.rs) is the query API as a runnable walkthrough.

## Status

> [!NOTE]
> Alacer is **pre-1.0 (0.17.0)**: M0 through M156 of the architecture roadmap have landed, but the API still moves between minor versions. MSRV **1.99**, edition **2024**.

| Platform            | CI coverage                                                                                                                                                                                       |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Linux** (primary) | fmt · pedantic clippy (`-D warnings`) · headless tests + doctests · docs · crate-DAG check · hot-patch binary simulation · backend feature matrix · cargo-deny · all 218 benches + perf contracts |
| **Windows**         | headless smoke tests (core, layout, view, widgets, a11y)                                                                                                                                          |
| **macOS**           | workspace check (all features) + headless smoke tests                                                                                                                                             |

Questions and bugs: [GitHub Issues](https://github.com/elcoosp/alacer/issues).

## Learn more

- [Architecture](docs/architecture.md) — design axioms, the ten-pass contract, roadmap and kill criteria
- [ADRs](docs/adr/) — two hundred and seventy-three decision records, from workspace discipline to the action tier
- [Examples catalog](docs/examples.md) — all 144 examples with the contracts they exercise
- [Migrating from Iced](docs/migration/from-iced.md) · [from egui](docs/migration/from-egui.md) — mental-model mappings, interop limits stated plainly
- [Inspector protocol](docs/inspector-protocol.md) — the versioned WebSocket contract behind `alacer-inspect`
- [Security policy](SECURITY.md) — private vulnerability reports, supported versions, and the scope of the twelve crates and the inspector
- [Performance dashboard](benchmarks/dashboard/index.html) — published baselines and budget contracts, regenerated by CI

---

<div align="center">
  <sub>MIT OR Apache-2.0 · One invalidation currency · Named refusals, never silent drops · Idle windows cost zero</sub>
</div>
