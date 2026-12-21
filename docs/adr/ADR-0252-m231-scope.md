# ADR-0252: M231 scope — Windows native menus through `muda`

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M231; `docs/architecture.md` §12
- **Depends on:** ADR-0241 (M220 native menu model), ADR-0197 (M186 platform seam), ADR-0248 (M265 the unsafe native-presentation precedent)
- **Companion suite:** `crates/alacer-testing/tests/m231_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/native_menu.rs`
- **Companion record:** `docs/production/windows-menus.md`

## Decision

M220 (ADR-0241) gave the framework one command vocabulary with two sources
(the native menubar and the keymap) and a macOS `NSMenu` adapter. M231 is the
same menubar on Windows: `muda`'s Win32 backend, the `HMENU` attached to the
window, and the same `MenuAction` ids routed through the same dispatcher.

The scope is the shared tree plus the per-OS attachment, never a second menu
stack:

- **The model is unchanged and toolkit-free.** `MenuModel::standard` builds
  the app / Edit / Window tree on every OS; it has no `cfg(target_os)` arm and
  no Win32 type. `MenuAction::id` stays the one round-trip key between the
  native `MenuId`, the keymap binding's name and the wire tag.
- **The adapter is now `#[cfg(all(feature = "native-menu",
  any(target_os = "macos", target_os = "windows")))]`.** On every other OS the
  model still compiles and the native module does not exist. The
  `native-menu` feature still enables the optional `muda` dependency.
- **One builder for both OSes.** `build_menubar` / `build_submenu` map the
  model onto `muda::Menu`, `muda::Submenu`, `muda::MenuItem` and separators,
  with `MenuId = action.id()` and the accelerator from `MenuAction::chord`.
  The macOS and Windows paths call the same code, so their trees, ids and
  shortcuts cannot drift.
- **One event handler.** `muda::MenuEvent::set_event_handler` maps the clicked
  id back through `MenuAction::from_id` and sends `PlatformEvent::Menu(action)`
  through the winit proxy. `WinitHandler` forwards it to
  `PlatformDriver::menu`, and `AlacerApp` hands it to the installed
  `MenuDispatcher`; the `native_menu` field keeps the menu alive.
- **The OS half is the attachment only.**
  - macOS: `Menu::init_for_nsapp`, and the `Window` submenu registered with
    `set_as_windows_menu_for_nsapp`.
  - Windows: the `muda` menu owns the Win32 `HMENU`; the attach is
    `Menu::init_for_hwnd(hwnd)`, an `unsafe` call (the handle must be valid).

The last point is the limit this workspace's `unsafe_code = "forbid"` sets.
`alacer-platform` builds the menu, routes its ids and keeps it alive, but does
not make the unsafe attach; the app's platform loop owns it, exactly as
ADR-0248 records for showing a native context menu. `NativeMenu::menu()`
exposes the menu for that loop and `NativeMenu::haccel()` (Windows) exposes the
accelerator table for `TranslateAcceleratorW`. The record
`docs/production/windows-menus.md` carries the exact ask and labels it
`[HW]`.

## Consequences

- Windows and macOS share the model, the ids, the accelerators, the tree
  builder and the event handler; a new menu action is one enum arm plus its
  chord, and both OS paths pick it up.
- The macOS path is unchanged behaviourally: same `NSMenu` installation,
  same Window-menu registration, same routed ids.
- The model and the id mapping stay testable headlessly on every OS; the
  M231 suite pins the tree, the shared mapping (no id literal in the adapter),
  the cfg gate and the record's honesty.
- **Not done here.** No unsafe `HMENU` attach in the crate (the platform loop
  owns it); no predefined OS items; no dynamic enablement from the live tree
  beyond the one model write; no menu localization; no Windows-blessed
  snapshot or perf work (M237/M238).
- **Hardware verify `[HW]`.** The Win32 live leg is **UNVERIFIED**: no
  Windows host ran this milestone, and no window was opened. The ask: on
  Windows, attach the menu with `init_for_hwnd`, run
  `cargo run -p alacer --example native_menu --features native-menu`, click
  the Alacer / Edit / Window items, and confirm every printed action id
  matches the id its chord prints.
