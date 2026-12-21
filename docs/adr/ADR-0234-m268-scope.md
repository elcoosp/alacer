# ADR-0234: M268 scope — the split-pane tier: two panes, one draggable divider

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M268
- **Inputs:** ADR-0193 (M188: the `Widget` extension contract is frozen), ADR-0025 (the pointer capture), ADR-0026 (the value tier), ADR-0101 (the value range), ADR-0103 (the numeric value), ADR-0102 (the orientation property), ADR-0161 (the action tier), ADR-0003 (persistent Taffy via `mark_dirty`), ADR-0128 (the member-and-container shape), ADR-0056 (the shared handle)
- **Companion suite:** `crates/alacer-testing/tests/m268_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/split_pane.rs`

## Context

By M267 the widget vocabulary could scroll a collection, summon a menu of
commands, pick one of a set, and present a named picture, but it had no
control for the oldest layout gesture there is: two panes sharing an
extent, one resizable. An app wiring an editor-and-preview, a sidebar and
its content, or a mail list beside its reader reached for a `Row` with
hand-tuned widths and a `Panel` as the divider (a panel is a painted
surface, not a control: it holds no focus and answers no drag), then
re-derived both widths in its own event handler — the framework's layout
is not the app's to rewrite (A1).

The model carries every property the pattern needs: the value tier's
words (M3 value, M97 range, M99 numeric value), the orientation property
(M98), the action tier's increment/decrement (M156), the pointer capture
(M19), and the focus pass. What it had no word for is the divider itself.

The structural constraint shapes the design. A widget mutates its own
state and requests masks on its own node; a mask propagates to
**ancestors**, never to siblings or descendants (A1, `Change`'s propagation
table). So a container cannot resize its two children from an event: the
drag would dirty the container and leave both children's cached styles
untouched.

## Decision

### The widget design

Three widgets in `alacer-widgets`, sharing one piece of state:

- **`SplitPane`** — the container. It owns a `SplitHandle` (an
  `Arc<Mutex<SplitState>>`, the `ListHandle` precedent), the orientation,
  the per-pane range, the divider thickness and the step. Its style is the
  split's flex row (or column) and it records its laid-out main extent at
  paint time (the one fact the panes and the divider cannot read from
  their own frames).
- **`SplitPaneChild`** — one of the two panes, `first()` or `second()`.
  It reads the shared ratio in `style()`: the first pane grows by
  `r / (1 - r)`, the second by `1`, both from a zero base size, and both
  carry the declared min/max as their own `min_size`/`max_size`. It is an
  ordinary container: the app mounts its content under it and the content
  keeps its role and label.
- **`Splitter`** — the divider. A focusable control with role
  `splitter`, mounted as the first pane's last child (the pane's main axis
  packs its content and the divider, `justify: end`). It owns the drag,
  the keys, and the value tier's words.

`Role::Splitter` is new core vocabulary, mapped to AccessKit's own
`Splitter` role: the enum variant, the name and parse doors, the
required-name set, and one sink branch.

### The layout rule

The panes are proportional by flex weight, not by pixels: with a zero base
size, Taffy resolves each item's share from its grow factor, so weights
`r / (1 - r)` and `1` give the first pane exactly `r` of the extent. The
ratio is capped at `MAX_GROW` so a fully-open split stays finite (the
second pane's sliver is below a device pixel).

A ratio change rewrites only the first pane's weight. The second pane
re-lays out because its remaining space moved, and a window resize keeps
the proportions with no second write (both weights are flex weights).

The divider being the first pane's child is the load-bearing choice: the
divider's `LAYOUT` request reaches the first pane as an **ancestor**, whose
`style()` then reads the new weight. The extent-based clamps
(`max(min_first, thickness)` on the first pane, `min_second` on the second,
and the declared maxima) are applied to the ratio when the extent is known,
so the stored ratio is the effective one (the re-normalization) and the a11y
percentage never disagrees with the layout.

One pipeline detail is part of the decision: a style diff on a node that
is already dirty for another reason must merge into that node's mask
rather than be dropped (`PassPipeline::tick`'s style-invalidation merge).
Without it an AT's `increment` (whose door requests `PAINT | A11Y` and has
no context to request layout) would announce a new value but never lay it
out. The merge is one line and behavior-neutral for every widget whose
style does not depend on an a11y-written value.

### The keyboard map

While the divider is focused, on key press:

| Key | Horizontal split | Vertical split |
| --- | --- | --- |
| Left / Right | ratio − / + step | (ignored) |
| Up / Down | (ignored) | ratio − / + step |
| Home | ratio = clamped minimum | same |
| End | ratio = clamped maximum | same |
| Shift + arrow | step × `Splitter::LARGE_STEP_FACTOR` (10) | same |

The default step is two percent of the extent. Home/End write the raw
domain ends and the clamp lands them on the walls, so a ratio held by a
min/max reads as the wall, never past it. A move that lands where the ratio
already is queues no masks (the M21 idle-frame property).

### The a11y pattern

- **Divider:** role `splitter`; the name is the divider's name; the value
  is the ratio as a percentage (`"50%"`), the numeric value the same
  percentage, the range `0..=100` with the step. The orientation property
  names the divider's own axis (a left/right split's divider is the
  vertical strip), carrying the M98 word. It advertises `increment` and
  `decrement`, answered by the door.
- **Panes:** role `container`, name aggregated from children. They expose
  no value or actions; the content under them keeps its own words.
- **The container:** role `container`, name aggregated from children, not
  focusable.

### The pointer

The press arms the drag with the ratio and the pointer's main-axis
coordinate; moves land `start + delta / extent` through the one clamp; the
release or leave ends it. The capture (M19) routes the moves to the divider
wherever the pointer is, so a drag past the divider's own bounds still
steps it. The cursor is the column resize on a horizontal split and the row
resize on a vertical one.

## Consequences

- An app has one split vocabulary: the divider says the value and the
  actions, the panes are plain containers, and the ratio is one shared
  state the tree, the keyboard and the pointer cannot disagree about.
- The proportional rule keeps the split under window resizes without an
  app write, and the min/max walls are enforced twice (the handle's
  re-normalization for the announced value, Taffy's own min/max for the
  pixels).
- The divider must be the first pane's child for a drag to reach the
  layout; an app that mounts it elsewhere gets a divider that announces
  but does not resize. The example and the suite pin the wiring.
- **Not done here.** No nesting (a split inside a split is the app mounting
  one as a pane's content), no persistence of the ratio across mounts, no
  double-click-to-reset, no collapse-on-drag-past-the-wall, no touch or
  multi-pointer gesture, and no second value door beyond the two steps (the
  AT's `SetValue` is not advertised, so it is not answered).
- **UNVERIFIED at live AT** (no screen reader was run for this cut): the
  role mapping and the value properties are pinned by the snapshot and the
  sink's tests, not by a live session.
