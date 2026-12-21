# ADR-0241: M220 scope — macOS native menus via `muda`

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M220; `docs/architecture.md` §12
- **Depends on:** ADR-0197 (M186 platform seam), ADR-0041 (M35 keymap)
- **Companion suite:** `crates/alacer-testing/tests/m220_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/native_menu.rs`

## Context

The platform seam (ADR-0197) had a window, a clipboard and an event loop, but
no menubar: an app could mount `alacer_widgets::MenuBar` in its own window and
bind window-level chords through the keymap (ADR-0041), while the macOS system
menubar stayed empty. The row asks for the real thing: adopt `muda` (A2), build
the NSMenu app/Edit/Window menus, and route a menu click into the app as the
same action its chord dispatches.

The tempting failure is a second vocabulary. A native menu with its own ids
and its own handler beside the keymap would drift: the chord would fire one
action, the menu item another, and neither table would know. The milestone's
whole point is one vocabulary with two sources.

## Decision

### The model is toolkit-free

`crates/alacer-platform/src/menu.rs` is always compiled, on every OS:

- **`MenuAction`** is the shared command vocabulary: `About`, `Quit`,
  `Undo`, `Redo`, `Cut`, `Copy`, `Paste`, `SelectAll`, `Minimize`, `Zoom`,
  `Close`. Each action has a stable **id** (`app.about`, `edit.undo`,
  `window.close`, …), a **label**, and (except About and Zoom) a **chord**
  built through `Chord::primary` so Command on macOS and Control elsewhere
  mean the same action. The id is simultaneously the native `MenuId`, the
  keymap binding's name, and the wire tag.
- **`MenuModel`** is the documented tree: `MenuModel::standard(app_name)`
  builds the app menu (About / separator / Quit), the Edit menu (undo, redo,
  separator, cut, copy, paste, separator, select all) and the Window menu
  (minimize, zoom, separator, close). Items carry an **enabled** flag with one
  reporting write (`set_enabled`), so a native item's availability is the
  same state the in-app availability tier would carry.
- **`MenuDispatcher`** is the one handler both sources call. `bind(&mut
  Keymap)` installs every chord under the action's id; `dispatch(action)` runs
  the handler for a native event.

### The action mapping

```
native MenuId ──MenuAction::from_id──▶ MenuAction ──MenuDispatcher::dispatch──▶ handler
keymap binding ──Chord::matches──────▶ MenuAction ──MenuDispatcher::dispatch──▶ handler
                      (bound under the same id)
```

The native adapter never invents an action: an id the vocabulary does not own
is ignored. The keymap side never invents a chord: `bind` walks
`MenuAction::ALL` and binds only the actions that answer `chord()`. The
round-trip test drives a synthesized press for every chorded action through
the real `Keymap`, asserting that the fired binding's name is the action id
and that the handler received the same action the menu event carries.

### The native adapter

`crates/alacer-platform/src/native_menu.rs`,
`#[cfg(all(feature = "native-menu", target_os = "macos"))]`:

- `muda` 0.22 (MSRV 1.92, below the workspace's 1.99; the local registry's
  newest compatible release resolves it) is an **optional** dependency of
  `alacer-platform`, enabled by the `native-menu` feature. It is adopted with
  `default-features = false`: the GTK backend is a Linux concern the macOS
  menubar never compiles (muda's no-GTK Linux path is a noop backend, so the
  feature is harmless to resolve elsewhere).
- `NativeMenu::install(model, proxy)` builds one `muda::MenuItem` per model
  item with `MenuId = action.id()`, sets the accelerator from the same
  `MenuAction::chord` (mapping the framework's logical key onto
  `muda::accelerator::KeyAccelerator`), appends the submenus to a
  `muda::Menu`, calls `init_for_nsapp` (the system menubar) and registers the
  Window submenu with `set_as_windows_menu_for_nsapp`.
- `muda::MenuEvent::set_event_handler` maps the clicked id back through
  `MenuAction::from_id` and sends `PlatformEvent::Menu(action)` through the
  winit proxy. `WinitHandler` forwards it to `PlatformDriver::menu`, and
  `AlacerApp` hands it to the installed `MenuDispatcher`; the `native_menu`
  field on `WinitPlatform` keeps the menu alive.

The seam grew two defaulted methods so nothing else breaks: `Platform::
attach_menu` (the platform's to consume) and `PlatformDriver::menu` (the
app's to answer). `AppBuilder::menu(model, dispatcher)` is the assembly door.

### Per-OS notes

- **macOS**: the menubar is the system one (NSMenu). With `native-menu` the
  app menu is the OS app menu, and the Window menu is registered as such.
- **Every other OS**: the native module is **gated off** (the `cfg` above),
  the `native-menu` feature is inert, and the model still compiles and runs
  as the in-app vocabulary. `attach_menu` logs the documented no-op. Windows
  native menus are M231; context menus are M265.
- **macOS without the feature**: the model is accepted and not shown; the
  chords still fire.

## Consequences

- One action vocabulary spans the menubar, the keymap, and the wire: adding
  an action is one enum arm plus its chord, and both sources pick it up.
- The model is testable headlessly on every OS; the exit suite pins the tree,
  the shortcuts, the enabled states, the id round-trip and the gating
  documentation.
- The native adapter is thin and replaceable: `muda` is the adopted core,
  never forked, and its errors ride `NativeMenuError` whole.
- **Not done here.** No predefined OS items (About/Quit/undo ride our own
  routable items, not `PredefinedMenuItem`'s responder-chain behavior); no
  Windows or Linux menubar (M231); no context menus (M265); no dynamic
  enablement from the live tree beyond the one model write; no menu
  localization.
- **Human verify `[H]`.** The live NSMenu leg is **UNVERIFIED** by the suite:
  no test opens a window or clicks the menubar. The ask: on macOS, run
  `cargo run -p alacer --example native_menu --features native-menu`, confirm
  the Alacer / Edit / Window menus appear in the system menubar, click one
  item, and confirm the printed action id matches the id its chord prints.
