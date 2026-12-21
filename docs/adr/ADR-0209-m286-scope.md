# ADR-0209: M286 scope — keyboard-only audit: the keyboard monkey, the trap invariants, the example table

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M286 (release train R10) — every example operable without pointer; focus traps correct
- **Builds on:** ADR-0187 (the M176 seeded event monkey), ADR-0030 (one focus funnel, two doors), ADR-0031 (the focus scope / modal trap), ADR-0032 (the directional walk), ADR-0033 (the outcome vocabulary), ADR-0035 (the arrow-key ring), ADR-0172 (the panic policy)
- **Companion suite:** `crates/alacer-testing/tests/m286_exit_criteria.rs`

## Context

M176 gave the workspace a seeded event monkey: a local `xorshift64*` PRNG
draws pointer, key, IME, a11y and OS-setting events through the real
pipeline on a mounted app, and four invariants are audited after every
event (mask conservation, focus validity, a11y consistency, arena
liveness). Its vocabulary is deliberately broad, and 40% of its events are
pointer events. That is the right storm for "nothing panics", but it says
nothing about the two claims this row makes:

- **Every example is operable without a pointer.** A window that only
  responds to clicks is not operable by a keyboard or a switch device, and
  no existing test ever drove an app with the pointer removed.
- **Focus traps are correct.** The modal trap is the app's door over the
  M25 scope (`PassPipeline::focus_move_in`, ADR-0031): the scoped walk
  bounds Tab to a subtree, while the unscoped fallback knowingly walks the
  whole window. "Correct" means the two claims hold together — a
  non-modal tree is fully traversable, and an engaged scope never leaks.

The examples are 149 separate `main` binaries. Executing each one would
open 101 windows, so the audit of the examples is a source-level
classification (below), while the keyboard and trap claims get an
executable witness: the same monkey, with its pointer arm removed and a
modal scope in the mounted app.

## Decision

### 1. The keyboard vocabulary

`MonkeyMode::Keyboard` keeps M176's seed, PRNG and audit, and draws only
`KeyEvent`s from a fixed vocabulary:

`Tab` (Shift-Tab reverses), `ArrowLeft`/`Right`/`Up`/`Down`, `Enter`,
`Space`, `Escape`, `Home`, `End`, `Backspace`, `Delete`, and typing
(`Char('a')`, `Char('b')`, `Char(' ')`).

No pointer, IME, a11y-ask or settings event exists in the stream. Press and
release are both drawn (70/30), and the modifier set (Shift/Control/Alt/
Meta) is drawn exactly as M176 draws it, so Shift-Tab and the typing chords
are exercised. `MonkeyConfig::keyboard()` names the mode; `run_seed_with`
takes an explicit mode; `run_seed` stays the M176 full storm.

The corpus is **8 seeds × 200 events** (`SEED_BASE + index`), small enough
for CI and long enough that every seed draws Tab, the arrows, typing and at
least one trap engagement — the suite asserts each per seed. `ALACER_MONKEY_*`
does not apply: the suite fixes the mode and the counts.

### 2. The trap invariants

The mounted app grows a modal dialog (three controls) beside the M176 canon.
The dialog's node is the scope. The seeded modal lifecycle flips the trap
on a 6% roll after each key, Escape always dismisses it, and engaging it
enters through `focus_move_in(scope, Next)` so the first move after the
modal is up is already inside the scope. While the trap is engaged, every
navigation key is routed through the scoped door instead of the unscoped
Tab/ring fallback.

After every event (and every frame of its settle) the audit adds:

1. **Focus validity** (inherited from M176): the focused node and every
   candidate are live and focusable.
2. **Tab reachability from the root**: the focused node is a stop of the
   enabled Tab cycle (`focusables()` filtered by `enabled`), in pre-order,
   with no duplicates.
3. **Full traversal when non-modal**: the Tab cycle's length equals the
   number of enabled focusable nodes found by walking the arena. A stale
   candidate cache (a stop unreachable from the root) fails here.
4. **No leak when modal**: the focused node is inside the scope's subtree;
   and the trap's own cycle covers every enabled focusable node inside the
   scope, so the trap is itself fully traversable.

A violation is a real bug, not a flake: the audit names the seed, the
event index and the stage. The deterministic companion test walks a fixed
window (background + two modal controls) twice around the trap in both
directions and then checks the background is reachable again once the trap
is released.

### 3. The finding

The first keyboard corpus run leaked: seed `0x5EED1764` engaged the trap,
then `Ctrl+Tab` left it. The unscoped Tab fallback treats **any** Tab press
as the walk (only Shift changes its direction, `PassPipeline::dispatch_key`),
so a modal that owns only the unmodified Tab loses focus on the chord a
window manager or an app also uses. The trap's key set now owns Tab in
every modifier state (`scoped_movement`); the arrows stay the walk's only
when they are plain (a Shift/Ctrl/Alt arrow is the text field's selection
or word hop, and those chords never trigger the ring fallback).

This is a trap-routing bug, not a change to the framework's fallback: the
trap is the app's door (ADR-0031), and an app that puts up a modal must
claim Tab with every modifier held. The keyboard monkey is the regression
test for that rule; the ADR-0031 door itself needed no change.

### 4. The example audit

The suite enumerates `crates/alacer/examples/*.rs`, reads each source, and
classifies it. `run_window(` (the call, not a doc mention) is what makes an
example interactive. A classification is accepted only if it is one of:

| Class | Examples | Primary keyboard path |
| ----- | -------- | --------------------- |
| Control-driven interactive (97) | `a11y_actions, a11y_sink_custom, accent_follow, action_trail, announce_trail, announcements, app_text_writes, at_text_writes, auto_complete, bound_jumps, busy, canvas, clipboard_engine, clipboard_read, clipboard_trail, content_clamp, counter, counter_view, current, cursor_styles, dark_mode, disabled, dpad_navigation, drag_bounds, drag_capture, drag_gesture, edit_refusals, edit_trail, expanded, focus_direction, focus_outcome, focus_riders, focus_trail, focus_trap, focus_traversal, follow_os, frame_ledger, frame_refusals, gallery, has_popup, high_contrast, input_storm, inspector_attach, inspector_cursor, inspector_demo, inspector_descendants, inspector_find, inspector_hit, inspector_path, inspector_provenance, inspector_reconnect, inspector_region, inspector_replay, inspector_siblings, inspector_stats, inspector_subscribe, inspector_tree_dump, invalid, key_edits, keymap_trail, language, level, live, localized, multiline, multiselectable, orientation, paste_edits, pinned_writes, preedit_trail, progress, read_only, reduced_motion, reduced_transparency, required, revealed, role_description, route_drops, scroll_position, scroll_trail, scroll_units, scrolling_list, selected, set, shortcut, shortcut_map, slider, sort, step_pages, text_input, text_scale, theme_swap, trail_reader, undo_redo, value_targets, value_trail, wheel_lines` | Tab/Shift-Tab reaches the controls; Enter/Space activates; arrows move inside composites and lists; text fields type. |
| Chord-driven interactive (2) | `primary_chords, shortcut_names` | The global keymap chords are the primary action (e.g. primary+S saves, Ctrl+Up/Down steps); the window has no focusable control. |
| Display-only exception (3) | `a11y_echo, custom_font, value_view` | None exists: the window streams a bound label / paints text in a registered family / shows a value target and mounts no control to operate. Documented, with the reason, in the suite's `DISPLAY_ONLY` table. |
| Headless pipeline demo (48) | `a11y_queries, alloc_budget, at_horizontal, budget_probe, conditional_mount, dashboard, data_table, derive_widget, descriptions, dialog, frame_clock, frame_trace, handle_scroll_x, heading, horizontal_scroll, hot_reload, image, image_raster, input_budget, key_routing, kiosk, landmarks, layout_probe, link, menu_bar, meter, numeric, paint_sink_custom, patch_trail, placeholders, radio, ranges, recording, scroll_into_view, search_field, secure, shaped_lock, spin_button, switch, tab, tab_panel, time_seam, todo, toolbar, tooltip, tree, tri_state, window_config` | Not an interactive app: no `run_window`, the demo runs its beats and exits. |

The test is a gate, not a snapshot: the display-only and chord-driven lists
must equal the documented ones exactly, so a new exception fails until it is
added here and in this ADR. `counter_view` is control-driven: its `rsx!`
tree mounts an Increment button (element markup, not a constructor), which
is why the marker list also names the registry's element spellings.

### 5. What this does not prove

- The examples are classified from source, not executed: 101 windows would
  need a display and a human. The executable keyboard witness is the
  monkey's app, not each example.
- The monkey's app is representative (button, checkbox, switch, slider,
  two text fields, list, modal form), not exhaustive.
- Pointer-free operability is necessary, not sufficient, for a good
  keyboard experience: no shortcut coverage, tab-order taste or focus-ring
  contrast is judged here (the M284 focus-visible audit owns the ring).

## Consequences

- A pointer-only regression in the shared widget canon fails the keyboard
  monkey: focus that cannot be reached by Tab, a stale candidate list, or a
  scope that leaks all name the seed that replays them.
- The trap rule is documented where it is enforced: an app owning Tab in a
  modal must own it for every modifier state, because the framework's
  fallback does not distinguish `Ctrl+Tab` from `Tab`.
- Adding an example is a deliberate act: it must be classified, and a
  display-only window must be justified in the suite and here, never
  silently skipped.
- **Not done here.** No live-AT or human keyboard session (the headless
  proxy is the monkey); no per-example execution harness; no change to the
  framework's unscoped Tab fallback.
