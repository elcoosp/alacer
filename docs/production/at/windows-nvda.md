# NVDA — not yet run — (awaiting operator)

Environment: Windows host required (none in this workspace's CI). NVDA (the free screen reader), the
NVDA controller client for scripting. Framework commit: the branch tip this file lands on.

Script:

1. Build and run the gallery on Windows: `cargo run -p alacer --example gallery`.
2. Start NVDA, then the NVDA Controller Client (`nvdaControllerClient` DLL) so a script can speak and
   query focus.
3. Walk the gallery with Tab and the arrow keys; record name/role/value/state per control against the
   WCAG matrix.
4. Repeat the dialog/menu/tab/table focus checks and the text-edit and live-announcement checks of the
   VoiceOver script (steps 4-7).
5. Record every divergence as a defect with the AccessKit node dump beside it.

Result per step: not run.

Defects: none recorded yet.

Verdict: not run - blocked on a Windows host and a human NVDA session.

The headless proxy: the same `at_loop` scripts run on the AccessKit sink in CI on every OS.
