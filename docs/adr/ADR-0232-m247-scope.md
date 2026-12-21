# ADR-0232: M247 scope — the IME candidate window follows the caret

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M247 (`docs/architecture.md` §10.3, §12)
- **Depends on:** ADR-0225 (M205 DPI: logical is the app's, physical is the window's), ADR-0197 (M186 platform seam), ADR-0189 (M239 bidi caret mapping)
- **Companion suite:** `crates/alacer-testing/tests/m247_exit_criteria.rs`

## Context

The IME request has existed since M3: `ImeRequest { node, purpose,
caret }` tells the platform whether to attach an input method and where
to anchor its candidate window. But `caret` was the focused widget's
**whole bounds** (`PassPipeline` filled it from `arena.bounds(focused)`),
not the caret. A candidate window therefore pointed at the field's
top-left corner, and the only way it moved was the field moving.

Two more gaps sat beside it:

- The request was cached on `(focused node, bounds)`. A keypress, an
  arrow, a selection extension or an IME preedit changes the caret
  inside unchanged bounds, so the cached request was never re-derived and
  the platform heard the anchor once, at focus.
- `WinitWindow::set_ime_cursor_area` handed winit `LogicalPosition` /
  `LogicalSize`. The pipeline's coordinates are logical (ADR-0225), but
  the window's IME area is a physical-pixel fact like the pointer and the
  damage; the boundary is where the one conversion belongs.

The roadmap row asks to expose the caret rect to the platform on all
OSes. The live fcitx5/ibus leg is M209's `[H]` row; this milestone lands
the headless-drivable half and states the live ask.

## Decision

### The coordinate contract

- **The widget answers in logical window coordinates.** The new provided
  `Widget::ime_caret_area(bounds) -> Option<Rect>` receives the node's
  absolute logical bounds (the frame layout resolved) and returns the
  caret rectangle in the same space. The default is `None` (the honest
  absence); only editable widgets override it.
- **`TextInput` returns the painted caret bar.** `caret_x` is the glyph
  inset plus the text seam's `caret_x` for the committed text (ADR-0189's
  bidi mapping) plus, while composing, the preedit prefix up to the IME's
  own UTF-16 cursor. Paint and the IME anchor call the same helper, so the
  candidate window cannot point somewhere the caret is not. The vertical
  half is the same centered line box paint draws (`(bounds.height −
  font_size) / 2`), and the height is the field's font size. Unfocused is
  `None`.
- **The pipeline carries one logical rect.** `ImeRequest.caret` is now
  that rect, never the bounds. It re-derives when the structure changes,
  when a deferred mutation drained, when the focused widget requested
  `PAINT` or `A11Y` (every text, selection and preedit change does), or
  when the focused node or its bounds changed. A warm idle tick still
  re-derives nothing.
- **The platform converts once.** `PlatformWindow::set_ime_cursor_area`
  keeps taking the logical `Rect`; `WinitWindow` converts it with the
  window's recorded `ScaleFactor` (M205's one conversion point) and calls
  winit with `Position::Physical` / `Size::Physical`. No consumer divides
  by DPI anywhere else.

The delta discipline is unchanged: `AlacerApp` compares the whole
request frame over frame and calls `set_ime_allowed` only when the
purpose's attachment changes and `set_ime_cursor_area` only when the rect
changes.

### Per-OS notes

- **Linux, Windows, macOS.** winit is the one windowing implementation
  (`WinitPlatform`); it forwards the physical area to X11/Wayland,
  Win32/TSF and Cocoa respectively. The X11 backend documents that it uses
  the position but not the area, which is why the rect's origin is the
  caret and its size is only the line box.
- **Live IME.** The fcitx5/ibus preedit round-trip and a real candidate
  window are M209's `[H]` row and stay **blocked** here. macOS marked text
  is M218 `[H]`, Windows TSF/IMM32 is M229 `[H]`.

### Headless-verified vs live

Verified by `m247_exit_criteria` through the real pipeline (no mocked
text seam):

- the anchor tracks typing, arrow keys, a Shift selection, preedit, a
  moving preedit cursor and a commit, compared against the shaped text's
  own `caret_x`;
- the anchor is logical (its numbers do not move when the harness's
  simulated DPI changes) and its M205 conversion is the physical area at
  1.0 and 2.0;
- no focused text field means no anchor;
- a scripted platform session records one `set_ime_cursor_area` per
  change (focus, two characters, one preedit) and one IME attachment.

Also verified in `alacer-platform`'s unit tests: the winit area helper
converts the logical rect to the expected `PhysicalPosition` /
`PhysicalSize` at 1.0 and 2.0.

**UNVERIFIED (live, `[H]`):** an actual IME candidate window following an
actual caret. No IME session was run for this cut. The exact ask is a
Linux IME session (fcitx5 **and** ibus) on a Wayland or X11 compositor:
focus a `TextInput`, compose CJK text, move the caret with arrows and a
selection, and record that the candidate window stays on the caret. The
same session on macOS and Windows belongs to M218 and M229. Until then the
live leg is marked unverified, never faked.

## Consequences

- The candidate window has the caret's real position to follow, and the
  platform is told every time it moves.
- The position is logical everywhere inside the app and physical only at
  the winit boundary, the same rule the pointer, the scene and the damage
  already follow.
- A widget that reports no caret keeps working: the request carries
  `None`, and the platform anchors nothing rather than guessing.
- **Not done here.** No live IME verification (M209/M218/M229); no
  multiline caret line tracking beyond the single line box paint draws;
  no IME-specific widget beyond `TextInput`'s existing purpose tiers.
