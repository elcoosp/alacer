# Glossary

The project's words, defined once. The full table lives in
[`docs/production/glossary.md`](https://github.com/elcoosp/alacer/blob/main/docs/production/glossary.md);
this is the book's short form, each line cross-linked to the chapter or
specification section that argues it.

| Term | Meaning |
| --- | --- |
| **flux** | The reactive layer around `reactive_graph` — signals, memos, effects, owners ([Flux](../concepts/flux.md)). |
| **signal** | A value handle a view reads and a handler writes. |
| **memo** | A derived signal: a cached computation that re-runs only when a dependency changes. |
| **effect** | A reactive computation run for its side effects; in Alacer its drain ends by queuing masks. |
| **owner** | A `reactive_graph` scope that owns effects and values and disposes them in order. |
| **Change** | The bitflags `STRUCTURE \| LAYOUT \| PAINT \| A11Y \| FOCUS` carried per node — the single invalidation currency ([the invalidation currency](../concepts/invalidation-currency.md)). |
| **mask** | Shorthand for a `Change` bitset. |
| **pass** | One explicit, ordered traversal of the pass contract ([the pass contract](../concepts/pass-contract.md)). |
| **arena** | The retained widget storage: a safe nested-slot tree leased through guards ([the arena](../concepts/arena.md)). |
| **retained tree** | The long-lived widget tree the arena owns; widgets are mutated in place. |
| **view** | The ephemeral builder description a render scope produces ([views and identity](../concepts/views-and-identity.md)). |
| **reconcile** | Diff a view against the retained widgets and apply mutations: peel, key map, LIS. |
| **id path / prefix hash** | Structural identity; its hash is the hit-test id, the AccessKit `NodeId`, and the hot-reload key. |
| **scene journal** | The append-only, node-layered record of paint operations both renderers replay ([paint](../concepts/paint-and-journal.md)). |
| **damage** | The merged paint regions a frame must repaint, or the full-frame fallback. |
| **seam** | A trait boundary core owns and a platform crate or app implements ([seams](../concepts/seams.md)). |
| **sink** | An injected consumer at the end of a pass's production (the a11y sink, the paint sink). |
| **canon** | The shipped widget/vocabulary set the framework's contracts are pinned against. |
| **tier** | One layer of a contract's vocabulary, grown one word at a time behind refuse-don't-munge. |
| **corpus pin** | The committed benchmark-corpus total a cut re-agrees. |
| **bless** | Regenerate the golden snapshots from the current render (`BLESS=1`), a reviewed act. |
| **snapshot** | A recorded golden render or tree state a test compares against. |
| **ratchet** | A one-way gate: a committed floor a measurement may raise but never lower. |
| **AT** | Assistive technology (VoiceOver, NVDA, Orca) consuming the a11y tree and sending actions back ([accessibility](../accessibility.md)). |
| **a11y tree** | The accessibility snapshot pass 9 builds and hands to the sink. |
| **refusal species** | A named variant of a refusal vocabulary: a refusal is data with a reason, never a collapsed `false`. |
| **baselines-as-contracts** | Committed benchmark numbers whose regression fails CI. |
| **[budget]** | A design commitment, CI-enforced, not yet a measurement. |
| **UNVERIFIED** | A claim the audit could not check in its environment, carried honestly. |
