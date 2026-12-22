# Windows dialogs and tray (M232)

|              |                                                                                        |
| ------------ | -------------------------------------------------------------------------------------- |
| Milestone    | M232 "Windows dialogs & tray: rfd IFileDialog + tray-icon"                              |
| Scope ADR    | `docs/adr/ADR-0253-m232-scope.md`                                                       |
| Base         | M221 / `ADR-0242` (the dialog and tray seam)                                            |
| Adopted cores| `rfd` 0.18.0, `tray-icon` 0.27.0 (pinned in `Cargo.lock`)                                |
| Host         | macOS (this cut): the Windows leg below is **UNVERIFIED**                               |

This record separates what was read in the pinned crate sources from what
was run. Nothing in the second half is claimed as measured: no Windows host
was available for this cut, so no panel, alert or notification-area icon was
opened.

**Code-verified** means: read in the source of the exact version in
`Cargo.lock`, and for Alacer's own side compiled and exercised by
`crates/alacer-testing/tests/m232_exit_criteria.rs` on this host.

## 1. The dialog code path on Windows (`rfd` 0.18.0)

`rfd`'s Windows backend lives in `src/backend/win_cid/`. The COM dialog is
`file_dialog/com.rs`: `IFileDialogV` is the hand-written vtable, and
`IFileOpenDialogV` extends it (`IFileOpenDialog` is an `IFileDialog` plus
`GetResults`). What each request builds (`file_dialog/dialog_ffi.rs`):

| Alacer request | `rfd` call | COM object | Win32 options |
| --- | --- | --- | --- |
| `OpenFile`, one | `pick_file` | `IFileOpenDialog` | none beyond the filters |
| `OpenFile`, many | `pick_files` | `IFileOpenDialog` | `FOS_ALLOWMULTISELECT` |
| `SaveFile` | `save_file` | `IFileDialog` | none beyond the filters |
| `PickFolder` | `pick_folder` | `IFileOpenDialog` | `FOS_PICKFOLDERS` |
| `Message`, `Confirm` | `MessageDialog::show` | none | `MessageBoxW` (see below) |

The Windows-specific facts our adapter inherits from `rfd`:

- **Filters.** `add_filters` turns each Alacer [`FileFilter`] into a
  `COMDLG_FILTERSPEC` (`pszName` = the display name, `pszSpec` =
  `*.txt;*.md`). With no filters, `rfd` adds one `All Files` / `*.*` entry
  so the panel is never filterless.
- **Default extension.** `add_filters` takes the **first extension of the
  first filter** and calls `IFileDialog::SetDefaultExtension`. That is why
  the example lists `Text (*.txt, *.md)` before `All files (*.*)`: the save
  panel pre-fills `.txt`.
- **Initial directory.** `set_path` parses the path with
  `SHCreateItemFromParsingName` and calls `SetFolder` (not
  `SetDefaultFolder`, which `rfd` notes does not guarantee the path).
- **Suggested name.** `SetFileName` on the save panel.
- **Show.** `IFileDialog::Show(hwnd)`; the owner is `None` → `NULL`.
- **Alerts.** With `rfd`'s default features the message dialog is
  `MessageBoxW` with `hwndParent` (the `common-controls-v6` feature, which
  this workspace does not enable, would switch it to
  `TaskDialogIndirect`). The buttons map `Ok`/`OkCancel`/`YesNo`/
  `YesNoCancel` onto `MB_*`, and a dismissal is `IDCANCEL` →
  `DialogOutcome::Cancelled`.

`rfd` owns the OS split: `crates/alacer-platform/src/dialogs.rs` has no
`cfg(target_os)` at all (`m232_exit_criteria` asserts that), and the same
model drives `NSOpenPanel` on macOS and `IFileDialog` on Windows.

## 2. The owner window (`HWND`)

`IFileDialog::Show` and `MessageBoxW` take an owner `HWND`; without it the
panel owns the foreground window instead of the Alacer window. `rfd` reads
it from `set_parent(&W)`, which requires `W: HasWindowHandle +
HasDisplayHandle` and stores `RawWindowHandle` / `RawDisplayHandle`
internally (`file_dialog.rs:101`, `message_dialog.rs:72`). The Windows
backend maps `RawWindowHandle::Win32(handle)` to
`handle.hwnd.get()` (`dialog_ffi.rs`, `message_dialog.rs`).

Alacer's side threads it as follows:

1. `PlatformWindow::dialog_owner()` (`crates/alacer-platform/src/platform.rs`)
   answers the native window as a `DialogOwner`; the default is `None`, so a
   mock or headless host owns nothing.
2. `WinitWindow` answers `DialogOwner::new(self.window.clone())` from its
   `Arc<winit::window::Window>` (the same window the M186 escape hatch reads
   raw handles from).
3. `NativeDialogs` holds the owner in a shared `DialogOwnerSlot`
   (`Rc<RefCell<Option<DialogOwner>>>`). `AppBuilder::dialog_owner(slot)`
   hands the slot to the loop, and `AlacerApp` fills it in `resumed` — the
   one moment the window exists. The example wires exactly this:
   `dialogs.borrow().owner_slot()` into `AppBuilder::dialog_owner`.
4. On every request, `NativeDialogs::request` reads the slot and passes it to
   `DialogBackend::set_owner`; the `rfd` adapter stores it and calls
   `set_parent` on every file panel and alert.

**Why not a bare `RawWindowHandle`?** The M186 escape hatch returns
`RawWindowHandle` / `RawDisplayHandle`, and turning one back into a
`WindowHandle` is `WindowHandle::borrow_raw`, which is `unsafe`. This
workspace forbids unsafe code (`unsafe_code = "forbid"`), so `DialogOwner`
accepts a real `HasWindowHandle + HasDisplayHandle` value (a window) and
never a bare pointer. An app that holds only the raw handles wraps the
window it got them from.

`DialogOwner` is `Arc<dyn WindowOwner>` where
`trait WindowOwner: HasWindowHandle + HasDisplayHandle`; a `dyn WindowOwner`
implements its supertraits, so the delegation is safe and allocation-free
per call.

## 3. The tray code path on Windows (`tray-icon` 0.27.0)

`tray-icon`'s Windows backend is `src/platform_impl/windows/`.

- **HICON from RGBA** (`icon.rs`). `Icon::from_rgba` validates
  `width * height * 4` bytes, then `into_windows_icon`:
  converts the pixels RGBA → BGRA in place, builds the 1-bit AND mask from
  the alpha channel (`a.wrapping_sub(255)`, i.e. inverted alpha), and calls
  `CreateIcon(NULL, width as i32, height as i32, 1, 32, and_mask, bgra)`.
  The `HICON` is wrapped in an RAII type and destroyed on drop. A malformed
  buffer fails before any Win32 call (Alacer's `TrayIcon::from_rgba` already
  refuses it with `TrayError::InvalidIcon`).
- **The window** (`mod.rs`). `tray-icon` registers the class
  `tray_icon_app` and creates a **hidden top-level window**
  (`CreateWindowExW` with `WS_EX_NOACTIVATE | WS_EX_TRANSPARENT |
  WS_EX_LAYERED | WS_EX_TOOLWINDOW`, `WS_OVERLAPPED`, zero size). It is *not*
  an `HWND_MESSAGE` message-only window (the roadmap's shorthand); it is a
  hidden, taskbar-less window with its own `wndproc`, which receives the
  notification-area callback. `WS_EX_TOOLWINDOW` is what keeps it out of the
  taskbar. `ChangeWindowMessageFilterEx` lets the shell's
  `TaskbarCreated` broadcast through UIPI; on that message the icon is
  re-registered (explorer restarted).
- **The icon** (`Shell_NotifyIconW`, `NOTIFYICONDATAW`): `hWnd` = the hidden
  window, `uID` = a process counter, `uCallbackMessage` = `WM_USER_TRAYICON`
  (6002), `hIcon` = the `HICON`, `szTip` = the tooltip (128 UTF-16 units),
  `uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP`, plus `NIF_GUID` when a stable
  identity is set. `NIM_ADD` / `NIM_MODIFY` / `NIM_DELETE` drive the icon's
  life.
- **The menu handle.** `tray-icon` re-exports `muda`; a `muda::Menu` is an
  `HMENU`. `tray-icon` stores `menu.hpopupmenu()` in its window data and, on
  a click that should open the menu, calls `SetForegroundWindow(hwnd)` then
  `TrackPopupMenu(menu, TPM_BOTTOMALIGN | TPM_LEFTALIGN, x, y, 0, hwnd,
  NULL)`, then posts `WM_NULL` (the documented Win32 popup-menu dance).
  Menu item events are `muda`'s; Alacer's adapter maps them back through its
  `alacer-tray-<n>` id prefix.
- **Tooltip limit.** `szTip` is 128 UTF-16 units. `tray-icon` copies
  `min(tip.len(), 128)` units, which can split a surrogate pair. Alacer now
  models the limit (`TrayConfig::windows_tooltip`, `WINDOWS_TOOLTIP_UTF16_LIMIT`)
  and cuts at a `char` boundary before handing the tip over, only on
  Windows (`#[cfg(target_os = "windows")]` in the adapter, the one such arm).
- **Title.** `with_title` is a macOS status-item fact: the Windows
  `set_title` is a no-op (`mod.rs:321`). The example still sets it; Windows
  ignores it.

## 4. What the model verifies on every host

`crates/alacer-testing/tests/m232_exit_criteria.rs` runs on macOS and checks
the parts that are not the OS:

- the owner slot reaches the backend on each request, including one filled
  after the handle was built (the platform's `resumed` ordering), and the
  direct setter shares the slot;
- `DialogOwner` delegates `window_handle` / `display_handle` (a stand-in
  window answers the honest `HandleError::Unavailable`);
- the model half of `dialogs.rs` and `tray.rs` has no `target_os` fork and no
  per-OS module: one model, shared with macOS;
- `dialogs.rs` has no `cfg(target_os)` at all, and `tray.rs` has exactly one
  Windows arm (the tooltip cut);
- the `rfd` adapter parents every panel and alert through `DialogOwner`;
- the tooltip cut is 128 UTF-16 units, keeps 64 emoji whole, drops a 65th
  whole (never a lone surrogate), and answers `None` for no tooltip.

The `m221_exit_criteria` suite still covers the shared request/outcome and
menu/event vocabulary; this milestone does not duplicate it.

## 5. The live leg: UNVERIFIED (`[HW]`)

No Windows host was available for this cut. Nothing below was run:

- `IFileOpenDialog` / `IFileDialog` opening owned by the Alacer window, with
  the filter picker, the `.txt` default extension, multiselect and the
  folder mode;
- `MessageBoxW` for each alert level and button set, owned by the window;
- `Shell_NotifyIcon` showing the icon, the `TrackPopupMenu` menu, a menu
  choice routed back as `TrayEvent::Menu`, and the tooltip.

**Exact ask:** on a Windows host (10 1703+ for the DPI default, any recent
Windows for the rest), run the example on Windows
(`cargo run -p alacer --example native_dialogs --features dialogs,tray`),
open each panel (open, save, folder, info, warning, error, confirm), then
click the tray menu (each item, including the check item and Quit), and confirm
each typed outcome the status label prints is what the OS showed. Record
the run in this file before the leg is called verified.
