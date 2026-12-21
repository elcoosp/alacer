# ADR-0249: M278 scope — shortcut discoverability: the cheat sheet and its menu door

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M278; `docs/architecture.md` §10.3
- **Depends on:** ADR-0041–0044 (the keymap and its primary chord), ADR-0125 (the shortcut word), ADR-0141 (the in-app menu tier), ADR-0241 (the M220 menu vocabulary)
- **Companion suite:** `crates/alacer-testing/tests/m278_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/shortcut_sheet.rs`

## Context

The keymap names its bindings to the dispatch funnel (ADR-0041–0044) and a
control can announce its own chord (M121, ADR-0125), but an app had nowhere
to show the *whole* table. A user who forgot a chord guessed it; a developer
read the source. The M220 vocabulary gave the commands one set of ids across
the menubar and the keymap, so the missing piece was a view of that set: a
cheat sheet a reader can scan, group, and search, plus the menu entry that
summons it.

The tempting failure is a second table. A cheat sheet with its own hand-kept
list of chords beside the keymap would drift the moment a binding moved: the
sheet would show a chord that no longer fires. The milestone's point is that
the sheet is a *view* of the same rows the keymap was built from, and that
the menu item and the sheet name one action.

## Decision

### The row vocabulary

`crates/alacer-widgets/src/shortcut_sheet.rs`:

- **`ShortcutEntry`** is one row: the action name (the keymap binding's
  identity, `edit.undo`), the `Chord` that fires it, a prose description,
  and an optional explicit category. Its `category()` derives the group from
  the action name when none was pinned: the segment before the first `.`,
  title-cased (`edit.undo` → `Edit`), or `General` for an unprefixed name.
- **`ShortcutSheet`** is the dialog over the rows. It holds the filter and
  the grouping, paints the grouped listing, and says the same listing as its
  a11y description (the `Dialog` role's name is `Keyboard Shortcuts`).
- **`ShortcutSheetHandle`** is the shared open state (`Arc<Mutex<bool>>`,
  the `ListHandle`/`ToastHandle` precedent): the menu entry, the view that
  mounts the sheet, and the app's own toggle read one flag. Presence stays
  the app's wiring (the menu tier's rule, ADR-0141) — the handle never
  guesses at a second `visible` flag.

### The grouping rule

`ShortcutGrouping::Category` (the default) buckets by `ShortcutEntry::
category()`. `ShortcutGrouping::Modifier` buckets by the chord's modifier
shape, spelled with the same words and order as the chord label
(`Command+Shift`, `Alt`, `No modifier`, …). Within a bucket rows sort by
description, then chord label, then action name; buckets sort by title. The
order is deterministic so the listing is stable across runs and comparable in
tests.

### The chord spelling

`ShortcutSheet::chord_label` is the widgets crate's one renderer, the shape
the keymap examples' `describe_chord` helpers already used: the modifier
words in a fixed order (Shift, Control, Alt, Command), then the key
(characters uppercase without quotes, the named keys by their vocabulary
words: `Enter`, `ArrowLeft`, …). The spelling never branches on the platform
itself: `Chord::primary` already resolved to the physical flag the platform's
primary accelerator carries, so a primary chord reads `Command+S` on macOS
and `Control+S` everywhere else, while a physical `Control` chord stays
honest on macOS and a physical `Command` chord stays honest elsewhere.

### The menu action

`ShortcutSheet::ACTION_ID` is `"help.keyboard_shortcuts"`, the one id
between the two sources:

```
Help menu item ──ShortcutSheetHandle::menu_item──▶ dispatch(ACTION_ID)
app accelerator ─────────────────────────────────▶ dispatch(ACTION_ID)
                                   dispatch opens the sheet
view ─────────────────────────────────────────────▶ mounts ShortcutSheet
                                                    while handle.is_open()
```

`ShortcutSheetHandle::dispatch` answers `true` only for that id and opens the
sheet; `menu_item()` builds the `Keyboard Shortcuts` entry whose click calls
exactly that door. The M220 dispatcher's action ids and this one share the
`group.command` shape, so the platform's app/Help menu and the in-app Help
menu can route the same entry.

### The keymap source

`Keymap` exposes its bindings' names (`names()`) but not their chords, so the
sheet is built from `ShortcutEntry` rows rather than taking `&Keymap`
directly (the row's second form). The rows come from the same vocabulary the
keymap was built from: in the example and the suite the M220 `MenuDispatcher`
binds the chords into a real `Keymap`, and every chorded `MenuAction` becomes
one row. The suite compares the sheet's action set against the keymap's own
`names()` set, so a row the keymap does not carry (or a binding the sheet
drops) fails the equality.

### Filtering

The sheet is focusable for its search field: printable characters extend the
filter, Backspace deletes one, Escape clears. A row survives when its action
name, description, chord label, or category *starts with* the
case-insensitive query; the filter is a view over the same rows, never a
second table. Every move requests `PAINT | A11Y` so the description the AT
reads follows the painted listing.

## Consequences

- An app now has one place to show its shortcuts, and the sheet cannot drift
  from the keymap's action set without failing the set comparison.
- The chord spelling is shared: a future settings UI reuses
  `chord_label` instead of re-implementing the platform words.
- Adding a menu action is still one `MenuAction` arm: the sheet picks it up
  through the same `ALL` walk the keymap binding uses.
- **Not done here.** No interactive editing or rebinding from the sheet (the
  settings story is the keymap's own `bind`/`unbind`, ADR-0041); no
  per-platform menu positioning beyond the item the app mounts; no chord
  introspection added to `Keymap` (the rows come from the same vocabulary);
  no localization of the modifier words.
- **UNVERIFIED live.** No screen reader was run against the sheet; the a11y
  description, the role, and the focusability are pinned headlessly through
  the real pipeline (the M156 precedent for headless AT evidence).
