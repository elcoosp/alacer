# VoiceOver — not yet run — (awaiting operator)

Environment: macOS 26 (Apple Silicon). VoiceOver (built in). Framework commit: the branch tip this file
lands on. Display: any.

Script: the walkthrough the M219 matrix will record, reproducible step by step.

1. Build the gallery: `cargo run -p alacer --example gallery`.
2. Enable VoiceOver (Cmd+F5). Set verbosity to the default.
3. Walk the gallery with VO+Right through every control; for each, record the spoken name, role,
   value and state, and whether it matches `docs/production/a11y/wcag.md`'s matrix row.
4. Open a dialog, a menu, a tab list and a table; confirm focus enters, is trapped, and returns.
5. In the text field, type, arrow, select and edit; confirm the caret and word feedback.
6. Trigger a toast and a form error; confirm the live announcement is spoken once.
7. Exercise the action tier: VO+Space on a button, a slider, a checkbox.

Result per step: not run (0-7).

Defects: none recorded yet.

Verdict: not run - blocked on a human VoiceOver session.

The headless proxy already in the tree: `crates/alacer-testing/src/at_loop.rs` (M283) drives the same
tree, focus and action facts as data scripts for the form, menu, dialog, table and list patterns;
`crates/alacer-testing/tests/at_action_loop.rs` and `m283_exit_criteria.rs` are green. The live leg
records what a real AT *says*, which the headless proxy cannot.
