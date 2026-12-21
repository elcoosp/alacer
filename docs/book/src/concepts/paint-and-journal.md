# Paint and the scene journal

Terms: journal, scene journal, damage

Both renderers replay the same **scene journal**: an append-only, ordered
record of paint operations, layered by node. A layer re-commits only when its
node carries `PAINT`; every other subtree replays untouched.

## The mental model: a ledger of strokes, and a list of what to redo

The journal is the frame's script. The paint pass writes the lines whose node
is dirty and re-reads the cached lines for everything else. Because it is a
*record*, it is also a *replay*: a clean subtree re-emits its recorded range
without visiting its widgets at all.

Damage is the second ledger: the list of screen regions the new script
changed. It is merged into at most three boxes (least-growth merging). If the
budget overflows, or the merged regions cover most of the viewport so
scissoring would not pay, the frame falls back to a full repaint. Correctness
first: partial paint is an optimisation with a defined fallback, never a
risk. A geometry change contributes both the old and the new rect, because
the pixels between them are stale.

```mermaid
flowchart LR
    P["paint pass (PAINT dirty)"] --> J["scene journal (layers)"]
    J --> R["replay clean layers"]
    J --> D["damage merge (at most 3 boxes)"]
    D --> B["backend present"]
    D -->|"overflow or cover ratio"| F["full-frame fallback"]
```

That one design buys three things:

- **Two backends, one truth.** `wgpu` and `tiny-skia`/`softbuffer` consume the
  same journal, and an equivalence fuzz pins partial repaints pixel-equal to
  full renders.
- **Partial paint.** Backends repaint the damage regions only; the same
  damage drives the GPU scissor path and the software dirty-rect blit.
- **Cheap idle.** A static frame replays and presents; it commits nothing,
  and a frame with no damage skips the present entirely.

## A runnable example

```rust
use alacer::core::damage::DamageBuilder;
use alacer::core::geom::{Point, Rect, Size};

let viewport = Size::new(100.0, 100.0);
let mut damage = DamageBuilder::new();
damage.add(Rect::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0)));
damage.add(Rect::new(Point::new(50.0, 50.0), Size::new(10.0, 10.0)));

let frame = damage.finish(viewport);
assert!(!frame.is_full(), "two small regions stay partial");
assert!(!frame.is_empty(), "the present is not skipped");
assert_eq!(frame.regions(viewport).len(), 2);
println!("{}", frame.regions(viewport).len());
// => 2
```

## Common mistakes

- **Re-committing a clean layer.** If a layer is appended whenever paint runs,
  the journal grows every frame and replay loses its point. Append under
  `PAINT`, replay otherwise.
- **Forgetting the old rect on a move.** Damage that names only the new
  position leaves a ghost at the old one. A geometry change is two rects.
- **Treating the three-box budget as a target.** It is a ceiling with an
  escape hatch. Many scattered changes are cheaper as a full frame, and the
  builder is allowed to say so.
- **Assuming damage is exact.** It is conservative by design: merged boxes
  may cover pixels that did not change. That is safe. The unsafe direction is
  missing a pixel, which is why the fallback exists.
- **Skipping the present on a non-empty frame.** `Damage::NONE` means "skip
  the present"; an empty *scene* with damage is a real frame that must be
  presented, or the screen keeps stale pixels.

The journal is specified in
[architecture §9.1](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#91-scene-journal-gpui-design-apache-20-code),
the two-backend decision in
[§9.2](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#92-two-backends-one-journal-adr-2),
and the damage model in
[§9.3](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#93-partial-paint-damage-with-an-escape-hatch).
The masks that decide which layers re-commit are [the invalidation
currency](invalidation-currency.md).
