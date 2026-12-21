# ADR-0211: M274 scope — hot-reload DX: the runbook, the template and the CI lane

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M274 (release train R9)
- **Builds on:** ADR-0010 (M4's hot-patch contract), ADR-0011 (the corpus rule), ADR-0204 (the scope-ADR shape)
- **Companion document:** `docs/production/hot-reload.md`
- **Companion template:** `template/` (`cargo-generate.toml`, `Cargo.toml`, `README.md`, `src/main.rs`)
- **Companion suite:** `crates/alacer-testing/tests/m274_exit_criteria.rs`

## Context

M4 built the hot-patch contract: the view generation is wrapped in
`subsecond::call`, a patch handler fires the `PatchChannel`, and the loop
answers with exactly one scoped `HotView::regenerate` (ADR-0010). The
mechanism was tested and the example demonstrated it, but the developer
workflow around it was not written down, there was no starter project, and
the CI hot-patch job exercised the example in the workspace rather than a
generated app.

The roadmap row names a `dx serve` workflow. That premise is stale: this
repository ships no `dx serve`-style watcher or dev server, and the dioxus
CLI is an external tool that is not part of the supported surface. The
honest deliverable is therefore the workflow the project actually has
(cargo), stated plainly, plus the template and CI lane that make it
repeatable.

## Decision

### 1. The runbook documents the real workflow

`docs/production/hot-reload.md` covers: how a subsecond jump-table patch
works and the three integration points (state outside the patched code, the
wrapped generation, one scoped re-render per patch); the exact local
workflow (`cargo run -p alacer --features hot-reload --example hot_reload`,
edit the view function, use the patch control); the headless proof and the
two hot-patch test targets; what state survives (signals, `RenderBinding`
values, retained widget state in the arena) and what does not (locals in the
replaced closure, unkeyed structural identity, anything outside the view
function, a changed state layout); and a troubleshooting table.

It names `dx serve` only to say it is not shipped. No command in the
document is invented: the M274 suite extracts every `cargo ...` command
from the document's code fences and resolves it against the repository's
actual surface (an example file, a test target, a package manifest, or the
template's `cargo-generate.toml`).

### 2. The template is the existing example, prewired

`template/` is a cargo-generate template. It is the hot-reload example's
shape reduced to one binary: a signal, a bound label, an increment button,
and a patch control that swaps the view generation and fires the channel.
`cargo-generate.toml` declares one variable, `alacer_path` (the checkout
root, default `..`), so generating from the repository root works with no
arguments:

```sh
cargo generate --path template --name my-hot-app
```

`template/Cargo.toml` depends on the local checkout **by path**
(`{{alacer_path}}/crates/alacer`) with the `hot-reload` feature already
enabled, plus `alacer-view` (the crate `rsx!` expands to) and
`reactive_graph` (the signal traits). It declares an empty `[workspace]` so
the generated app is standalone. Generating elsewhere passes the checkout
root with `--define alacer_path=...`.

### 3. The CI lane patches the template

The hot-patch job gains a template leg: generate the template with
cargo-generate, build it with the hot-reload feature, edit its view constant,
rebuild, and run the binary-patch simulation against the two binaries. The
job YAML lives in the milestone report; `.github/workflows/ci.yml` is owned
by the integration session and is not edited here.

## Consequences

- The supported hot-reload workflow is written once and checked by the
  suite: a document that drifts into a phantom command fails M274.
- The template is a real, compilable app: generation plus `cargo check` is
  part of the CI lane, and the suite pins its manifest and mount path.
- The `dx serve` premise is corrected in prose, not silently: the document
  says what does not exist.
- **Not done here.** No file watcher or dev server is built (that would be a
  new tool, not a DX document); no real binary patch is driven by a patcher
  in CI (the before/after binary simulation is the existing contract); no
  `cargo-generate` version is vendored (the CI installs it).
