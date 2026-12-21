# ADR-0245: M264 scope — the virtualized list mounts a window, not the rows

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M264
- **Depends on:** ADR-0193 (the frozen `Widget` contract), ADR-0123 (the set tier), ADR-0056 (the scroll funnel), ADR-0227 (100k evidence is host-scoped), ADR-0011 (the coordinated benchmark corpus)
- **Companion suite:** `crates/alacer-testing/tests/m264_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/virtual_list.rs`
- **Companion corpus:** `crates/alacer-widgets/benches/virtual_list.rs`

## Context

`List` (`crates/alacer-widgets/src/list.rs`) is a clipped viewport that
translates its children by the scroll offset without re-measuring (§8.2 item
4). It is the right scroll story and it says nothing about how many children
exist: the app mounts every row into the arena. At 100,000 rows that is
100,000 retained widgets, 100,000 a11y nodes and 100,000 layout inputs for a
viewport that shows twenty of them. M255 already proved the arena and the
layout engine can *carry* a 100k-node tree (ADR-0227); the question M264
answers is why a list would ever build one.

Nothing virtualized existed: `list.rs` had no window arithmetic, no row pool
and no mount/unmount door, and the truth ledger named the gap ("`list.rs` no
virtualization", `docs/roadmap-production.md` §2).

## Decision

**The window is arithmetic, not tree state.** `VirtualList` declares a row
count, a uniform row height and a viewport, and the embedded `List` carries
the scroll story (offset, clamps, wheel and AT doors, the a11y scroll
position). The window at offset `o` is:

| word | rule |
| --- | --- |
| offset row | `floor(o / row_height)` |
| visible rows | `ceil(viewport / row_height) + 1` — every covered row plus the two partial edges |
| length | `min(rows, visible + 2 × overscan)` |
| first | `min(max(0, offset_row − overscan), rows − length)` |

The `min` on the last line is what keeps the length **constant**: at the top
the window extends below the viewport instead of shrinking, at the bottom it
shifts up, so the pool is one size for the whole scroll (`min(rows, 23)` at a
400-pixel viewport of 20-pixel rows with the default overscan of 1; 25 with
the suite's overscan of 2). The overscan is the app's declaration (default
1): rows mounted beyond each edge so a sub-row scroll crosses without a
mount. A degenerate declaration (zero rows, a non-finite or non-positive row
height or viewport) names no rows — the honest empty window, never a
division by zero.

**Scroll-to-index is the offset.** `scroll_to_index(i)` writes
`i × row_height` through the list's own clamp, so it lands the row at the
viewport top where the span allows it, and at the tail the clamped last
window still covers the row (the window is shifted up to the end, and the
row is inside it). Out-of-range asks clamp to the last row.

**The mount is the app's door.** The retained model's rule holds: a widget
never touches the tree. `VirtualListHandle::mount_window(&mut Arena, NodeId)`
does the arena work the app calls from its patch hook after a scroll (the
widget's `on_scroll` wake is the app's trigger). The pool has exactly the
window's length:

- a row that stays in the window keeps its node **and** its content;
- a leaving row node is **recycled** for an entering row: the place word is
  rewritten on the same node and the content is rebuilt by the builder;
- the surplus is unmounted (or, when the window grows, the surplus mounts);
- the children are re-ordered by row index, so the column lays the window
  out top to bottom under one lead spacer (`first × row_height`) and the
  scroll translation moves it as one strip.

A measurement, not an estimate: at 100k declared rows, the suite's viewport
(400 px, 20-px rows, overscan 2) mounts 25 rows in **52 live nodes** (the
list, the lead spacer, and a row wrapper plus a content label per row) and
the count is unchanged after scrolling. The builder runs only for mounted
rows: startup builds a window's worth of widgets, never 100k.

**The a11y contract for off-screen items.** The container declares
`size_of_set = rows` (the full count, off-screen rows included) and no
`position_in_set` of its own. Each mounted row is a `list_item` (the table
variant: `table_row`) carrying `position_in_set = index`, the row's own
zero-based index. The trait's property is AccessKit's, which is zero-based
(the frozen contract, ADR-0193): the AT-facing ARIA ordinal is `index + 1`,
and the suite asserts both readings. Off-screen rows are **honestly absent**
from the tree because they are not mounted at all — never present-and-hidden
nodes the AT would have to skip. The container's size word is the only thing
that describes them, which is exactly what `aria-setsize` on one container
plus `aria-posinset` on each mounted member expresses.

**The table variant** is the same viewport with the container read as
`table` and the rows as `table_row` (`VirtualList::table`). The grid geometry
beyond the row positions is the mounted cells' own `table_slot` word.

**The bench** is `virtual_list/scroll_100k`: ten one-row scroll-and-remount
steps over a 100k-row declaration. Measured on the Apple M4 host (macOS,
aarch64, 10 CPUs, fingerprint `0a932e6a999c56f9`): median **6.94 µs**
(mean 7.01 µs, MAD 437 ns, 100 samples) for the ten steps, ~694 ns per step.
The corpus grew **211 → 212** by the coordinated rule (ADR-0011): the
baseline is published in `benchmarks/baselines/baselines.json` and the
`same-host` regression gate in `benchmarks/contracts.json`.

## Consequences

- A list's node count is a function of the viewport, never the row count:
  declaring a million rows costs the same tree as declaring a hundred.
- The pool's node identities survive a scroll, so an AT's virtual cursor is
  not chasing re-allocated nodes on every step; only the place word and the
  content of the recycled rows move.
- The window and the offset can disagree for one frame if the app scrolls
  without re-mounting: the widget moves the offset and fires the wake, the
  app's hook mounts. That is the same one-frame contract every app-side
  write has, and the overscan is what makes it invisible for sub-row moves.
- **Host scope, stated plainly.** The baseline header declares the Xeon rig;
  the new entry was measured on the Apple M4 above, so the `same-host` gate
  skips it until the corpus is re-collected on the rig (ADR-0227's rule for
  its own 100k entries). The case still runs and compiles everywhere.
- **Not done here.** No horizontal virtualization (the x axis stays the
  embedded list's scroll story without a column window), no variable row
  heights (uniform is the contract), no pinned/sticky rows, no focus
  management across recycling (the pool keeps identity, but a focused
  content widget that is rebuilt loses focus), and no live-AT session: the
  set/place words are asserted through the AccessKit snapshot, not a screen
  reader. The corpus pin sweep across the `m*_exit_criteria.rs` suites is the
  integration session's coordinated follow-up (ADR-0227's precedent); this
  ADR records the new total.
