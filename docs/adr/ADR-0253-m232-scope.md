# ADR-0253: M232 scope — Windows dialogs and tray

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M232
- **Depends on:** ADR-0242 (M221 dialog and tray seam), ADR-0197 (M186 platform seam), ADR-0244 (M234 Windows DPI)
- **Companion suite:** `crates/alacer-testing/tests/m232_exit_criteria.rs`
- **Companion record:** `docs/production/windows-dialogs-tray.md`
- **Companion example:** `crates/alacer/examples/native_dialogs.rs`

## Context

M221 adopted `rfd` for the OS's file panels and alerts and `tray-icon` for
the status item, behind the `dialogs` and `tray` features, and proved the
model headlessly on macOS. Its ADR ended with the per-OS follow-ups: on
Windows `rfd` uses `IFileDialog` and `tray-icon` uses
`Shell_NotifyIcon`, and the macOS cut left the window parent unthreaded
("the request model deliberately carries no window handle").

That omission is the Windows-critical one. `IFileDialog::Show` takes an
owner `HWND`, and so does `MessageBoxW`; with no owner the panel attaches to
whatever window is foreground. The M186 escape hatch exposes raw handles,
but `raw-window-handle` only turns a raw handle back into a
`WindowHandle` with `unsafe` (`WindowHandle::borrow_raw`), and this
workspace forbids unsafe code. So the owner cannot travel as a bare pointer.

This cut ran on macOS: the Windows behavior cannot be observed here, only
read in the pinned crate sources and modeled.

## Decision

### The owner is threaded through a shared slot, not the request

`NativeDialogs` holds a `DialogOwnerSlot`
(`Rc<RefCell<Option<DialogOwner>>>`). `AppBuilder::dialog_owner(slot)` hands
the slot to the loop; `AlacerApp::resumed` fills it from
`PlatformWindow::dialog_owner()` once the window exists; every request reads
the slot and passes it to `DialogBackend::set_owner` (a defaulted method, so
existing fakes keep compiling). The `rfd` adapter stores it and calls
`set_parent` on every file panel and alert, which on Windows becomes the
`HWND` above.

`DialogOwner` wraps any `HasWindowHandle + HasDisplayHandle` value
(`Arc<dyn WindowOwner>` over a local combined trait). It deliberately does
**not** accept `RawWindowHandle`: the M186 hatch's raw values cannot be
converted without unsafe, so an app that has only them wraps the real
window, not the numbers. `WinitWindow` supplies `Arc<Window>`, which
implements both handle traits and is `'static`.

The request model stays handle-free (M221's decision): the owner is a
property of the *session*, not of one ask.

### Windows specifics are the adopted cores' code path

No `cfg(target_os = "windows")` forks Alacer's dialog model or adapter:
`rfd` chooses `IFileOpenDialog` (open, multi, folder) or `IFileDialog`
(save), builds `COMDLG_FILTERSPEC`s, sets the default extension from the
first filter's first extension, and maps the filterless case to
`All Files` / `*.*`. The record documents each.

The tray has exactly one Windows arm: `NOTIFYICONDATAW::szTip` is 128
UTF-16 units and `tray-icon` truncates there (possibly splitting a surrogate
pair), so `TrayConfig::windows_tooltip` cuts at a `char` boundary first,
applied under `cfg(target_os = "windows")`. `HICON` creation (BGRA + AND
mask from alpha), the hidden `tray_icon_app` window, the `HMENU` and
`TrackPopupMenu` are `tray-icon`'s; the record documents them.

### The example is the same example

`native_dialogs` passes `owner_slot()` to the builder and documents the
Windows path. It needs the same `dialogs,tray` features; the model tests run
everywhere.

## Consequences

- Dialogs opened while the Alacer window exists are owned by it on Windows,
  and the same code parents sheets on macOS and the portal identifier on
  Linux.
- The platform, not the app, supplies the owner; an app that already holds a
  window can still call `NativeDialogs::set_owner` directly.
- The slot is `Rc<RefCell<_>>`: main-thread only, matching the panels' own
  rule. Multi-window (M213) will have to grow a per-window owner.
- **Not done here.** No live Windows run: every Win32 fact is code-verified
  against `rfd` 0.18.0 / `tray-icon` 0.27.0, and the record labels the live
  leg `UNVERIFIED` with the exact ask. No tray submenus, no per-monitor icon
  scaling, no custom `muda` accelerators.
