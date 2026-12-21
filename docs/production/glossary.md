# Glossary

The project's own words, defined once. The architecture document is the
specification ([`docs/architecture.md`](../architecture.md)); this page is the
short form, one line per word, each cross-linked to the section that argues it.
Where a word has a Rust spelling, it is named in backticks.

| Term | Meaning |
|---|---|
| **flux** | The reactive layer around `reactive_graph` — signals, memos, effects and owners — that sits *upstream* of invalidation and never mutates widgets ([§5](../architecture.md#5-state--flux--the-reactive-core)). |
| **signal** | A `reactive_graph` value handle (`RwSignal`) a view reads and a handler writes; the unit the flux layer tracks dependencies on ([§5.1](../architecture.md#51-decision-adopt-reactive_graph-extend-upstream)). |
| **memo** | A derived signal: a cached computation that re-runs only when a dependency it read changes ([§5.1](../architecture.md#51-decision-adopt-reactive_graph-extend-upstream)). |
| **effect** | A reactive computation run for its side effects; in Alacer an effect's drain ends by queuing masks, never by touching the tree ([§5.2](../architecture.md#52-what-alacer-adds-and-gives-upstream)). |
| **owner** | A `reactive_graph` scope that owns effects and values and disposes them in order; it survives hot-patch frames ([§5.1](../architecture.md#51-decision-adopt-reactive_graph-extend-upstream), [§13.2](../architecture.md#132-state-preserving-hot-reload-that-ci-proves)). |
| **mask** | Shorthand for a [`Change`](https://docs.rs/alacer-core/latest/alacer_core/mask/struct.Change.html) bitset: the per-node invalidation word a pass consumes. |
| **Change** | The bitflags `STRUCTURE \| LAYOUT \| PAINT \| A11Y \| FOCUS` carried per node — the single invalidation currency (axiom A1); ancestors absorb a propagated subset ([§3](../architecture.md#3-design-axioms), [§7.2](../architecture.md#72-the-pass-contract)). |
| **Change mask** | The architecture's name for `Change`: per-node bitflags `LAYOUT \| PAINT \| A11Y`, the one currency every cross-cutting consumer reads ([§21](../architecture.md#21-glossary)). |
| **pass** | One explicit, ordered traversal of the pass contract (`event`, `update_focusable`, `update_focus`, `mutate`, `style`, `layout`, `compose`, `paint`, `accessibility`, `action`), independently traceable ([§7.2](../architecture.md#72-the-pass-contract)). |
| **journal** | A bounded, ordered record of facts a tier streams to the causal log (edit, focus, value, paint); the scene journal is the paint tier's own ([§9.1](../architecture.md#91-scene-journal-gpui-design-apache-20-code), [§13.3](../architecture.md#133-the-causality-inspector)). |
| **scene journal** | The append-only, node-layered record of paint operations that both renderers replay; a layer re-commits only under `PAINT`, every other subtree replays untouched ([§9.1](../architecture.md#91-scene-journal-gpui-design-apache-20-code)). |
| **damage** | The merged paint regions a frame must repaint (at most three boxes), or the full-frame fallback when the budget overflows or the cover ratio makes scissoring pointless ([§9.3](../architecture.md#93-partial-paint-damage-with-an-escape-hatch)). |
| **arena** | The retained widget storage: a safe nested-slot tree with a parents map, leased through guards that merge invalidation flags upward on drop ([§7.1](../architecture.md#71-arena)). |
| **retained tree** | The long-lived widget tree the arena owns: widgets are created once and mutated in place, never rebuilt per frame ([§6.1](../architecture.md#61-view-layer-ephemeral-builders-retained-widgets)). |
| **view** | The ephemeral builder description a render scope produces; reconciliation diffs it against the retained tree and emits in-place mutations ([§6.1](../architecture.md#61-view-layer-ephemeral-builders-retained-widgets)). |
| **reconcile** | To diff a new view description against the retained widgets and apply the difference as mutations: peel, key map, LIS ([§6.2](../architecture.md#62-keyed-reconciliation-peel--key-map--lis)). |
| **sink** | An injected consumer at the end of a pass's production: the a11y sink turns a `TreeSnapshot` + `A11yDelta` into adapter updates, the paint sink collects primitives ([§11.1](../architecture.md#111-the-contract-adr-5)). |
| **seam** | A trait boundary the framework owns and an engine or app implements (clipboard, text, time, keymap, theme, settings), so core never depends on a platform crate ([§4.1](../architecture.md#41-layers)). |
| **canon** | The shipped widget/vocabulary set the framework's contracts are pinned against; a canon sweep is the coordinated extension of every member ([§15](../architecture.md#15-what-alacer-will-not-build)). |
| **tier** | One layer of a contract's vocabulary (value tier, action tier, selection tier, a11y property tiers), grown one word at a time behind the same refuse-don't-munge rule ([§11.1](../architecture.md#111-the-contract-adr-5)). |
| **corpus pin** | The committed benchmark-corpus total a cut re-agrees; any new criterion case ships its baseline and gate in the same commit by the coordinated rule ([§14.1](../architecture.md#141-the-method-before-the-numbers)). |
| **bless** | To regenerate the golden snapshots from the current render (`BLESS=1`), a reviewed act, never a silent overwrite ([§13.4](../architecture.md#134-testing-as-a-product-alacer-testing-day-one)). |
| **snapshot** | A recorded golden render (PNG) or a recorded tree state a test compares against; blessing replaces it deliberately ([§13.4](../architecture.md#134-testing-as-a-product-alacer-testing-day-one)). |
| **ratchet** | A one-way gate: a committed floor a measurement may raise but never lower, enforced by a checker script ([§4](../architecture.md#4-system-overview)). |
| **AT** | Assistive technology (a screen reader such as VoiceOver, NVDA or Orca) that consumes the a11y tree and sends actions back ([§11](../architecture.md#11-accessibility--a-type-level-contract)). |
| **a11y tree** | The accessibility snapshot pass 9 builds from the widget tree — role, label, bounds, value, state, actions per node — and hands to the sink ([§11.1](../architecture.md#111-the-contract-adr-5)). |
| **refusal species** | A named variant of a refusal vocabulary (`FocusRefusal`, `PathMiss`, `ScrollRefusal`, `ValueRefusal`, `FrameRefusalSpecies`, …): a refusal is data with a reason, never a collapsed `false` ([§10.3](../architecture.md#103-focus-ime-shortcuts)). |
| **RenderEffect** | A synchronous-first-run effect bound to one dynamic render slot ([§5.1](../architecture.md#51-decision-adopt-reactive_graph-extend-upstream)). |
| **id path / prefix hash** | Structural identity of an element; its hash doubles as hit-test id and AccessKit `NodeId` ([§6.3](../architecture.md#63-identity-one-hash-four-consumers)). |
| **Peel → key map → LIS** | The Dioxus-derived keyed reconciliation pipeline ([§6.2](../architecture.md#62-keyed-reconciliation-peel--key-map--lis)). |
| **purity panic** | A debug-mode check that a cached measurement equals a forced re-measure (the Masonry pattern) ([§8.3](../architecture.md#83-numeric-discipline)). |
| **translation-only update** | Repositioning without re-measure when sizes are unchanged (the torin pattern) ([§8.2](../architecture.md#82-the-incremental-algorithm-ported-semantics-cited-at-0b13171)). |
| **baselines-as-contracts** | Committed criterion/perf numbers whose regression fails CI (axiom A6) ([§14.1](../architecture.md#141-the-method-before-the-numbers)). |
| **[budget]** | A design commitment, CI-enforced, not yet a measurement ([§14](../architecture.md#14-performance-architecture)). |
| **UNVERIFIED** | A claim the audit could not check in its environment; carried honestly forward rather than guessed ([§20](../architecture.md#20-provenance-licensing-and-honesty)). |
