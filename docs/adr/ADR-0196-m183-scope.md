# ADR-0196: M183 scope — the prelude is a curated list, the root is audited

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M183
- **Depends on:** ADR-0186 (M181, the surface audit), ADR-0188 (M182, the seal)
- **Companion suite:** `crates/alacer-testing/tests/m183_exit_criteria.rs`

## Context

The facade is the one crate an app imports, and it carried two globs:
`alacer::prelude` re-exported `alacer_core::prelude::*` plus a handful of
facade-only names, and the crate root re-exported the same core prelude
again. A glob is not a decision: every name core's prelude gains appears
at the facade automatically, in two places, without anyone asking whether
an app needs it. The M181 audit counted the facade as 38 public items and
classified it "nothing here is accidental" - but two of those 38 *were*
the globs, and the 38 hid the ~88 names they carried.

The prelude's job is narrow: a view and a widget should compile after one
import. The rest - the pipeline, the widget canon, the testing harness,
the theme/settings/time seams, the inspect records - is import-on-demand
vocabulary, and keeping it in the prelude makes the app's namespace a
copy of the framework's internals.

## Decision

1. **`alacer::prelude` is an explicit list, never a glob.** It carries
   exactly the words a view and a widget need: `rsx!`, the `Widget`
   contract (trait and derive), `Role`, `ViewNode`, `EventResponse`, the
   common input words (events, keys, pointer, modifiers, IME, scroll), the
   geometry/colour/invalidation words, and the app-facing reactive
   surface (`Flux`, `FluxRwSignal`, `RenderBinding`). `FluxRwSignal` is
   added: the examples take it in view signatures and previously had to
   reach past the prelude for it.
2. **The facade root keeps only what its own API speaks.** `PassPipeline`
   is the return and parameter of `pipeline_default`, `mount_view` and
   `run_window`; `Widget` is the trait beside the `Widget` derive already
   re-exported there. Every other name the root glob carried is kept for
   one minor as a `#[deprecated]` re-export with a note pointing at
   `alacer::prelude` or `alacer::core`, then retires.
3. **No adopted-core leak.** Every prelude `pub use` path starts with
   `crate::` or `alacer_`; nothing re-exports `reactive_graph`, `taffy`,
   `accesskit`, `winit` or any other adopted crate. The suite parses the
   prelude source and enforces this textually; the facade's own
   `tests/prelude_compiles.rs` compiles a use of every prelude item.
4. **The documentation is executable.** The tables below are parsed by the
   suite: the `keep` rows must equal the prelude source exactly, and every
   root decision must match the re-export's presence and deprecation.

### Prelude policy

The prelude carries *view + widget* vocabulary and not the tiers around
it: no `PassPipeline` (the pipeline is `pipeline_default`'s return and is
at the root), no `alacer::widgets` canon, no `alacer::testing` harness, no
theme/settings/time seams, no inspect records, no trail constants. Those
are imported where they are used, which keeps an app's `use` list honest
about what it touches.

### The prelude

Every name the M183 prelude can carry (core's prelude plus the facade's
own additions), and the decision. `keep` rows are exactly the source list;
`move` rows leave the prelude but stay reachable at the path named.

| Scope | Item | Decision | Reachable at |
| --- | --- | --- | --- |
| prelude | `A11yAction` | keep | `alacer::prelude` |
| prelude | `ActionRecord` | move | `alacer::core::inspect` |
| prelude | `Arena` | move | `alacer::core::arena` |
| prelude | `BringIntoViewAsk` | move | `alacer::core::widget` |
| prelude | `CanonComposer` | move | `alacer::core::settings` |
| prelude | `CanonPalette` | move | `alacer::core::theme` |
| prelude | `CanonSettings` | move | `alacer::core::settings` |
| prelude | `Change` | keep | `alacer::core::mask` |
| prelude | `Chord` | move | `alacer::core::keymap` |
| prelude | `ClipboardRecord` | move | `alacer::core::inspect` |
| prelude | `Color` | keep | `alacer::core::color` |
| prelude | `CrossAxisAlignment` | move | `alacer::core::style` |
| prelude | `CursorRecord` | move | `alacer::core::inspect` |
| prelude | `CursorStyle` | move | `alacer::core::cursor` |
| prelude | `Damage` | move | `alacer::core::damage` |
| prelude | `Display` | move | `alacer::core::style` |
| prelude | `EventPhase` | keep | `alacer::core::events` |
| prelude | `EventResponse` | keep | `alacer::prelude` |
| prelude | `FactShape` | move | `alacer::core::settings` |
| prelude | `Flux` | keep | `alacer::core::flux` |
| prelude | `FluxRwSignal` | keep | `alacer::prelude` |
| prelude | `GestureRecord` | move | `alacer::core::inspect` |
| prelude | `GlyphSource` | move | `alacer::core::GlyphSource` |
| prelude | `HorizontalScrollFact` | move | `alacer::core::inspect` |
| prelude | `HotView` | move | `alacer::view::HotView` |
| prelude | `ImeEvent` | keep | `alacer::core::events` |
| prelude | `InspectEvent` | move | `alacer::core::inspect` |
| prelude | `InspectObserver` | move | `alacer::core::inspect` |
| prelude | `InvalidKind` | move | `alacer::core::widget` |
| prelude | `Key` | keep | `alacer::core::events` |
| prelude | `KeyEditOutcome` | move | `alacer::core::inspect` |
| prelude | `KeyEditRecord` | move | `alacer::core::inspect` |
| prelude | `KeyEditRefusal` | move | `alacer::core::inspect` |
| prelude | `KeyEvent` | keep | `alacer::core::events` |
| prelude | `KeyRecord` | move | `alacer::core::inspect` |
| prelude | `KeyState` | keep | `alacer::core::events` |
| prelude | `Keymap` | move | `alacer::core::keymap` |
| prelude | `KeymapConsult` | move | `alacer::core::keymap` |
| prelude | `KeymapSeam` | move | `alacer::core::keymap` |
| prelude | `KioskComposer` | move | `alacer::core::settings` |
| prelude | `LabelSource` | keep | `alacer::prelude` |
| prelude | `MainAxisAlignment` | move | `alacer::core::style` |
| prelude | `ManualClock` | move | `alacer::core::time` |
| prelude | `MeasureFn` | move | `alacer::core::MeasureFn` |
| prelude | `Modifiers` | keep | `alacer::core::events` |
| prelude | `MonotonicClock` | move | `alacer::core::time` |
| prelude | `MouseButton` | keep | `alacer::core::events` |
| prelude | `NodeId` | move | `alacer::core::arena` |
| prelude | `PaintSink` | move | `alacer::core::PaintSink` |
| prelude | `Palette` | move | `alacer::core::theme` |
| prelude | `PassKind` | move | `alacer::core::passes` |
| prelude | `PassPipeline` | move | `alacer::core::passes` |
| prelude | `PatchReport` | move | `alacer::view::PatchReport` |
| prelude | `Point` | keep | `alacer::core::geom` |
| prelude | `PointerEvent` | keep | `alacer::core::events` |
| prelude | `Politeness` | move | `alacer::core::announce` |
| prelude | `PreeditRecord` | move | `alacer::core::inspect` |
| prelude | `Rect` | keep | `alacer::core::geom` |
| prelude | `RenderBinding` | keep | `alacer::core::flux` |
| prelude | `Role` | keep | `alacer::prelude` |
| prelude | `ScrollAxisLanding` | move | `alacer::core::widget` |
| prelude | `ScrollOrientation` | keep | `alacer::prelude` |
| prelude | `ScrollRecord` | move | `alacer::core::inspect` |
| prelude | `ScrollUnit` | keep | `alacer::prelude` |
| prelude | `SettingComposer` | move | `alacer::core::settings` |
| prelude | `SettingRecord` | move | `alacer::core::inspect` |
| prelude | `SettingSeam` | move | `alacer::core::settings` |
| prelude | `ShapedComposer` | move | `alacer::core::settings` |
| prelude | `Size` | keep | `alacer::core::geom` |
| prelude | `Style` | move | `alacer::core::style` |
| prelude | `TRAIL_RING_CAP` | move | `alacer::core::trail` |
| prelude | `TableSlot` | move | `alacer::core::widget` |
| prelude | `Tee` | move | `alacer::core::inspect` |
| prelude | `TextSelection` | move | `alacer::core::widget` |
| prelude | `TextWriteRecord` | move | `alacer::core::inspect` |
| prelude | `ThemeRecord` | move | `alacer::core::inspect` |
| prelude | `ThemeSeam` | move | `alacer::core::theme` |
| prelude | `TimeSeam` | move | `alacer::core::time` |
| prelude | `ToggleState` | move | `alacer::core::widget` |
| prelude | `TrailLog` | move | `alacer::core::trail` |
| prelude | `ValueRecord` | move | `alacer::core::inspect` |
| prelude | `Vector` | keep | `alacer::core::geom` |
| prelude | `ViewNode` | keep | `alacer::prelude` |
| prelude | `ViewRoot` | move | `alacer::view::ViewRoot` |
| prelude | `Widget` | keep | `alacer::prelude` |
| prelude | `WidgetMut` | move | `alacer::core::arena` |
| prelude | `announce` | move | `alacer::core::announce` |
| prelude | `default_registry` | move | `alacer::widgets::default_registry` |
| prelude | `rsx` | keep | `alacer::prelude` |

### The facade root

The old `pub use alacer_core::prelude::*;` at `alacer`'s root, item by item.
`keep` rows stay as deliberate re-exports; `deprecate` rows stay reachable
for one minor with a `#[deprecated]` note, then retire.

| Scope | Item | Decision | Reachable at |
| --- | --- | --- | --- |
| root | `ActionRecord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Arena` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `BringIntoViewAsk` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `CanonComposer` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `CanonPalette` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `CanonSettings` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Change` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Chord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `ClipboardRecord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Color` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `CrossAxisAlignment` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `CursorRecord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `CursorStyle` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Damage` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Display` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `EventPhase` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `EventResponse` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `FactShape` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Flux` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `GestureRecord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `HorizontalScrollFact` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `ImeEvent` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `InspectEvent` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `InspectObserver` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `InvalidKind` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Key` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `KeyEditOutcome` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `KeyEditRecord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `KeyEditRefusal` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `KeyEvent` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `KeyRecord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `KeyState` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Keymap` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `KeymapConsult` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `KeymapSeam` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `KioskComposer` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `LabelSource` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `MainAxisAlignment` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `ManualClock` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Modifiers` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `MonotonicClock` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `MouseButton` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `NodeId` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Palette` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `PassKind` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `PassPipeline` | keep | `alacer::core` / `alacer::prelude` |
| root | `Point` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `PointerEvent` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Politeness` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `PreeditRecord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Rect` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `RenderBinding` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Role` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `ScrollAxisLanding` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `ScrollOrientation` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `ScrollRecord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `ScrollUnit` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `SettingComposer` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `SettingRecord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `SettingSeam` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `ShapedComposer` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Size` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Style` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `TRAIL_RING_CAP` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `TableSlot` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Tee` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `TextSelection` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `TextWriteRecord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `ThemeRecord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `ThemeSeam` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `TimeSeam` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `ToggleState` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `TrailLog` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `ValueRecord` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Vector` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `Widget` | keep | `alacer::core` / `alacer::prelude` |
| root | `WidgetMut` | deprecate | `alacer::core` / `alacer::prelude` |
| root | `announce` | deprecate | `alacer::core` / `alacer::prelude` |

## Consequences

- `use alacer::prelude::*;` is now small enough to read in one screen and
  stable by construction: a new core-prelude name no longer reaches it.
- The root's core-prelude re-exports are deprecated, not removed: no
  consumer breaks this minor, and the next minor can delete the block.
- Examples that leaned on the prelude for the time seam now import
  `alacer_core::time` directly - the example is the documentation of the
  curated boundary, not an exception to it.
- Public-API diff (`cargo public-api -p alacer --simplified`): 38 items
  before (two of them the globs), 127 after - the globs expanded into the
  names they carried, none added or dropped at the root this minor (76 of
  the 78 core-prelude names are deprecated, `PassPipeline` and `Widget`
  stay). The prelude is 26 names after: `FluxRwSignal` added, the other 25
  kept from the old 88, and 63 moved to their owning module (the table
  above). The moves are semver-visible; the facade is pre-1.0 (0.17) and the
  deprecation policy covers the root, while the prelude curation is this
  milestone's own decision.

## Limits

- `#[deprecated]` on a re-export warns only for downstream users (rustc
  does not warn in the defining crate), so the suite checks the attribute's
  presence in the source rather than a warning.
- The "counter example still compiles" leg is CI's
  `cargo check -p alacer --examples`; the suite checks the example exists
  and imports the prelude, and the example gate runs the compile.
- The compile probe lives in `crates/alacer/tests/prelude_compiles.rs`, not
  in the exit suite: `alacer-testing` sits below `alacer` in the DAG and
  cannot import it. The probe proves each prelude name resolves and is
  usable at its type; it does not exercise each name's runtime semantics
  (their own crates' suites do), and the exit suite keeps the probe's name
  list in step with the prelude source.
