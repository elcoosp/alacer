# ADR-0193: M188 scope — the Widget extension contract is frozen

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M188
- **Inputs:** ADR-0188 (M182: `Widget` is a T2 consumer seam, kept open), `docs/architecture.md` §11.1, `docs/production/api-surface.md` (core/widgets/macro rows), ADR-0096 (the derive)
- **Companion suite:** `crates/alacer-testing/tests/m188_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/derive_widget.rs`
- **Companion contract:** `docs/production/custom-widgets.md`

## Context

`Widget` is the framework's one widget extension point: the canon in
`alacer-widgets` implements it, applications implement it for their own
controls, and `#[derive(Widget)]` generates its required pair. By M188 the
trait had grown to fifty-three methods across thirty-odd a11y tiers, each
added one milestone at a time, and the derive had grown a role vocabulary
beside two attribute entries. Nothing recorded the shape as a whole: which
methods are required, which are hooks, and which attribute entries the
derive accepts were facts of the source that a reader had to reconstruct.

The freeze is the record. It is not a seal (ADR-0188 kept the trait open as
a consumer seam) and it adds no behavior: it states the contract, makes the
derive's surface one table, and makes the statement executable.

## Decision

**The required set is three methods.** `role` and `label` are the a11y
contract's required pair (a widget that cannot be named does not compile,
§11.1), and `as_any_mut` is the patch hatch the retained-widget model needs
(§6.1, implemented as `{ self }`). Nothing else is required.

**Every other method is a defaulted hook - overriding is optional.** The
defaults are the honest absences the tiers documented beside them: a widget
that overrides nothing is reachable, named, and refuses every ask it does
not answer.

**The method set is frozen at 1.0.** The table below is the record; the
trait's own doc carries the same table, and the m188 suite checks the two
against the declarations so a method cannot be added, removed or made
required without the record moving.

### The frozen method set

| Method | Kind | Stability |
| --- | --- | --- |
| `role` | required | frozen at 1.0 |
| `label` | required | frozen at 1.0 |
| `style` | defaulted hook - overriding is optional | frozen at 1.0 |
| `paint` | defaulted hook - overriding is optional | frozen at 1.0 |
| `scroll_offset` | defaulted hook - overriding is optional | frozen at 1.0 |
| `is_scroll_container` | defaulted hook - overriding is optional | frozen at 1.0 |
| `compose` | defaulted hook - overriding is optional | frozen at 1.0 |
| `bring_into_view` | defaulted hook - overriding is optional | frozen at 1.0 |
| `measure_spec` | defaulted hook - overriding is optional | frozen at 1.0 |
| `on_pointer_event` | defaulted hook - overriding is optional | frozen at 1.0 |
| `on_key_event` | defaulted hook - overriding is optional | frozen at 1.0 |
| `on_ime_event` | defaulted hook - overriding is optional | frozen at 1.0 |
| `set_focused` | defaulted hook - overriding is optional | frozen at 1.0 |
| `ime_purpose` | defaulted hook - overriding is optional | frozen at 1.0 |
| `value` | defaulted hook - overriding is optional | frozen at 1.0 |
| `enabled` | defaulted hook - overriding is optional | frozen at 1.0 |
| `description` | defaulted hook - overriding is optional | frozen at 1.0 |
| `placeholder` | defaulted hook - overriding is optional | frozen at 1.0 |
| `value_range` | defaulted hook - overriding is optional | frozen at 1.0 |
| `numeric_value` | defaulted hook - overriding is optional | frozen at 1.0 |
| `secure_entry` | defaulted hook - overriding is optional | frozen at 1.0 |
| `secure_revealed` | defaulted hook - overriding is optional | frozen at 1.0 |
| `search_field` | defaulted hook - overriding is optional | frozen at 1.0 |
| `scroll_orientation` | defaulted hook - overriding is optional | frozen at 1.0 |
| `scroll_position` | defaulted hook - overriding is optional | frozen at 1.0 |
| `read_only` | defaulted hook - overriding is optional | frozen at 1.0 |
| `required` | defaulted hook - overriding is optional | frozen at 1.0 |
| `invalid` | defaulted hook - overriding is optional | frozen at 1.0 |
| `selected` | defaulted hook - overriding is optional | frozen at 1.0 |
| `multiselectable` | defaulted hook - overriding is optional | frozen at 1.0 |
| `busy` | defaulted hook - overriding is optional | frozen at 1.0 |
| `size_of_set` | defaulted hook - overriding is optional | frozen at 1.0 |
| `live` | defaulted hook - overriding is optional | frozen at 1.0 |
| `expanded` | defaulted hook - overriding is optional | frozen at 1.0 |
| `auto_complete` | defaulted hook - overriding is optional | frozen at 1.0 |
| `multiline` | defaulted hook - overriding is optional | frozen at 1.0 |
| `sort_direction` | defaulted hook - overriding is optional | frozen at 1.0 |
| `level` | defaulted hook - overriding is optional | frozen at 1.0 |
| `position_in_set` | defaulted hook - overriding is optional | frozen at 1.0 |
| `current` | defaulted hook - overriding is optional | frozen at 1.0 |
| `has_popup` | defaulted hook - overriding is optional | frozen at 1.0 |
| `role_description` | defaulted hook - overriding is optional | frozen at 1.0 |
| `keyboard_shortcut` | defaulted hook - overriding is optional | frozen at 1.0 |
| `language` | defaulted hook - overriding is optional | frozen at 1.0 |
| `toggled` | defaulted hook - overriding is optional | frozen at 1.0 |
| `table_slot` | defaulted hook - overriding is optional | frozen at 1.0 |
| `selection` | defaulted hook - overriding is optional | frozen at 1.0 |
| `a11y_actions` | defaulted hook - overriding is optional | frozen at 1.0 |
| `on_a11y_action` | defaulted hook - overriding is optional | frozen at 1.0 |
| `accepts_pointer` | defaulted hook - overriding is optional | frozen at 1.0 |
| `cursor_style` | defaulted hook - overriding is optional | frozen at 1.0 |
| `focusable` | defaulted hook - overriding is optional | frozen at 1.0 |
| `as_any_mut` | required | frozen at 1.0 |

### The derive attribute surface

The derive accepts exactly two entries, declared once in the macro
(`WIDGET_ATTRIBUTES`) and read by the parser, the unknown-entry error's help
text, and the parity test:

| Attribute | Form | Required | Meaning |
| --- | --- | --- | --- |
| `role` | `role = "<Role::name word>"` | yes | The semantic role, from `Role::name`'s vocabulary. `live_region` is refused (ADR-0024). |
| `label` | `label = "<text>"` or `label = from_children` | yes | The accessible name: `LabelSource::text`, or the container aggregation contract `LabelSource::FromChildren`. |

An unknown entry is a compile error naming the entry and the accepted
surface; the pinned case is
`crates/alacer-macro/tests/ui/widget_unknown_attribute.rs`.

## Consequences

- A custom widget's author reads one table, not fifty-three doc comments
  in sequence, to know what must be implemented and what may be.
- A new trait method or derive attribute is a coordinated change: the
  declaration, the table, the contract doc and the m188 suite move together
  or the suite fails.
- The derive stays narrow by design: it generates the required pair and the
  `Any` upcast only. A widget needing a hook implements `Widget` by hand.
- **Not done here.** No method is sealed or removed; no new hook; no
  builder for the trait; no API snapshot or semver gate (M190/M303); no
  change to `Role`'s vocabulary (the derive maps whatever `Role::name`
  carries).
