# Error taxonomy

> Scope: `alacer-core` and `alacer-platform` (M168, ADR-0179).
> Machine-readable species: every refusal enum's `species()` and `ALL`
> in `crates/alacer-core/src/error.rs`; the platform's in
> `crates/alacer-platform/src/lib.rs` and `wgpu_backend.rs`.
> Exit gate: `crates/alacer-testing/tests/m168_exit_criteria.rs`.

Alacer refuses instead of munging. A refusal is always data: a typed
enum variant, never a bare `String`, never a silent `false`, never a panic
for a recoverable failure. This document is the one place that names the
whole vocabulary, what each name means, and what a caller can do about it.

## Naming rules

A **species** is a stable, machine-readable name:

1. It is dotted lowercase `snake_case`: `<seam>.<variant>`, with an
   optional sub-seam in the middle (`clipboard.write.unnamed`).
2. The first segment is the [`Seam`] the refusal belongs to (`frame`,
   `focus`, `scroll`, `clipboard`, `text_write`, `value`, `action`,
   `announce`, `platform`).
3. The last segment is the variant's own `snake_case` name. Underscores
   separate words; there are no spaces, capitals, or punctuation.
4. A species is **globally unique**. Two seams may share a concept
   (`value.unavailable`, `action.unavailable`, `text_write.unavailable`
   are the same availability tier spoken at three doors), but never a
   species: the seam prefix is what keeps them apart.
5. A species is **stable**. Renaming one is a breaking change for every
   consumer that keys on it, and needs a deprecation note in this table.

The inspector's wire tags (`ClipboardRefusal::name()` and its siblings)
are a *different* vocabulary: unqualified, pinned by the protocol
document, and unchanged by this taxonomy. `species()` is the qualified
name; `name()` is the wire tag. A record streams `name()`; a consumer
that wants one key across seams uses `species()`.

## Taxonomy

Every row is a variant that exists in code. The m168 suite parses this
table and fails if a row and an enum variant disagree in either
direction.

| Species | Seam | Meaning | Recovery |
| --- | --- | --- | --- |
| `frame.layout_error` | frame | The tick's layout stage failed (the engine's own error, or masks outlived their tree). | Fix the tree or the layout input; the frame did not compose. |
| `frame.layout_refused` | frame | The layout stage refused while composing a frame. | Same as `frame.layout_error`; the refusal record carries the node when known. |
| `frame.render_failed` | frame | The backend's renderer refused a draw. | Check the backend and GPU state; the window's pixels are stale. |
| `frame.partial_repaint_failed` | frame | A scissored partial repaint failed. | The framebuffer survives; force a full frame to repair. |
| `frame.framebuffer_lost` | frame | The software path's persistent framebuffer could not be built. | Present is skipped until a framebuffer allocates; reduce the surface or retry. |
| `frame.present_failed` | frame | The backend refused to surface a drawn frame. | Check the surface/window state; the frame was never shown. |
| `focus.no_candidates` | focus | No candidate is available to focus. | Mount focusable, available controls, or widen the scope. |
| `focus.dead_scope` | focus | The scoped walk named a dead scope. | Re-resolve the scope id against the live arena. |
| `focus.no_geometry` | focus | A directional move ran before layout wrote bounds. | Tick once, then move. |
| `focus.nothing_in_direction` | focus | No candidate lies in the requested direction. | Choose another direction; space never wraps. |
| `focus.already_focused` | focus | The walk resolved to the already-focused node. | Treat as a no-op; there is nowhere else to go. |
| `scroll.into_view_unknown_node` | scroll | The bring-into-view target is not live. | Re-resolve the id; a stale handle has no geometry. |
| `scroll.into_view_not_laid_out` | scroll | The target is live but has no bounds yet. | Tick once, then ask again. |
| `scroll.into_view_no_scrollable_ancestor` | scroll | Nothing above the target scrolls. | Put the target inside a scroll container. |
| `scroll.into_view_no_scroll_door` | scroll | The ancestor claims the scroll slot but has no bring-into-view door. | Implement the widget's bring-into-view door. |
| `scroll.no_scrollable_content` | scroll | The content fits the viewport; nothing scrolls. | No action needed; the offset is already valid. |
| `scroll.non_finite_ask` | scroll | The scroll ask was not a finite scalar. | Sanitize the delta before asking. |
| `scroll.non_finite_content` | scroll | The content height was not finite. | Fix the layout size; the state kept its offset. |
| `clipboard.no_selection` | clipboard | A copy or cut asked for a selection the field did not carry. | Select something first; the door never invents content. |
| `clipboard.empty_clipboard` | clipboard | The paste had nothing usable to read. | Copy text first; the engine species names why the read failed. |
| `clipboard.write_refused` | clipboard | The platform refused the write. | A cut that refused did not delete; check permissions or the engine species. |
| `clipboard.write.unnamed` | clipboard | The engine answered only its `bool`. | Adopt an engine that names its refusal, or accept the honest absence. |
| `clipboard.write.unsupported` | clipboard | No clipboard subsystem is available. | Run where a clipboard exists, or degrade gracefully. |
| `clipboard.write.occupied` | clipboard | Another party held the clipboard. | Retry after the holder releases it. |
| `clipboard.write.conversion` | clipboard | The payload could not be converted to the platform format. | Send plain text, or convert before writing. |
| `clipboard.write.os_error` | clipboard | The platform gave an unclassifiable error. | Inspect the engine-side trace; retry or surface to the user. |
| `clipboard.read.unnamed` | clipboard | The engine answered only its `Option`. | Adopt an engine that names its refusal, or accept the honest absence. |
| `clipboard.read.unsupported` | clipboard | No clipboard subsystem, or it cannot open. | Run where a clipboard exists, or degrade gracefully. |
| `clipboard.read.empty` | clipboard | The clipboard carries no content. | Copy something first. |
| `clipboard.read.non_text` | clipboard | The clipboard holds content that is not text. | Ask for a text format, or handle the payload yourself. |
| `clipboard.read.os_error` | clipboard | The platform gave an unclassifiable error. | Inspect the engine-side trace; retry or surface to the user. |
| `value.unavailable` | value | The control is held unavailable. | Enable it, or leave the value as the app wrote it. |
| `value.invalid_payload` | value | The AT payload was not a number. | Send a numeric payload. |
| `value.non_finite_value` | value | The payload parsed but was not finite. | Send a finite scalar. |
| `value.no_write_door` | value | The control has no write door for the action. | Use a control that supports the write. |
| `text_write.unavailable` | text_write | The field is unavailable. | Enable it first. |
| `text_write.read_only` | text_write | The field's value belongs to the app. | Change it through the app's own state, not the AT door. |
| `key_edit.unavailable` | key_edit | The field is held unavailable. | Enable it first; the framework keeps routed keys. |
| `key_edit.empty_selection` | key_edit | A payloadless copy or cut found an empty selection. | Select something first. |
| `key_edit.read_only` | key_edit | The field is read-only for write edits. | Read doors still answer; write through the app. |
| `action.no_door` | action | The target has no door for the ask. | Aim the ask at a control that supports it. |
| `action.unavailable` | action | The control is held unavailable. | Enable it first. |
| `announce.empty_text` | announce | The speech act's text was empty or whitespace. | Send non-empty text. |
| `announce.no_root` | announce | No root is mounted for the live region. | Mount a root before announcing. |
| `platform.loop` | platform | The winit loop failed to start or run. | Inspect the wrapped event-loop error; the chain is kept. |
| `platform.window` | platform | Window creation failed. | Inspect the OS error; the chain is kept. |
| `platform.backend.no_adapter` | platform | No wgpu adapter matched the surface. | Run on a GPU host, or set `ALACER_SOFTWARE=1`. |
| `platform.backend.surface_creation` | platform | Surface creation from the raw handle failed. | Inspect the wrapped `CreateSurfaceError`. |
| `platform.backend.no_device` | platform | Device or queue creation failed. | Inspect the wrapped `RequestDeviceError`. |
| `platform.backend.surface` | platform | A wgpu surface operation failed. | Inspect the wrapped `wgpu::Error`; recover the surface if lost. |
| `platform.backend.readback` | platform | Headless readback failed. | The failing stage rides the message; check the device and poll. |
| `platform.softbuffer` | platform | The softbuffer path failed at startup. | Inspect the wrapped `SoftBufferError`; the chain is kept. |
| `platform.backend_unavailable` | platform | The requested present path was not compiled in. | Enable `backend-wgpu` or `backend-softbuffer`, or ask for one that is. |

## View build refusals (M273)

The view/mount seam joined the umbrella in M273 (ADR-0204). The
infallible `ViewRoot::mount` / `ViewRoot::update` keep their panicking
contract; the `try_mount` / `try_update` doors answer these typed
refusals instead, and `try_tick` carries the pipeline's `LayoutError`
into the same umbrella. They are listed apart from the M168 table above
because they are the view tier's vocabulary, not one of the core or
platform seams M168 audited.

| Species | Seam | Meaning | Recovery |
| --- | --- | --- | --- |
| `view.unknown_element` | view | The view named an element no registry entry backs. | Register the element, or fix the `rsx!` typo. |
| `view.root_element_changed` | view | An update asked the mounted root to change its element type. | Mount a new `ViewRoot`; the root type is fixed for a mount. |
| `view.duplicate_key` | view | A sibling list named the same reconciliation key twice. | Make keys unique within the sibling list. |

Validation is read-only and runs before the arena is touched, so a
refused `try_*` call leaves the mounted tree exactly as it was.

## Panic recovery is refused

Alacer's error boundary is for `Err`, never for unwinding. Rust cannot
safely catch every panic: `panic = "abort"` never unwinds at all, a
poisoned lock has already lost its invariant, FFI frames and allocation
failure are not unwind-safe, and a panic may carry state that is not
safe to observe after unwinding. A `catch_unwind` that appears to work
in a test can therefore miss in production, and a framework that
pretends otherwise hides a bug behind a fallback.

So a panic in Alacer is a bug that aborts the app, not something the
framework recovers from. The M167 policy (ADR-0172) keeps the remaining
seams reasoned and ratcheted; M273 adds no `catch_unwind` to framework
source. The m273 suite greps the framework `src` trees for it and fails
on a hit, excluding inline `#[cfg(test)]` modules (where catching a
panic to assert it is legitimate) and the replay fuzz driver
(`alacer-testing/src/alc_replay.rs`, which contains an expected unwind
by design, M179/ADR-0180). The boundary API is
`alacer_view::boundary(build, fallback)`.

## Nested errors and source chains

`alacer_core::error::Error` is the umbrella: one variant per seam. Its
`Display` and `source()` are `#[error(transparent)]` over the inner
refusal, so wrapping never hides the cause, and `Error::species()`
returns exactly the inner species. A door that returns the umbrella is
not less precise than one that returns the inner type.

`alacer_platform::PlatformError` keeps its payloads and source chain.
`PlatformError::refusal()` returns the payload-free
`alacer_core::error::PlatformRefusal` mirror, and
`From<PlatformError> for alacer_core::error::Error` is implemented, so a
platform failure converts into the umbrella without losing which variant
it was. Core cannot depend on platform (the DAG), which is why the mirror
lives in core and the mapping lives in platform.

## Adding a new refusal

1. Add the variant to the seam's enum with a doc comment and an
   `#[error("…")]` message (thiserror).
2. Add it to that enum's `ALL` in `crates/alacer-core/src/error.rs`.
3. Add its arm to `species()`: `<seam>.<variant>`, globally unique.
4. If it is a new platform variant, add the mirror to
   `PlatformRefusal`/`BackendRefusal` and map it in `PlatformError::refusal`
   (the match is exhaustive, so the compiler demands it).
5. Add a row to the table above with meaning and recovery.
6. Run `cargo test -p alacer-testing --test m168_exit_criteria`: it fails
   until the table and the variants agree.

## What is not covered

- Widgets' and views' own refusal vocabularies outside the core/platform
  seams named here.
- The inspector protocol's wire tags, which stay pinned by their own
  document (`docs/protocol.md`).
- Panics that are genuinely unrecoverable (lock poisoning, arena
  invariants): the M167 policy (ADR-0172) keeps those reasoned and
  ratcheted, not typed.
