# Orca — not yet run — (awaiting operator)

Environment: a Linux desktop session (Wayland or X11) with Orca and the AT-SPI bus. None in this
workspace's CI (the declared rig is headless). Framework commit: the branch tip this file lands on.

Script:

1. Build and run the gallery on Linux: `cargo run -p alacer --example gallery`.
2. Start Orca (`orca`), enable the AT-SPI bridge (the accesskit_unix adapter is the tree's source).
3. Walk the gallery with Tab and the flat-review keys; record name/role/value/state per control.
4. Repeat the dialog/menu/tab/table focus checks, the text-edit checks and the live announcements.
5. Record every divergence as a defect with the AT-SPI tree dump beside it.

Result per step: not run.

Defects: none recorded yet.

Verdict: not run - blocked on a Linux desktop session and a human Orca session.

The headless proxy: the same `at_loop` scripts run on the AccessKit sink in CI on every OS.
