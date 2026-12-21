# Windows native menus: the Win32 menubar through `muda`

- **Milestone:** M231 (ADR-0252)
- **Gate:** the Windows live leg feeds G10 (the Windows job); no Windows host was
  available to this milestone.
- **Host of the recorded work:** macOS. The Win32 live behaviour cannot be
  observed here.
- **Command the live leg will run:**
  `cargo run -p alacer --example native_menu --features native-menu`
- **Result:** the model, the id mapping and the cfg gating are code-verified on
  the macOS host. The **Win32 live leg is UNVERIFIED**: no Windows run was
  executed, so this record has no pass/fail counts and claims none.

## What is code-verified here

All of this runs headlessly on any OS (`cargo test -p alacer-platform`,
`cargo test -p alacer-testing --test m231_exit_criteria`):

- **The model tree.** `MenuModel::standard` builds the app menu (About /
  separator / Quit), the Edit menu (undo, redo, separator, cut, copy, paste,
  separator, select all) and the Window menu (minimize, zoom, separator,
  close). The tree is toolkit-free: it has no `cfg(target_os)` arm.
- **The action-id mapping.** Every `MenuAction` round-trips through
  `MenuAction::id()` and `MenuAction::from_id(id)`, and an unknown native id
  answers `None` (the adapter ignores it). The keymap binds the same ids, so a
  menubar click and its chord reach the same `MenuDispatcher`.
- **The accelerator mapping.** Each item's `muda` accelerator comes from the
  same `MenuAction::chord()` the keymap binds; About and Zoom have none
  (menu-only).
- **The cfg gating.** `native_menu` is compiled only under
  `all(feature = "native-menu", any(target_os = "macos", target_os = "windows"))`.
  On every other OS the model still compiles and the module does not exist.
- **One shared Win32/macOS tree builder.** Both OS paths call the same
  `build_menubar`/`build_submenu`, and the same `MenuEvent` handler maps ids
  through `MenuAction::from_id`. The OS-specific half is only the
  attachment: `Menu::init_for_nsapp` on macOS, `Menu::init_for_hwnd` on
  Windows.

## The attach boundary

`muda`'s Win32 attachment is `unsafe fn Menu::init_for_hwnd(&self, hwnd:
isize)`: the caller must supply a valid window handle. This workspace sets
`unsafe_code = "forbid"` with no allow-list, so `alacer-platform` builds the
`muda` menu (its `HMENU` exists), installs the id-routing handler and keeps
the menu alive, but does not make that call. The app's platform loop owns it,
the same split ADR-0248 records for showing a native context menu. The
adapter exposes `NativeMenu::menu()` for that loop, and
`NativeMenu::haccel()` (Windows) for its `TranslateAcceleratorW`.

The consequence is honest: on Windows the menu is built and its ids are
routed, but it appears in the window only once the platform loop attaches the
`HMENU`.

## The Win32 live leg: the exact ask `[HW]`

On a Windows host, with a platform loop that owns the attach:

1. Call `unsafe { native_menu.menu().init_for_hwnd(hwnd) }` once the window
   exists (and translate accelerators with `native_menu.haccel()`).
2. Run `cargo run -p alacer --example native_menu --features native-menu`.
3. Confirm the Alacer / Edit / Window menus appear in the window's menubar.
4. Click every item, and press every chord, confirming each prints the same
   action id from both sources (`app.about`, `app.quit`, `edit.undo`,
   `edit.redo`, `edit.cut`, `edit.copy`, `edit.paste`, `edit.select_all`,
   `window.minimize`, `window.zoom`, `window.close`).
5. Confirm a disabled item (`MenuModel::set_enabled(action, false)`) is
   greyed and refuses its click.

Until that run exists, no line above is a claim about Windows behaviour.
