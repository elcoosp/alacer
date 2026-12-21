# ADR-0236: M270 scope — form primitives: fields, validation, submit

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M270
- **Inputs:** ADR-0110 (M106: the required word), ADR-0111 (M107: the invalid word), ADR-0124 (M120: the declared live region), ADR-0148 (M144: the form landmark), ADR-0193 (M188: the frozen `Widget` extension contract)
- **Companion suite:** `crates/alacer-testing/tests/m270_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/form.rs`
- **Companion contract:** `crates/alacer-widgets/src/form.rs`

## Context

By M269 the tree had every word a form's *parts* need: the form landmark
(`Role::Form`, M144), the text and checkbox inputs, the required word
(M106), the invalid word beside its kind (M107), the description (M95),
the declared live region (M120), and the action tier (M156). What it had
no word for was the *relationship*:

- a label and the input it names were two nodes the app wired by
  duplicating a string, with nothing enforcing that the input's
  accessible name was the label's text;
- a validation state lived only as two independent bits on a control
  (`required`, `invalid`) with no vocabulary for *untouched* or
  *disabled*, and no place for the reason a value was rejected;
- nothing decided *when* a form is judged. Every app wrote its own
  submit handler that re-checked its fields, and the tree never learned
  which fields had blocked it.

`Widget` is the per-node contract and it is frozen (ADR-0193): it has no
`children`, no `described_by`, and no way for one widget to reach into
another arena node. A form primitive therefore cannot be a widget that
owns its input and rewrites it. It has to be the app-side model the nodes
share, plus the a11y nodes that report it.

## Decision

**The field is shared state plus a group landmark.** `FieldHandle` owns
one field's state behind `Rc<RefCell<_>>`: its label, the value the input
wrote, the required and disabled words, help text, an optional validator
closure, and the `ValidationState` the last validation landed. The `Field`
widget is the group node the AT walks; the app mounts the input and the
message as its children and keeps the handle. Cloning a handle shares the
state, so the input's change handler, the form's submit, and the group
node read one truth.

**The label association is the input's name, written once.** The app's
`FieldHandle::bind_input(&mut TextInput)` sets the input's accessible name
to the field's label **only when the input carries no name of its own**,
copies the required and availability words onto it, and installs the
change handler that writes every committed edit back into the shared
value. An input that already has a name keeps it: the label is a fallback,
never an override.

**The validation vocabulary is four states, app-driven.**
`ValidationState` is `Untouched` (the first frame: nothing judged),
`Valid`, `Invalid(reason)` (the message the AT reads), or `Disabled`.
The widget never decides that a value is wrong. `FieldHandle::validate`
runs the app's validator closure (or rejects a required empty value before
it), lands the state, and answers whether the field may submit. A
disabled field is parked at `Disabled` and answers valid.

**The submit contract is the form's, and it is all-or-nothing.**
`FormHandle` groups field handles and holds the submit callback.
`submit()` validates every field, collects the rejections as
`FieldError { label, message }`, and answers one `SubmitOutcome`:
`Submitted`, or `Invalid(errors)`. The callback runs **only** on
`Submitted`, at most once per call; a blocked submit leaves it installed
for the retry. A disabled field is skipped, never judged. This is the
documented choice the roadmap allowed: the callback does not receive the
invalid set, because the outcome does.

**Enter is opt-in, and it does not clear.** The todo canon's
`TextInput::on_submit` fires and then clears (M6). A signup form needs the
value after the submit, so `TextInput` grows an additive `on_enter` door:
Enter fires it with the current value and keeps it, requesting
`PAINT | LAYOUT | A11Y`. `on_enter` takes precedence when both are
installed; without it Enter behaves exactly as before, so no existing
test moves. `FormHandle::bind_enter(&mut TextInput)` installs the form's
submit there.

### The a11y pattern

| Node | Role | Words |
| --- | --- | --- |
| Form | `form` | named by the form's name; `invalid` while any grouped field is rejected; `live=polite` after a blocked submit |
| Field group | `region` | named by the field's label; the field's `required` and `invalid`; `live=polite` while a message is present; `enabled` is the field's |
| Input | the input's own | its own name, or the label when it had none; the required and availability words copied at binding |
| Message | `label` | the current help or error text; empty when there is none |

The group is the live region and the message is its content: when
validation lands a message, the group's subtree changes and the AT speaks
it. This is the standard live-region shape and it needs no new role
(`Role::LiveRegion` stays the pipeline's reserved announcement region,
ADR-0024). The form's own live word covers the summary a submit handler
cannot put on a field.

## Consequences

- An app writes the form's policy once (validators and a callback) and
  mounts ordinary widgets; the label/input association and the submit's
  judgement are the primitives' job, not each app's.
- The state is observable in three places at once from one handle: the
  widget the AT reads, the app's own logic, and the tests.
- A field's rejection is announced twice by design when the form node is
  walked too: the field's message and the form's blocked-submit summary
  are different facts.
- The vocabulary grows additively: a new validation state or submit
  outcome is an enum variant, not a new widget.
- **Not done here.** No `described_by`/`error association` property (the
  frozen `Widget` trait has no such word; the message is a child node, not
  a reference). The input's own `invalid` word is set at binding time and
  is not rewritten live after a submit: the field does not own the arena
  node, so the group carries the rejection and the input carries the name.
  No DSL registry doors for `field`/`form` (the handles are app-owned
  wiring). No async or cross-field validators. No announcement through the
  pipeline's reserved live region.
- **UNVERIFIED with live assistive technology.** The announcement shape is
  the declared live-region pattern pinned headlessly in the m270 suite,
  not a recorded screen-reader session.
