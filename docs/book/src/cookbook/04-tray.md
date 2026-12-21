# A tray icon

**Problem:** the app should keep a status item in the system tray with a small
menu, and route its choices back into the app.

**Solution:** describe the menu and icon as data (`TrayMenu`, `TrayIcon`,
`TrayConfig`), show it through one `TrayHost`, and drain `TrayEvent`s on the
event loop's idle hook. The host is process-wide: one status item per app.

```rust
use alacer::platform::{TrayIcon, TrayItemId, TrayMenu};

let menu = TrayMenu::new()
    .item(TrayItemId::new(1), "Show Alacer")
    .check(TrayItemId::new(2), "Mute", false)
    .separator()
    .item(TrayItemId::new(3), "Quit");
assert_eq!(menu.len(), 4);

// A 1×1 amber pixel is a valid RGBA icon; a malformed bitmap is an Err.
let icon = TrayIcon::from_rgba(vec![255, 191, 0, 255], 1, 1);
assert!(icon.is_ok());

println!("tray entries: {}", menu.len());
// => tray entries: 4
```

**Gotchas**

- Create and poll the tray on the thread that owns the event loop. The
  underlying `tray-icon` objects are main-thread objects on every platform.
- `TrayHost::show` refuses a second host instead of stealing the first one's
  events. Keep one handle alive for the process lifetime.
- Item ids are the app's own. A menu with two entries sharing one id is
  refused (`TrayError::DuplicateItem`).
- Draining events is the app's job: a production app does it on its idle
  hook, the example does it from a button.

**See also:** [`crates/alacer-platform/src/tray.rs`](../../../../crates/alacer-platform/src/tray.rs)
is the seam, and [`crates/alacer/examples/native_dialogs.rs`](../../../../crates/alacer/examples/native_dialogs.rs)
builds a tray beside the dialogs (`--features dialogs,tray`).
