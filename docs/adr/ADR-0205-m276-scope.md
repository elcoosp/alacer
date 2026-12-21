# ADR-0205: M276 scope — the inspector client grows the three v2 panels

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M276
- **Companion suite:** `crates/alacer-testing/tests/m276_exit_criteria.rs`
- **Crates:** `alacer-inspect` (the client asset, the wire, the server)

## Context

The inspector's embedded client (one HTML file, plain JavaScript, no
dependencies) had grown one row per trail: the pass ledger, the dirty-node
table, and the causal log. The data the recorder already held answered
more than that. A frame's dirty set carries a `Change` mask per node, so
"what did this mask touch" can be drawn, not just listed. The write and
edge rings carry the provenance chain a reader follows by eye across the
log. And M262 exported the frame journal as a Chrome Trace document that
no panel rendered. The protocol also had no way to ask for the provenance
records in one answer, and the frame event had no viewport, so an overlay
could not place a node's bounds without guessing an extent from the
dirty set alone.

## Decision

**Three panels, one ask each, and a version bump the client and server
share.**

### The panel data model

- **Mask heatmap overlay** (`id="mask-heatmap"`). The `frame` event's
  dirty set, drawn as positioned cells in the frame's viewport
  coordinate space and colored by `Change` kind (structure, layout,
  paint, a11y, focus) with the kind vocabulary's order as the priority
  when a node carries several. The table beside it keeps every kind as
  text; removed nodes (no bounds) ride the table alone.
- **Provenance graph** (`id="provenance-graph"`). Three columns from one
  `provenance` answer: signal writes (signal, sequence, declared origin)
  → nodes (the edge activations' landing ids, labelled from the retained
  tree) → passes (the latest frame's ledger). Links are drawn for a
  write's signal to its edge's node, and for a node's mask kinds to the
  passes they reach (`structure` → `mutate`, `layout` → `layout`,
  `paint` → `paint`, `a11y` → `accessibility`, `focus` → `update_focus`).
  A text alternative beside the picture carries the same chains.
- **Frame timeline** (`id="frame-timeline"`). The M262 trace document,
  drawn as one row per frame on its synthetic timeline with the pass
  events nested inside the frame's bar, colored by pass. The same
  document still opens in `chrome://tracing` or Perfetto.

The client stays dependency-free (no CDN, no framework) and accessible:
every section is labelled, the overlay and the graph are named images
with text alternatives, the refresh controls are real buttons with focus
styles, and the timeline rows carry `aria-label`s.

### The protocol additions (version 2)

- `{"kind":"provenance"}` (client → server): asks for the graph's data.
  The answer is one `provenance` event:
  `{"kind":"provenance","writes":[…],"edges":[…],"passes":[…],"frame":12}`
  — the write ring's records, the edge ring's activations, and the latest
  frame's pass ledger with its frame number (`null` before the first
  frame). The look reads without disturbing, like `stats` and `trace`.
- The `frame` event grows `viewport: [width, height]` (logical pixels):
  the coordinate space the heatmap's `bounds` live in. Purely additive.
- `PROTOCOL_VERSION` moves 1 → 2. The embedded client carries its own
  `const PROTOCOL_VERSION = 2` and names a disagreement in its log, so a
  stale client warns instead of drawing an empty panel. The m276 suite
  pins the server constant, the client constant, and the protocol
  document's version together.

`docs/inspector-protocol.md` documents both new messages and the new
field; the additions are additive by the versioning rule, so version 1
clients that ignore unknown kinds and fields keep working.

## Consequences

- The three questions the panels answer are now pictures over data the
  recorder already held: nothing new is captured, no ring grows, and the
  panels' asks price no ring (the answers ride whole).
- The provenance graph is a pure function of the answer: it is testable
  without a browser by pinning the wire shape (the m276 suite's
  round-trip), and the client's rendering is plain DOM the browser
  debugs.
- The version bump is honest rather than cosmetic: the client now
  depends on the `provenance` answer and the `viewport` field, so the
  greeting's number must tell it when a server is too old.
- **Not done here.** No new recorder rings or core vocabulary; the graph
  draws the last eight writers and sixteen edges (the rings' own caps
  still bound the history); the overlay is a schematic of the viewport,
  not a raster of the frame; and the timeline reads the trace export, so
  it inherits M262's synthetic timeline (the journal has durations, not
  absolute instants).
