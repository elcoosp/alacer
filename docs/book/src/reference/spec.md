# The architecture specification

The specification is [`docs/architecture.md`](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md).
It is the design document: the thesis, the axioms, every layer's decision with
its evidence, the performance method, the non-goals, and the roadmap that
extends it. This book links it rather than copying it, so there is one place
where a design fact is argued and one place where it is taught.

## Section map

| Section | What it holds | Start here if you want... |
| --- | --- | --- |
| [§1](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#1-thesis) | the thesis | the one-paragraph pitch |
| [§3](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#3-design-axioms) | axioms A1–A8 | the invalidation currency, headless testing, no unsafe |
| [§4](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#4-system-overview) | system overview, the 12-crate DAG | how the workspace is layered |
| [§5](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#5-state--flux--the-reactive-core) | flux | the reactivity contract |
| [§6](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#6-structure--views-reconciliation-identity) | views and identity | keyed reconciliation, the id hash |
| [§7](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#7-widget-core--arena-and-the-pass-contract) | arena and passes | the ten-pass contract |
| [§8](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#8-layout) | layout | persistent Taffy + the incremental algorithm |
| [§9](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#9-rendering--one-scene-journal-two-honest-backends) | rendering and text | the scene journal, damage, text |
| [§10](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#10-input--focus) | input | batching, routing, focus, IME |
| [§11](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#11-accessibility--a-type-level-contract) | accessibility | the type contract, the snapshot, actions |
| [§12](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#12-platform-integration) | platform services | windows, clipboard, dialogs |
| [§13](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#13-dx-architecture) | developer experience | hot reload, the inspector, testing |
| [§14](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#14-performance-architecture) | performance | the method and W1–W5 |
| [§15](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#15-what-alacer-will-not-build) | non-goals | what Alacer deliberately is not |
| [§18](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#18-roadmap--kill-criteria) | roadmap | the milestone history |

## Related documents

- [Glossary](glossary.md) — the book's short form of the project's words.
- [Examples gallery](examples.md) — every runnable example.
- [`docs/production/`](https://github.com/elcoosp/alacer/tree/main/docs/production)
  — the production-readiness notes, claims ledger, and per-topic guides.
- [`docs/adr/`](https://github.com/elcoosp/alacer/tree/main/docs/adr) — one
  decision record per milestone and architectural choice.
