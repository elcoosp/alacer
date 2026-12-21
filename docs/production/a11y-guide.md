# The accessibility guide for app authors

|              |                                                                                  |
| ------------ | -------------------------------------------------------------------------------- |
| **Milestone**| M289                                                                             |
| **ADR**      | [ADR-0218](../adr/ADR-0218-m289-scope.md)                                        |
| **Depends on** | [WCAG 2.2 AA mapping](a11y/wcag.md) (M280, ADR-0208)                            |
| **Companions** | [Threading contract](threading.md) · [AT findings → scripts](at-regression.md)  |
| **Suite**    | `crates/alacer-testing/tests/m289_exit_criteria.rs`                               |
| **Book**     | [Accessibility for app authors](../book/src/accessibility/app-authors.md)          |

This is the story for people building **apps** on Alacer: what the widget
tree already does for assistive technology, what only your app can do, and
what the framework will deliberately not do for you. The framework-level
record is [`docs/production/a11y/wcag.md`](a11y/wcag.md); the platform
mapping is the adapter's, not the app's.

The short version: Alacer makes accessibility a **type contract** and a
**tree fact**, not a checklist you bolt on. `Widget::role` and
`Widget::label` have no defaults, so an unnamed, unroled widget cannot
exist. Everything else about your UI that an AT needs to know is a hook on
the same trait, mapped into one incremental tree snapshot every frame.

## 1. What the tree gives you for free

### Roles

Every widget returns a [`Role`] (the vocabulary in
`crates/alacer-core/src/widget.rs`). The role is the AT's first fact: a
button is a button, a heading is a heading, a landmark is a landmark. The
vocabulary is closed and named, and `Role::from_name` parses the same
`snake_case` words back (the wire's round trip). `Role::requires_name`
says which roles may never be unnamed.

The named-container roles (toolbar, tab list, tab panel, dialog, tree, menu
bar, menu, landmarks) are containers whose children keep their own roles
and labels: the container is a name on the box, never a second channel to
the content. That is the ADR-5 discipline, restated in architecture §11.1
item 1.

### Names

`Widget::label` answers a [`LabelSource`]: fixed text, a shared cell, a
reactive `RenderBinding`, or `FromChildren` for containers. The name is
resolved every snapshot; a poisoned cell resolves to the empty string, never
a panic.

### Values

Editable and value-bearing widgets report their content through the value
tier: `value`, `value_range`, `numeric_value`, `selection` (UTF-16),
`secure_entry`/`secure_revealed` (the mask, never the secret), and
`search_field`. The AT reads the same words the app does.

### States

The state tiers are trait hooks, not app-side AccessKit calls: `toggled`,
`selected`, `expanded`, `invalid`, `required`, `read_only`, `busy`,
`multiselectable`, `size_of_set`, `position_in_set`, `level`, `current`,
`sort_direction`, `has_popup`, `table_slot`, `enabled`. A widget that
declares nothing reports nothing: `None` is the honest absence (the
presence rule, ADR-0087), never a guessed default.

### Actions

An AT asks through [`A11yAction`] (`DefaultPress`, `Increment`, `Decrement`,
the four `Scroll*` with a unit, `SetValue`, `ReplaceSelectedText`,
`SetTextSelection`). Your widget answers in `on_a11y_action` and says in
advance which asks it answers through `a11y_actions` (an `A11yActions`
bitset, ADR-0161). Refusal is data: a refused ask fires nothing and queues
no masks.

### Live regions

Two routes, one destination:

- a container declares itself a live region with `Widget::live` →
  `Option<Politeness>` (M120, ADR-0124);
- the app speaks a fact that owns no widget with
  `alacer_core::announce::announce(text, politeness)` from a handler, or
  `PassPipeline::announce` where it holds the pipeline (M18, ADR-0024). The
  pipeline keeps one reserved announcement node, always present; last write
  wins, and an empty announcement is refused.

### Language

`Widget::language` declares a BCP 47 tag for a node and every descendant
that declares none (M123, ADR-0127; the scope rule M250, ADR-0203). The
word names the language; it never translates the text.

### The snapshot, the delta and the sink

Pass 9 builds a `TreeSnapshot` of every node (role, name, bounds, value,
state, actions) plus a node-only `A11yDelta`. The `AccessKitSink` in
`alacer-a11y` maps the snapshot onto AccessKit and emits only dirty nodes.
Identity is shared: the AccessKit node id is the id-path hash the hit test
uses, so the a11y tree is the same tree, not a parallel one (architecture
§11.1 items 3–4).

### Threading

The whole tree, and therefore the a11y pass and the sink, lives on the UI
thread. `Arena` and `PassPipeline` are `!Send`/`!Sync`; the contract and its
asserted doors are in [`threading.md`](threading.md) (M180, ADR-0181).

## 2. What you must do

The framework can only say the facts you give it. The app's half:

1. **Name every control.** The CI walker fails on an unnamed widget of a
   `requires_name` role. Run it: `harness.assert_all_named()`.
2. **Choose the right role.** The narrowest true word: `Role::Tab` for a
   page selector, not a row of buttons; `Role::Switch` for an instant
   on/off, not a checkbox; `Role::Image` for a picture, `Role::Canvas` for a
   surface you paint. The wrong role is worse than a missing one because the
   AT believes it.
3. **Advertise exactly what you answer.** A widget that overrides
   `on_a11y_action` must override `a11y_actions`, and the word must be
   state-aware: an unavailable control advertises nothing, a read-only field
   only the selection ask. The m156 suite pins the two equal across the
   canon.
4. **Expose the state you own.** If your custom widget has a checked,
   selected, expanded or invalid state, override the hook. A state only your
   paint knows is a state the AT cannot announce.
5. **Keep the keyboard at parity.** Every pointer door needs a key path
   (Tab to reach, Enter/Space to activate, arrows to move, Escape to close).
6. **Say the language.** Set `language` on text that is not in the document
   language; set the document language once at the root.
7. **Announce what has no widget.** "Saved", "3 items left", "Connection
   lost": either a declared live region or one `announce` call per state
   change. Do not announce on every frame.
8. **Test through the tree.** The official query API is the a11y tree:
   `harness.query(role).named(name)`, `expect_a11y`, `act`, `act_at`,
   `press`, `selection`. A test that reaches into widget internals proves
   nothing about what an AT sees.
9. **Script the AT walk.** Turn each finding (yours or a live session's)
   into an `at_loop` step, per [`at-regression.md`](at-regression.md), so a
   fixed finding stays fixed.
10. **Audit the palette you ship.** Contrast is a property of your theme
    tokens, not of the demo theme. See §4 and the checklist.

## 3. What the framework deliberately refuses

| Refusal | Why | Where |
| --- | --- | --- |
| Inventing a name, a value or a state you did not declare | A guessed default lies to the AT; `None` is the honest absence | ADR-0087; `Widget::label` |
| Rewriting siblings when a selection moves (radio groups, tabs) | Exclusivity is the app's wiring; the framework never mutates widgets it does not own (axiom A1) | ADR-0128, ADR-0131 |
| Herding focus inside a container (roving tabindex) | The container names the set; the focus walk is the focus tier's | ADR-0133; `PassPipeline::focus_move_in` |
| Scoping a dialog's focus because it is a dialog | The word names the window, the walk bounds it: you call the scope | ADR-0031, ADR-0138 |
| Munging a refused action into another | The AT is never silently lied to | ADR-0016; architecture §11.1 item 6 |
| Teaching `alacer-core` the word "AccessKit" | The DAG keeps the adapter at the edge | ADR-9; `scripts/check_dag.py` |
| Running a screen reader in CI | Live AT is a `[H]` leg; the headless proxy is the regression | roadmap §7; [`at-regression.md`](at-regression.md) |
| Judging the pixels you paint into a `Canvas` | App-owned paint: the toolkit cannot judge the content | [`a11y/wcag.md`](a11y/wcag.md) matrix |
| Translating your text from the language tag | The word names the language, it never translates | ADR-0127 |
| A user text-spacing override channel | A native toolkit has no user stylesheet; the criterion needs a manual audit | [`a11y/wcag.md`](a11y/wcag.md) (1.4.12) |
| Moving the pipeline to a worker thread | One UI thread owns the tree and the sink | [`threading.md`](threading.md) |

## 4. The WCAG 2.2 AA criteria, one by one

The nine criteria M280 maps, with what the framework already answers and
what your app must still do. Verdicts and per-widget rows are in
[`a11y/wcag.md`](a11y/wcag.md); this section is the author's half.

### 1.4.3 Contrast (Minimum)

Text and images of text reach 4.5:1 against their background. The canon
tokens are measured from `ThemeTokens::COMFORTABLE.color`, and the matrix's
16 passing text rows are the ones that paint text. `text_muted` on surface
is 4.40:1, an accepted failure with a proposed fix (M284 owns the
decision); disabled labels are exempt as inactive components.

**You:** if you ship your own palette, run
`alacer_testing::wcag::audit(&alacer_testing::wcag::canonical_pairs())` (or
your own `ColorPair` table) and read every `PairVerdict` below its
`minimum()`. A palette is not AA because it looks fine; it is AA when the
ratios say so.

### 1.4.11 Non-text Contrast

Component boundaries, states and meaningful graphics reach 3:1. The canon
has four passing rows and seven failing ones (the `border` token at
1.37–1.48:1 and the menu surface at 1.08:1), all recorded and tracked to
M284. `border` is a decorative hairline.

**You:** never carry meaning on the decorative `border` token alone. An
outline that says "this is an input", "this is unchecked", "this is off" must
clear 3:1 in your palette. Audit it the same way as 1.4.3 with
`ContentKind::NonText`.

### 2.4.7 Focus Visible

The keyboard focus indicator is visible. Seven canon rows pass (the accent
ring or underline, 4.78:1); `Button`, `Tab` and `MenuItem` fail because no
indicator is painted (`Tab` stores `set_focused` but its paint never reads
the flag). Tracked to M284.

**You:** a custom widget that is focusable must both store the flag in
`set_focused` and *paint* from it. Then prove it: focus it through the
harness and diff the pixels against the unfocused frame.

### 2.4.11 Focus Not Obscured (Minimum)

The focused component is not entirely hidden. Every focus candidate in the
canon passes; scrolling containers must bring the focused node into view
(`bring_into_view`, M88/M89).

**You:** when you add an overlay, popup or scroll container, keep the
focused node reachable: `PassPipeline::scroll_into_view`, or the container's
own `bring_into_view` door.

### 2.5.8 Target Size (Minimum)

Pointer targets are at least 24×24 logical pixels. Ten mountable controls
are measured through the real layout pipeline; seven pass and three fail
(`Link` 38×22, `Tab` 36×22, `SpinButton` steppers 18×10), with no WCAG
exception claimed. Tracked to M284.

**You:** measure your own controls. A custom control smaller than 24×24 is
a failure unless a real exception applies, and the exception must be
written down.

### 1.4.10 Reflow

Content re-wraps at 320 CSS px without two-dimensional scrolling. Layout
handles this (35 passing rows); data tables are the documented exception
(1.4.10's own exception), and scroll containers scroll by design.

**You:** test your narrowest window. A row that refuses to wrap at 320 px is
your layout's bug, not the toolkit's.

### 1.4.12 Text Spacing

Content survives user text-spacing overrides. A native toolkit has no user
stylesheet, so 16 rows are `Unverified`, never `Pass`: this needs a manual
audit with injected letter/word/line spacing.

**You:** if your app supports text-spacing preferences, inject them and
review the layout by hand. There is no CI gate that can honestly judge it.

### 2.1.1 Keyboard

All functionality is operable through a keyboard. Ten canon rows pass and
`List` fails: it scrolls by pointer wheel and a11y action only, with no
keyboard scroll handler.

**You:** run the keyboard-only walk (the M176 monkey in
`MonkeyMode::Keyboard`; the M286 suite is the gate) over your app. It
presses only Tab, Shift-Tab, arrows, Enter, Space, Escape, Home, End,
Backspace, Delete and typing, and audits focus validity, Tab reachability
and trap correctness after every event. If a feature is pointer-only, it is
not done.

### 4.1.2 Name, Role, Value

Name, role and state are exposed to assistive technology. 41 canon rows
pass and two are not applicable (decoration: nothing to expose). This is the
criterion `assert_all_named` and the a11y query API serve.

**You:** name every control, choose the narrowest role, expose the state
you own (§2), and assert it through the tree, never through widget
internals.

<!-- wcag-not-applicable:start -->
| Criterion | Why app authors need no section |
| --- | --- |
<!-- wcag-not-applicable:end -->

Every mapped criterion has a section above; none is marked not applicable.
When a criterion the toolkit maps cannot be acted on by an app, it is
listed in this table with its reason instead of being silently dropped.

## 5. The checklist

Copy this into your release checklist. Every item names the API or test
that proves it; the M289 suite checks that each proof exists in the source.

- [ ] **Every control is named.** Run the walker in your tests. Proof: `assert_all_named`, `Role::requires_name`.
- [ ] **Every control's role is the narrowest true one.** The specific word, not a generic container. Proof: `Widget::role`, `Role::from_name`.
- [ ] **Every advertised action is answered, and every answered action is advertised.** Proof: `a11y_actions`, `on_a11y_action`, `crates/alacer-testing/tests/m156_exit_criteria.rs`.
- [ ] **The state you own is exposed, not only painted.** Proof: `toggled`, `selected`, `expanded`, `invalid`, `value`.
- [ ] **Unavailable controls say so and hold no focus.** Proof: `enabled`, `focusable`.
- [ ] **Text in another language is tagged.** BCP 47, with the document language at the root. Proof: `language`.
- [ ] **Live updates have a route.** A declared region or one announcement per state change. Proof: `live`, `announce`, `Politeness`.
- [ ] **AT asks travel the real route, and a refusal is asserted as a refusal.** Proof: `A11yAction`, `dispatch_a11y_action`.
- [ ] **The keyboard reaches everything the pointer does.** Proof: `MonkeyMode::Keyboard`, `crates/alacer-testing/tests/m286_exit_criteria.rs`.
- [ ] **The AT walk is scripted.** One script step per finding. Proof: `alacer_testing::at_loop::run`, `SCRIPTS`, `crates/alacer-testing/tests/m283_exit_criteria.rs`.
- [ ] **The shipped palette passes contrast.** Proof: `contrast_ratio`, `audit`, `canonical_pairs`, `crates/alacer-testing/tests/m280_exit_criteria.rs`.
- [ ] **The high-contrast palette passes too.** Proof: `high_contrast_pairs`, `crates/alacer-testing/tests/m285_exit_criteria.rs`.
- [ ] **Pointer targets are at least 24×24.** Proof: `TARGET_SIZES`.
- [ ] **Focus is visible, not just stored.** Paint from the recorded flag. Proof: `set_focused`, `docs/production/a11y/wcag.md`.
- [ ] **Tests read the tree only, never a widget internal.** Proof: `query`, `expect_a11y`, `act_at`.
- [ ] **Nothing moves the pipeline off the UI thread.** Proof: `ThreadOwner`, `docs/production/threading.md`.

[`Role`]: https://docs.rs/alacer-core/latest/alacer_core/widget/enum.Role.html
[`LabelSource`]: https://docs.rs/alacer-core/latest/alacer_core/widget/enum.LabelSource.html
[`A11yAction`]: https://docs.rs/alacer-core/latest/alacer_core/widget/enum.A11yAction.html
