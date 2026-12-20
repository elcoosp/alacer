# Bug report as test: from a user report to a recorded `.alc` fixture

A `.alc` recording is a bug report that runs. Every step is semantic (a role
plus an accessible name, a key, or a coordinate), so the recording survives
layout drift, and replay goes through the harness's real input pipeline. This
is the workflow for turning a report into a committed fixture and a
regression test. The format is owned by `crates/alacer-testing/src/recording.rs`
(`Recording`, `Session`, `Step`); the version rule is
[`RECORDING_SCHEMA`](../adr/ADR-0180-m179-scope.md)'s compatibility rule.

## 1. Reproduce by hand, then name the canon

Read the report and reproduce it on a known app or widget canon (the todo
app, the data table, or the smallest widget that shows the bug). Write down:

- the viewport the reporter saw it at (replay refuses a mismatched one),
- the interactions, in order, and what each one targeted,
- the final state that is wrong (the a11y tree, a label's text, a toggle).

If you cannot reproduce it, do not record it. A recording of a bug you never
saw is prose with steps.

## 2. Record the session

Drive the interaction through a harness while it records, so what ran is
exactly what is saved:

```rust
let mut session = Session::begin(&mut harness);
session.type_text("hello");
session.press(Role::Button, "Increment");
let recording = session.finish();
```

`Session` records and executes in one pass. For a canon that needs an explicit
re-render between steps (the todo app's scoped patch), record the steps by
hand as `Step` values and interleave the rerender, the way
`crates/alacer-testing/tests/m6_exit_criteria.rs` re-blesses `todo.alc` under
`ALACER_RECORD=1`.

## 3. Save a minimal fixture

Save to `crates/alacer-testing/recordings/<bug>.alc` (or a corpus seed under
`fuzz/corpus/alc_replay/` when the report is really a *parser* report):

```rust
recording.save("crates/alacer-testing/recordings/checkbox_double_toggle.alc")?;
```

Trim the session to the steps that matter before committing: replay every
step, so a step that is scenery still has to resolve forever. Keep the
viewport that shows the bug.

Inspect the file. It is versioned JSON:

```json
{ "schema": 1, "viewport": [400.0, 400.0], "created_unix": 0,
  "steps": [{ "kind": "press", "role": "checkbox", "name": "write docs" }] }
```

Set `created_unix` to `0` in committed fixtures: it is metadata, and a
timestamp only makes the diff noisy. Never edit `schema` by hand to make a
fixture load.

## 4. Write the regression test

Add the test beside the canon it drives (or in the milestone suite that owns
the surface). The shape is always: fresh harness, same canon, load, replay,
assert the corrected final state.

```rust
#[test]
fn the_checkbox_double_toggle_report_replays() {
    let recording = Recording::load("crates/alacer-testing/recordings/checkbox_double_toggle.alc")?;
    let mut harness = TestHarness::new(recording.viewport[0], recording.viewport[1]);
    mount_the_reported_canon(&mut harness);
    recording.replay(&mut harness);
    assert_counter_state(&harness, "hello", 1); // the fixed answer, not the bug's
}
```

A recording that no longer describes the UI **panics** on replay by design:
that is the regression test failing, not flakiness. Do not wrap it in
`catch_unwind` to keep it green.

## 5. Gate the parser too

If the report is "it crashed / it loaded garbage" rather than "the wrong
thing happened", the bug is in the parser, not the session. Then:

- add the failing bytes as a seed under `fuzz/corpus/alc_replay/`,
- fix `Recording::parse` (never by widening the version check),
- let `alc_replay` fuzz the fix for 60 seconds.

The format's rules are: a newer or unknown `schema` is refused by version
before steps parse, with the named `RecordingRefusal::UnsupportedSchema`;
malformed JSON is an `io::Error` whose `source()` reaches the parse cause;
a non-finite number is refused as `RecordingRefusal::NonFiniteFloat` (it
would re-encode as `null`); arbitrary bytes never panic.

## 6. Commit

One commit carries the fixture, the test, and (if the parser changed) the
fix and the corpus seed. Message shape: `fix(<scope>): <what> (from
<report>)`. If the fixture needs a format change, bump `RECORDING_SCHEMA`,
refuse the old files by version, and say so in the commit: a version bump is
a breaking change for every committed recording.
