# ADR-0228: M266 scope — the combo-box tier: the opener, the popup and the choice

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M266
- **Inputs:** ADR-0193 (M188: the `Widget` extension contract is frozen), ADR-0128 (the member-and-container shape), ADR-0141 (the menu tier: presence is the app's wiring), ADR-0119 (the has-popup word), ADR-0114 (the expanded word), ADR-0112 (the selected word), ADR-0123 (the set tier), ADR-0115 (the auto-complete word), ADR-0056 (the scroll tier's shared handle)
- **Companion suite:** `crates/alacer-testing/tests/m266_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/combo_box.rs`

## Context

By M265 the widget vocabulary could scroll a list, summon a menu of
commands, and name a text field's suggestion contract, but it had no
control for *picking one of a set*. An app wiring a picker reached for a
`Button` wearing a label (a button fires an action; a combo box holds a
choice), for a `TextInput` with no set to pick from, or for a bare `List`
that scrolls but chooses nothing. The M111 auto-complete word said *that* a
field has completions; no widget was the completions.

The model already carries every property the pattern needs except one:
the expanded word (M110), the has-popup target (M115), the selected word
(M108), and the set span and position (M119). What it has no word for is
ARIA's `aria-activedescendant` — the relationship from an open popup's
owner to the option the keyboard stands on. The frozen extension contract
(M188, ADR-0193) has no such method, and the a11y snapshot has no such
field.

## Decision

### The widget design

Four widgets in `alacer-widgets`, three sharing one piece of state:

- **`ComboBox`** — the opener. It owns a `ComboHandle` (an
  `Arc<Mutex<ComboState>>`, the `ListHandle` precedent at the popup tier),
  carries the option list, the pick, the open flag, the active option and
  the type-ahead prefix, and answers the keyboard. It paints a button-like
  control: the pick (or the name when nothing is picked), a border, a focus
  ring, and a caret that points up while the popup is open.
- **`ListBox`** — the popup. It reads the same handle: its role is the
  list, its set span the visible count.
- **`OptionItem`** — one choice. It reads the same handle by index: its
  name is the option's text, its selected word the pick, its position the
  place among the visible options.
- **`AutoComplete`** — the editable member of the family. It wraps a
  `TextInput` and delegates every door it does not claim (editing, IME,
  selection, pointer, history, clipboard), while the popup reads the same
  handle: typing filters the visible set, the arrows walk it, Enter writes
  the active suggestion into the field.

`Select` is the same opener under the picker vocabulary (a type alias),
for the platform `select` shape.

The three roles are new core vocabulary, mapped in `alacer-a11y`:
`Role::ComboBox` → AccessKit `ComboBox` (`EditableComboBox` when the
auto-complete word holds), `Role::ListBox` → `ListBox`, `Role::Option` →
`ListBoxOption`. The growth is the pattern every widget tier has followed
since M124: the enum variant, the name and parse doors, the required-name
set, and one sink branch.

### The keyboard map

The opener (`ComboBox`), on key presses while focused and available:

| Key | Closed | Open |
| --- | --- | --- |
| Down | open; active = pick or first | active + 1 (clamped) |
| Up | open; active = pick or last | active − 1 (clamped) |
| Alt+Down | open | open |
| Alt+Up | close | close |
| Home / End | (ignored) | active = first / last |
| Enter / Space | open | commit active, close |
| Escape | (ignored) | close without committing |
| Printable | type-ahead: extend the prefix, land the first visible option that starts with it, open | same |

The type-ahead prefix is case-insensitive, accumulates across printable
keys, and falls back to the last character alone when the longer prefix
matches nothing. It clears on close and on commit. A move that lands where
the active option already is requests no mask (the idle-frame property).

The editable field (`AutoComplete`):

| Key | Closed | Open |
| --- | --- | --- |
| Printable / editing keys | the wrapped input's | the wrapped input's, then the filter follows the text |
| Down / Up | open; active = first / last | active + 1 / − 1 |
| Home / End | the input's (caret) | active = first / last |
| Enter | the input's (submit) | write the active suggestion, close |
| Escape | the input's | close without committing |

The filter is a case-insensitive substring over the option texts; the popup
opens exactly when the query is non-empty and something matches, and the
active option follows the visible set.

### The a11y pattern

- **Opener:** role `combo_box`; the name is the control's name; the value
  is the picked option's text (`None` before a pick); `expanded` is
  `Some(bool)` (the popup's state, never a guessed `false`); `has_popup`
  is `Some(Listbox)`; the default-press action toggles the popup.
- **Popup:** role `list_box`; the name is the popup's name; `size_of_set`
  is the visible count; not multiselectable; not focusable.
- **Choice:** role `option`; the name is the option text; `selected` is
  `Some(true)` for the pick and `Some(false)` for its visible siblings,
  `None` when the option is outside the visible set (the honest absence);
  `position_in_set` is the zero-based place among visible options, `None`
  outside it.
- **Editable field:** role `combo_box` with the auto-complete word
  (`List`), so the sink resolves AccessKit's `EditableComboBox`; the value,
  selection, placeholder and secure words are the wrapped input's.
- **The active option:** exposed through `ComboHandle::active_index` /
  `active_value`, not through the tree. The model has no
  `aria-activedescendant` word (M188): the focus stays on the opener, and
  the option the keyboard stands on is a state of the control, exactly as
  ARIA describes the pattern. A future trait method would carry it; this
  milestone does not add one.

### The popup positioning rule

The popup is an ordinary arena node, mounted by the app as a child of the
opener (or wherever the app's layout wants it). It is laid out by the same
flex rules as every other child and painted by the same scene pass: the
control computes no popup rectangle and owns no overlay channel. Presence
is the app's wiring — the popup is mounted exactly while it is up (the
menu tier's rule, ADR-0141) — and the app chooses the placement by where
it mounts the node. The control never guesses at a second `visible` flag.

## Consequences

- An app has one picker vocabulary: the opener, the popup and the choice
  say the words the AT walks, and the same handle keeps the keyboard, the
  popup and the tree unable to disagree.
- The DSL registers `combo_box` and `auto_complete` with comma-separated
  option/suggestion text. The popup members are programmatic: the
  `PropValue` vocabulary cannot carry a shared handle (the `ListHandle`
  precedent), so an app mounting them builds them beside the control.
- A new role is a coordinated change by construction: the core vocabulary,
  its name and parse doors, the required-name set and the sink branch fail
  a test without one another.
- **Not done here.** No overlay positioning engine, no multi-select list
  box, no filtering inside the closed combo box (type-ahead jumps, it does
  not narrow), no `aria-activedescendant` wire word, no bench (the row
  names none, and the corpus is not grown).
- **UNVERIFIED at strict platform adapters** (no AT was run for this cut):
  the pattern is pinned by the headless a11y tree and the role mapping, not
  by a live screen-reader session.
