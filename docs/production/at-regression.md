# Live-AT findings → headless regression scripts

- **Milestone:** M283 (ADR-0212)
- **Gate:** G24 — `cargo test -p alacer-testing --test m283_exit_criteria`
- **Code:** `alacer_testing::at_loop` (`crates/alacer-testing/src/at_loop.rs`)
- **Scripts:** `SCRIPTS` in the same module
- **Live evidence:** `docs/production/at/<os>-<at>.md` (roadmap §7)

## What this is

A live screen-reader session is a `[H]` leg: a human drives VoiceOver, NVDA
or Orca and records what the AT read and asked. A live session cannot run
in CI, but its **findings** can: a finding is a sentence about a tree fact
or an action answer, and both are drivable headlessly through the real
pipeline (A4).

`alacer_testing::at_loop` is the landing strip. A finding becomes a
**script step with an expectation**; the exit-criteria suite runs every
script on every CI run. The live session stays the evidence for the human
leg; the script is the regression that keeps a fixed finding fixed.

No script claims a live session ran. The suite drives the a11y sink, the
focus funnel and the action door the way a platform adapter would; the
recorded evidence for the live leg is a separate file with a separate
verdict.

## The script format

A script is **data**: `AtScript { name, pattern, steps }`, where `steps` is
a `&'static [Step]`. `run(script)` mounts the pattern's fixture on a fresh
harness, settles, then runs each step and answers the first mismatch as an
`AtFailure { script, step, message }`.

### Locators

A `Locator { role, name, nth }` names a node the way an AT does:

- `role` — the semantic role (`Role::TextInput`, `Role::MenuItem`, …);
- `name` — a case-insensitive substring of the accessible name (`""`
  matches every node of the role, the query funnel's own rule);
- `nth` — which match in tree order, for unnamed siblings such as table
  rows (`Locator::nth(Role::TableRow, "", 1)` is the second row).

### Steps

Each step carries its own expectation.

| Step | Drives | Expects |
| --- | --- | --- |
| `Tab(at)` | the keyboard walk (`Tab`) | focus lands on `at` |
| `Focus(at)` | the pipeline focus door | focus is `at` |
| `Trap { scope, to }` | one walk inside a subtree (`focus_move_in`) | the landing is `to`, inside `scope` |
| `Read { at, facts }` | the a11y snapshot | every `Facts` field matches |
| `Type(text)` | typing into the focused widget | (the next `Read` checks the value) |
| `Key(key)` | one key press | (the next `Read` checks the effect) |
| `Invoke { at, ask, lands }` | the action door at the node's wire id | the word advertises `ask` exactly when `lands`, and the door answers `lands` |
| `Declare { at, fact }` | the app shell's mutate seam (`PAINT \| A11Y`) | the declaration moved (a script bug otherwise) |
| `Announce { text, politeness }` | the handler announcement route | the live region carries `text` at `politeness` |

### Facts

`Facts` is the set of tree properties an AT consumes. Every field is
optional: `None` means "not checked here", never a guessed default.

`value`, `toggled`, `selected`, `expanded`, `invalid` (+ `invalid_absent`),
`required`, `read_only`, `numeric_value`, `sort_direction`,
`position_in_set`, `size_of_set`, `level`, `live`, `children`, `enabled`,
`table_slot`, `scroll_offset`, `advertises`.

### Asks and declarations

- `Ask`: `Press`, `Increment`, `Decrement`, `ScrollUp/Down/Left/Right(unit)`,
  `SetValue`, `ReplaceSelectedText`, `SetTextSelection(start, end)`.
- `Fact`: `Invalid(Option<InvalidKind>)`, `Sort(Option<SortDirection>)`,
  `Selected(bool)`.

A `Declare` is the app shell's write after it reads an ask: the AT asks,
the app reconciles the retained widget through the mutate seam, and the
re-announcement makes the new word readable. Widgets never touch the tree
(axiom A1); the script's runner plays the shell.

## The five patterns

`SCRIPTS` covers the shapes the live matrices walk:

| Script | Fixture | Session it records |
| --- | --- | --- |
| `form` | label, required field, submit | label → field → value → error → cleared error |
| `menu` | menu bar, menu, enabled + disabled items | open → items → activate; the disabled item withholds the press |
| `dialog` | opener, dialog, field, Apply, Cancel | open → focus trap wraps inside → close returns to opener |
| `table` | table, headers, rows, cells | rows → cells → the sort word the app moves |
| `list` | scrollable list, content taller than viewport | scroll ask (item/page/step) → the position each lands |

Each script asserts tree facts, never widget internals: the snapshot the
AccessKit sink converts, the focus the pipeline resolves, the action word
the wire advertises.

## Turning a live finding into a script step

1. **Record the session** in `docs/production/at/<os>-<at>.md` using the
   roadmap §7 format (below). Give the finding an id (`VO-0007`,
   `NVDA-0012`, `ORCA-0003`).
2. **Find the pattern** the finding belongs to (form, menu, dialog, table,
   list). If it is a new app shape, add a `Pattern` variant and its fixture
   in `mount`.
3. **Write the step that reproduces it** with the expectation the AT
   *should* have had. Example: "VO never announced the invalid state after
   Submit" becomes, in the `form` script after the `Declare` of the invalid
   word:

   ```rust
   Step::Read {
       at: Locator::new(Role::TextInput, "Full name"),
       facts: Facts { invalid: Some(InvalidKind::True), ..Facts::NONE },
   },
   ```

   A finding about an ask lands as `Invoke { at, ask, lands }`; a finding
   about speech lands as `Announce { text, politeness }`; a finding about
   the walk lands as `Tab`/`Trap`.
4. **Run it against the old code**: it must fail (the finding is real). The
   `AtFailure` names the script and step.
5. **Fix the defect, run it again**: it passes. Commit the script with the
   fix, naming the finding id in the script's `name` or a comment beside the
   step.
6. **Never weaken an existing step** to go green. If the AT's expected
   behavior changed, that is a product decision with its own ADR.

A script may hold several findings; keep one step per finding so a failure
names exactly one.

## File naming

- **Engine and scripts:** `crates/alacer-testing/src/at_loop.rs`.
- **Gate:** `crates/alacer-testing/tests/m283_exit_criteria.rs` (the G24
  suite; it runs every script in `SCRIPTS`).
- **Live evidence:** `docs/production/at/macos-voiceover.md`,
  `docs/production/at/windows-nvda.md`,
  `docs/production/at/linux-orca.md`.
- **Finding ids:** `<AT>-<nnnn>` (`VO-`, `NVDA-`, `ORCA-`), cited in the
  evidence file and beside the script step.

## Recorded-evidence format (roadmap §7)

```markdown
# <AT or rig> — <date> — <operator>

Environment: OS version, AT version, framework commit, display/server.
Script: the exact walkthrough steps (reproducible).
Result per step: pass | fail(defect-id) | not-applicable.
Defects: id, severity, linked fix milestone.
Verdict: green | green-with-exceptions(list) | red.
```

Rules: a `red` verdict blocks the release exit, not the individual
milestone (the headless proxy may be `done` while the live leg is
`blocked`). Never mark a live leg `done` without an evidence file. The
recorded evidence is the human leg's proof; the scripts are the CI leg's.

## What is verified, and what is not

Verified headlessly by G24:

- every pattern script runs end to end through the real pipeline;
- the script table is well formed (unique names, non-empty steps, all five
  patterns covered);
- the runner is not vacuous (a deliberately wrong expectation fails at its
  step).

Not verified here, and never claimed:

- that a live VoiceOver, NVDA or Orca session ran;
- that a real AT speaks the announcements, or that a platform adapter maps
  every ask (the `at_action_loop` suite covers the boundary mapping
  headlessly).
