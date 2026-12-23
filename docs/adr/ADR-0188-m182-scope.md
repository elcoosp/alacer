# ADR-0188: M182 scope — the growable surface is sealed, the closed shapes stay exhaustive

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M182
- **Inputs:** ADR-0186 (M181 classification: `alacer-core` and `alacer-view` are the seal targets), `docs/production/api-surface.md`, `docs/production/semver-baseline.md`
- **Companion suite:** `crates/alacer-testing/tests/m182_exit_criteria.rs`
- **Companion UI corpus:** `crates/alacer-testing/tests/ui_m182/` (runner: `tests/m182_ui.rs`)

## Context

M181 counted the surface and classified `alacer-core` and `alacer-view` as
**seal** targets: growable public enums, and extension traits meant to be
implemented only by the framework. The semver baseline already carries the
finding this sweep exists for: `alacer-view`'s `PropValue` gained variants
between releases and `cargo-semver-checks` called it a major change.

The design question is not "mark everything `#[non_exhaustive]`". Both
attributes are promises about the future, and each has a cost:

- `#[non_exhaustive]` on an enum forces every downstream match to carry a
  wildcard. Where the match *is* the decision table (a key routed to the
  platform, an error rendered to a message, a primitive replayed by a
  renderer), a wildcard silently swallows a new case: a bug that the
  compiler used to catch.
- `#[non_exhaustive]` on a struct forbids struct-literal construction
  outside the defining crate. Where the type is a configuration or input
  the consumer builds and hands in, that breaks the API with no builder to
  replace it.
- A private-super-trait seal makes a trait unimplementable outside its
  crate. If another workspace crate implements it, the seal forbids the
  framework's own code, not just users.

So the sweep is a classification, not a blanket. The criterion below is the
whole decision; the table is its application to every public enum, every
public struct with public fields, and every public trait in
`alacer-core`, `alacer-view` and `alacer-platform`.

## The criterion

An **enum** is `non_exhaustive` when it is an **open vocabulary** (E1): its
variants name facts, outcomes, refusals, actions or events from a world the
framework does not own, so a new variant is an addition and every
consumer's wildcard is correct by construction. It stays exhaustive when it
is a **closed switch** (E2: a two-state or fixed result shape where a
wildcard arm would be dead code) or a **decision table** (E3: every variant
is an arm some consumer must decide, so a wildcard would hide a missing
arm).

A **struct** is `non_exhaustive` when it is a **framework record** (S1):
produced by a pass in the owning crate and read, never constructed, by
consumers. It stays open when it is a **consumer-built shape** (S2):
configuration, input or a record that workspace or app code builds with a
struct literal and there is no builder to replace it.

A **trait** is **sealed** (T1) when the framework's own pipeline is the only
production implementor and the extension point is a provided adapter. It
stays **open** when it is a documented **consumer seam** (T2) or a
**workspace stage** (T3: another workspace crate implements it, so a
private-super-trait seal would forbid the framework's own crates).

Reason codes in the table: **E1** open vocabulary · **E2** closed switch ·
**E3** decision table · **S1** framework record · **S2** consumer-built
shape · **T1** sealed · **T2** consumer seam · **T3** workspace stage.

## Decision table

Every public enum, public struct with public fields, and public trait in the
three crates. `alacer-core` and `alacer-view` are the M181 seal targets;
`alacer-platform` is included because the row names it and because
`cursor_icon_of` is the canonical E3 case.

| Type | Kind | Decision | Reason |
| --- | --- | --- | --- |
| `A11yAction` | enum | keep-exhaustive | E3 |
| `ActionAsk` | enum | non_exhaustive | E1 |
| `ActionOutcome` | enum | keep-exhaustive | E2 |
| `ActionRefusal` | enum | non_exhaustive | E1 |
| `ActionRider` | enum | non_exhaustive | E1 |
| `AnnounceOutcome` | enum | keep-exhaustive | E3 |
| `AnnounceRefusal` | enum | non_exhaustive | E1 |
| `ArenaStorage` | enum | keep-exhaustive | E2 |
| `AutoCompleteKind` | enum | keep-exhaustive | E3 |
| `BackendError` | enum | non_exhaustive | E1 |
| `BackendPreference` | enum | keep-exhaustive | E2 |
| `BackendRefusal` | enum | non_exhaustive | E1 |
| `ClipboardAction` | enum | non_exhaustive | E1 |
| `ClipboardOutcome` | enum | keep-exhaustive | E2 |
| `ClipboardReadFact` | enum | keep-exhaustive | E2 |
| `ClipboardReadRefusal` | enum | non_exhaustive | E1 |
| `ClipboardRefusal` | enum | non_exhaustive | E1 |
| `ClipboardWriteFact` | enum | keep-exhaustive | E2 |
| `ClipboardWriteRefusal` | enum | non_exhaustive | E1 |
| `CrossAxisAlignment` | enum | keep-exhaustive | E3 |
| `CurrentKind` | enum | keep-exhaustive | E3 |
| `CursorSource` | enum | keep-exhaustive | E2 |
| `CursorStyle` | enum | keep-exhaustive | E3 |
| `DegradationStep` | enum | non_exhaustive | E1 |
| `DescendantsAnswer` | enum | keep-exhaustive | E2 |
| `DiffOp` | enum | non_exhaustive | E1 |
| `Display` | enum | keep-exhaustive | E2 |
| `EditAction` | enum | keep-exhaustive | E3 |
| `Error` | enum | non_exhaustive | E1 |
| `EventPhase` | enum | keep-exhaustive | E2 |
| `EventResponse` | enum | keep-exhaustive | E2 |
| `FlexDirection` | enum | keep-exhaustive | E2 |
| `FocusMove` | enum | non_exhaustive | E1 |
| `FocusMoveOutcome` | enum | keep-exhaustive | E2 |
| `FocusRefusal` | enum | keep-exhaustive | E3 |
| `FocusRider` | enum | keep-exhaustive | E3 |
| `FrameRefusalSpecies` | enum | non_exhaustive | E1 |
| `GesturePhase` | enum | keep-exhaustive | E2 |
| `HasPopupKind` | enum | keep-exhaustive | E3 |
| `HitAnswer` | enum | keep-exhaustive | E2 |
| `HitMiss` | enum | non_exhaustive | E1 |
| `ImageSampling` | enum | keep-exhaustive | E2 |
| `ImeEvent` | enum | keep-exhaustive | E2 |
| `ImePurpose` | enum | non_exhaustive | E1 |
| `InputKind` | enum | keep-exhaustive | E3 |
| `InspectEvent` | enum | keep-exhaustive | E3 |
| `InvalidKind` | enum | keep-exhaustive | E3 |
| `Key` | enum | keep-exhaustive | E3 |
| `KeyEditAction` | enum | non_exhaustive | E1 |
| `KeyEditDriver` | enum | keep-exhaustive | E3 |
| `KeyEditOutcome` | enum | keep-exhaustive | E2 |
| `KeyEditRefusal` | enum | keep-exhaustive | E3 |
| `KeyState` | enum | keep-exhaustive | E2 |
| `KeymapConsult` | enum | keep-exhaustive | E3 |
| `LabelSource` | enum | non_exhaustive | E1 |
| `MainAxisAlignment` | enum | keep-exhaustive | E3 |
| `MeasureSpec` | enum | keep-exhaustive | E2 |
| `MouseButton` | enum | keep-exhaustive | E3 |
| `PassKind` | enum | non_exhaustive | E1 |
| `PathAnswer` | enum | keep-exhaustive | E2 |
| `PathMiss` | enum | non_exhaustive | E1 |
| `PlatformError` | enum | non_exhaustive | E1 |
| `PlatformEvent` | enum | non_exhaustive | E1 |
| `PlatformRefusal` | enum | non_exhaustive | E1 |
| `PointerEvent` | enum | keep-exhaustive | E3 |
| `Politeness` | enum | keep-exhaustive | E2 |
| `PreeditAction` | enum | keep-exhaustive | E2 |
| `Primitive` | enum | keep-exhaustive | E3 |
| `PropValue` | enum | non_exhaustive | E1 |
| `RangeBound` | enum | keep-exhaustive | E2 |
| `ReconcileRefusal` | enum | non_exhaustive | E1 |
| `Role` | enum | keep-exhaustive | E3 |
| `RouteDropRider` | enum | keep-exhaustive | E3 |
| `RouteDropSpecies` | enum | non_exhaustive | E1 |
| `ScrollAction` | enum | non_exhaustive | E1 |
| `ScrollIntoViewOutcome` | enum | non_exhaustive | E1 |
| `ScrollIntoViewRefusal` | enum | non_exhaustive | E1 |
| `ScrollOrientation` | enum | keep-exhaustive | E2 |
| `ScrollOutcome` | enum | keep-exhaustive | E2 |
| `ScrollRefusal` | enum | non_exhaustive | E1 |
| `ScrollUnit` | enum | keep-exhaustive | E2 |
| `Seam` | enum | non_exhaustive | E1 |
| `SiblingsAnswer` | enum | keep-exhaustive | E2 |
| `SortDirection` | enum | keep-exhaustive | E3 |
| `TableSlot` | enum | keep-exhaustive | E3 |
| `TextWriteAction` | enum | non_exhaustive | E1 |
| `TextWriteOutcome` | enum | keep-exhaustive | E2 |
| `TextWriteRefusal` | enum | non_exhaustive | E1 |
| `TextWriteSource` | enum | keep-exhaustive | E2 |
| `TitlebarStyle` | enum | non_exhaustive | E1 |
| `ToggleState` | enum | keep-exhaustive | E3 |
| `ValueAction` | enum | non_exhaustive | E1 |
| `ValueOutcome` | enum | keep-exhaustive | E2 |
| `ValueRefusal` | enum | non_exhaustive | E1 |
| `WordDirection` | enum | keep-exhaustive | E2 |
| `A11yDelta` | struct | keep | S2 |
| `A11yEchoRecord` | struct | keep | S2 |
| `ActionRecord` | struct | keep | S2 |
| `AnnounceRecord` | struct | keep | S2 |
| `Announcement` | struct | non_exhaustive | S1 |
| `BringIntoViewAsk` | struct | non_exhaustive | S1 |
| `ClipboardImage` | struct | keep | S2 |
| `ClipboardRecord` | struct | keep | S2 |
| `Color` | struct | non_exhaustive | S1 |
| `Compose` | struct | non_exhaustive | S1 |
| `CursorRecord` | struct | keep | S2 |
| `DirtyNode` | struct | keep | S2 |
| `EdgeActivation` | struct | keep | S2 |
| `EditRecord` | struct | keep | S2 |
| `FocusLanding` | struct | keep | S2 |
| `FocusRecord` | struct | keep | S2 |
| `FrameCounters` | struct | non_exhaustive | S1 |
| `FrameRefusalRecord` | struct | keep | S2 |
| `FrameReport` | struct | non_exhaustive | S1 |
| `FrameSummary` | struct | keep | S2 |
| `GestureRecord` | struct | keep | S2 |
| `Glyph` | struct | keep | S2 |
| `GlyphBitmap` | struct | keep | S2 |
| `GlyphInk` | enum | keep-exhaustive | E3 |
| `GlyphKey` | struct | keep | S2 |
| `GlyphRun` | struct | keep | S2 |
| `HorizontalScrollFact` | struct | keep | S2 |
| `Image` | struct | keep | S2 |
| `ImeRequest` | struct | non_exhaustive | S1 |
| `InputRecord` | struct | keep | S2 |
| `JournalStats` | struct | keep | S2 |
| `KeyEditRecord` | struct | keep | S2 |
| `KeyEvent` | struct | keep | S2 |
| `KeyRecord` | struct | keep | S2 |
| `LayoutError` | struct | keep | S2 |
| `Modifiers` | struct | keep | S2 |
| `Palette` | struct | keep | S2 |
| `PassRun` | struct | non_exhaustive | S1 |
| `PassTiming` | struct | keep | S2 |
| `PatchReport` | struct | keep | S2 |
| `Pixels` | struct | non_exhaustive | S1 |
| `PlacedGlyph` | struct | keep | S2 |
| `PreeditRecord` | struct | keep | S2 |
| `Quad` | struct | keep | S2 |
| `ReconcileResult` | struct | non_exhaustive | S1 |
| `RouteDropRecord` | struct | keep | S2 |
| `SceneSnapshot` | struct | keep | S2 |
| `ScrollAxisLanding` | struct | keep | S2 |
| `ScrollAxisPosition` | struct | keep | S2 |
| `ScrollIntoViewLanding` | struct | non_exhaustive | S1 |
| `ScrollLanding` | struct | keep | S2 |
| `ScrollPosition` | struct | keep | S2 |
| `ScrollRecord` | struct | keep | S2 |
| `SettingRecord` | struct | keep | S2 |
| `SignalWrite` | struct | keep | S2 |
| `Size2` | struct | keep | S2 |
| `Slot` | struct | non_exhaustive | S1 |
| `Style` | struct | keep | S2 |
| `TextSelection` | struct | keep | S2 |
| `TextSpec` | struct | keep | S2 |
| `TextWriteRecord` | struct | keep | S2 |
| `ThemeRecord` | struct | keep | S2 |
| `TreeNode` | struct | keep | S2 |
| `TreeSnapshot` | struct | keep | S2 |
| `ValueRange` | struct | non_exhaustive | S1 |
| `ValueRecord` | struct | keep | S2 |
| `ViewNode` | struct | non_exhaustive | S1 |
| `ViewPatchRecord` | struct | keep | S2 |
| `WordSegment` | struct | keep | S2 |
| `A11ySink` | trait | keep-open | T3 |
| `AnimatedProperty` | enum | keep-exhaustive | E3 |
| `AnimatedValue` | enum | keep-exhaustive | E2 |
| `Animation` | enum | keep-exhaustive | E2 |
| `AnimationReport` | struct | keep | S2 |
| `Argument` | enum | keep-exhaustive | E3 |
| `ClipboardSeam` | trait | keep-open | T2 |
| `CloseRequest` | enum | keep-exhaustive | E3 |
| `DecimalFormatting` | trait | keep-open | T3 |
| `Density` | enum | keep-exhaustive | E2 |
| `DeviceAction` | enum | keep-exhaustive | E3 |
| `DeviceLoss` | enum | keep-exhaustive | E3 |
| `DialogAnswer` | enum | keep-exhaustive | E3 |
| `DialogBackend` | trait | keep-open | T2 |
| `DialogError` | enum | non_exhaustive | E1 |
| `DialogOutcome` | enum | non_exhaustive | E1 |
| `DialogRequest` | enum | keep-exhaustive | E3 |
| `Direction` | enum | keep-exhaustive | E2 |
| `Easing` | enum | keep-exhaustive | E2 |
| `Edges` | struct | keep | S2 |
| `GlyphSource` | trait | keep-open | T3 |
| `InspectObserver` | trait | keep-open | T2 |
| `KeymapSeam` | trait | keep-open | T2 |
| `LayoutEngine` | trait | keep-open | T3 |
| `Lerp` | trait | keep-open | T2 |
| `LocaleError` | enum | non_exhaustive | E1 |
| `MeasureFn` | trait | keep-open | T3 |
| `MenuAction` | enum | non_exhaustive | E1 |
| `MenuEntry` | enum | keep-exhaustive | E3 |
| `MessageButtons` | enum | keep-exhaustive | E3 |
| `MessageLevel` | enum | keep-exhaustive | E3 |
| `MessageMiss` | struct | non_exhaustive | S1 |
| `MultiWindowDriver` | trait | keep-open | T2 |
| `MultiWindowPlatform` | trait | keep-open | T2 |
| `NativeMenuError` | enum | non_exhaustive | E1 |
| `PaintSink` | trait | sealed | T1 |
| `Platform` | trait | keep-open | T2 |
| `PlatformDriver` | trait | keep-open | T2 |
| `PlatformWindow` | trait | keep-open | T2 |
| `PluralCategory` | enum | keep-exhaustive | E3 |
| `PluralRules` | trait | keep-open | T3 |
| `PresentOutcome` | enum | keep-exhaustive | E3 |
| `Radius` | struct | keep | S2 |
| `RadiusStep` | enum | keep-exhaustive | E2 |
| `Relevance` | struct | keep | S2 |
| `SceneJournal` | trait | keep-open | T3 |
| `SettingComposer` | trait | keep-open | T2 |
| `SettingSeam` | trait | keep-open | T2 |
| `SpaceStep` | enum | keep-exhaustive | E2 |
| `Spacing` | struct | keep | S2 |
| `SurfaceAction` | enum | keep-exhaustive | E3 |
| `SurfaceFault` | enum | keep-exhaustive | E3 |
| `TextSeam` | trait | keep-open | T2 |
| `ThemeSeam` | trait | keep-open | T2 |
| `ThemeTokens` | struct | keep | S2 |
| `TimeSeam` | trait | keep-open | T2 |
| `TimelineFrame` | struct | keep | S2 |
| `TrayBackend` | trait | keep-open | T2 |
| `TrayEntry` | enum | keep-exhaustive | E3 |
| `TrayError` | enum | non_exhaustive | E1 |
| `TrayEvent` | enum | keep-exhaustive | E3 |
| `Typography` | struct | keep | S2 |
| `ViewRefusal` | enum | non_exhaustive | E1 |
| `Widget` | trait | keep-open | T2 |
| `WindowCommand` | enum | keep-exhaustive | E3 |
| `WindowState` | struct | keep | S2 |

Counts: 94 enums (36 `non_exhaustive`, 58 exhaustive), 67 structs (14
`non_exhaustive`, 53 open), 15 traits (1 sealed, 14 open).

## The seal

`PaintSink` is the one trait that qualifies as T1. Its production
implementor is the pipeline's crate-private journal adapter in
`alacer-core`; every other impl in the workspace is test or demo code. It is
sealed with the private-super-trait pattern:

```rust
pub trait PaintSink: sealed::Sealed { /* methods */ }
pub(crate) mod sealed { pub trait Sealed {} }
```

The methods stay usable through the trait object, and the extension point
moves to two provided sinks: `Vec<Primitive>` (collects the stream) and
`FnSink` (wraps a closure). The workspace's test and demo impls were migrated
to those, so nothing lost a capability.

Every other trait stays open, and the table records why. The reason is not
timidity: `LayoutEngine`, `A11ySink`, `SceneJournal`, `GlyphSource` and
`MeasureFn` are implemented by `alacer-layout`, `alacer-a11y`,
`alacer-render` and `alacer-text`; a hard seal would forbid the
framework's own crates. `Widget`, `ThemeSeam`, `SettingSeam`,
`SettingComposer`, `ClipboardSeam`, `KeymapSeam`, `TimeSeam`, `TextSeam`
and `InspectObserver` are documented extension points, and `PaintSink`'s
consumers now compose `Vec<Primitive>` or `FnSink`.

## Semver rationale

- **Adding a variant to a `#[non_exhaustive]` enum is not a breaking
  change.** Downstream matches must already carry a wildcard, so a new
  variant compiles everywhere. This is exactly the `PropValue` finding:
  without the attribute the same addition is a major change.
- **Adding a field to a `#[non_exhaustive]` struct is not a breaking
  change** for the same reason: consumers cannot construct it, and their
  patterns already use `..`.
- **Adding the attribute is itself a breaking change for a downstream
  crate that matched exhaustively.** Pre-1.0 that is a minor bump (the
  workspace's rule), and it is why the sweep lands now, before the 1.0
  freeze, not after it.
- **Sealing a trait is breaking for external implementors.** `PaintSink`
  is the only one, its external impls were test/demo code, and the
  pre-1.0 window is the time to pay it.

The advisory G15 job (`cargo-semver-checks` vs the last tag) already runs
with `continue-on-error` until M190; this ADR is the note that its
`PropValue`-class findings are now structurally impossible for the sealed
types. No CI change rides this row.

## Consequences

- A new variant of a sealed enum or field of a sealed struct is a minor
  change, priced at the point of addition.
- The exhaustive types keep their compiler-checked decision tables: a new
  variant of `Role`, `A11yAction`, `Key`, `PointerEvent`, `Primitive` or
  `CursorStyle` still fails every mapping that forgot it.
- The UI corpus (`tests/ui_m182/`) proves both refusals compile-fail:
  `sealed_trait_impl` (E0277, `Sealed` not satisfied) and
  `non_exhaustive_match` (E0004, `_` not covered). The m182 suite checks the
  corpus and this table agree with the source.
- **Not done here.** No builder for the S2 structs (Sealing them needs one,
  and that is not this row); no seal for the T3 stage traits (it would need
  moving their implementors into `alacer-core`); no API snapshot or
  blocking semver gate (M190/M303); no CI wiring of the UI corpus into G17
  (it runs as `cargo test -p alacer-testing --test m182_ui`).
