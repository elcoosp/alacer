# ADR-0242: M221 scope — macOS dialogs and tray (rfd and tray-icon)

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M221 (`docs/architecture.md` §12, §20)
- **Depends on:** ADR-0197 (M186 platform seam), ADR-0020 (clipboard adapter precedent), ADR-0179 (M168 error taxonomy)
- **Companion suite:** `crates/alacer-testing/tests/m221_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/native_dialogs.rs`

## Context

The truth ledger names the gap plainly: `muda`/`rfd`/`tray-icon` are absent
from the lockfile, so the framework has no native file panels, no native
alerts and no status item. The app-side `Dialog` widget (M134, ADR-0138) is
a *tree* window with the `Dialog` role; it draws a modal conversation inside
the Alacer window, but it cannot open the OS's own `NSOpenPanel`, ask
`NSAlert`, or put an icon in the macOS menu bar.

The platform seam (M186, ADR-0197) is the right home: it already owns the
window, the clipboard adapter and the winit loop, and the roadmap assigns
this row to the platform crate. M220 adopts `muda` for the native menu bar
in a sibling milestone; it is **not** in this branch's base, so the tray
menu here must not depend on it. M216 (Linux packaging) and M232 (Windows
dialogs and tray) are the per-OS follow-ups that ride this seam.

## Decision

Adopt two proven cores behind their own platform features, and own only the
composition:

```toml
# the workspace pins
rfd = "0.18.0"
tray-icon = "0.27.0"

# alacer-platform
[features]
dialogs = ["dep:rfd"]
tray = ["dep:tray-icon"]
```

Both features are **off by default**: the default build stays winit-only,
and the `alacer` facade forwards them (`dialogs`, `tray`) so the example
declares `required-features = ["dialogs", "tray"]`. `ci-bundle` does not
include them (they are OS-facing, human-verified legs; a headless CI box has
no panels to open).

### The dialog model

`crates/alacer-platform/src/dialogs.rs` defines the vocabulary; no `rfd`
type crosses the seam.

| Request | Fields | Outcome it asks |
| --- | --- | --- |
| `OpenFile` | title, filters, multiple, initial directory | `Picked(path)` or `PickedMany(paths)` |
| `SaveFile` | title, filters, suggested name, initial directory | `Saved(path)` |
| `PickFolder` | title, initial directory | `Picked(path)` |
| `Message` | level (info/warning/error), title, description, buttons | `Answered(answer)` |
| `Confirm` | title, description, cancellable | `Answered(yes/no)` |

`DialogOutcome` is `Picked` / `PickedMany` / `Saved` / `Answered` /
`Cancelled`. `DialogAnswer` is `Ok` / `Yes` / `No` / `Custom(label)`. A
`FileFilter` is a display name plus extensions.

Three rules make the model honest:

- **Cancellation is a named outcome.** `DialogOutcome::Cancelled` is the
  user dismissing a panel, alert or window; it is never an empty path, an
  empty vector or a collapsed `None`. The m221 suite asserts exactly that.
- **The request kind keeps its answer kind.** The `rfd` adapter re-checks
  its answer against the request and refuses a mismatch
  (`DialogError::MismatchedOutcome`) rather than handing a path to an alert
  caller.
- **Refusal is typed.** `DialogError` is `Unavailable` (the feature is not
  compiled), `InvalidRequest { reason }`, `Backend { message }` or
  `MismatchedOutcome { asked, answered }`, each with an M168-style
  `species()` (`platform.dialog.*`). Folding the species into core's
  `PlatformRefusal` is a coordinated change with the taxonomy's owner, not
  this row's.

`DialogBackend` is the engine trait (`request(&DialogRequest) ->
Result<DialogOutcome, DialogError>` plus a diagnostic `name`), and
`NativeDialogs` is the app handle (`new()` resolves to `rfd` when the
feature rides and to the honest refusal otherwise; `with_backend` installs a
fake). The suite's fake backend proves the trait is implementable outside
the crate.

### Sync, not async

The seam is **synchronous**: `NativeDialogs::request` blocks until the user
answers.

- On macOS the panels and alerts are AppKit objects that must run on the
  main thread, which the winit event loop owns. `rfd`'s async API does not
  lift that; it only moves the wait off the caller's stack. The OS runs a
  nested modal run loop while the panel is up, so the app's window keeps
  repainting and answering events even though this call has not returned.
- Windows and Linux block the same loop the same way. An app that wants the
  answer later can run the request on a worker thread and route it back
  through the loop's user-event channel; that is the caller's composition,
  not the seam's contract.
- An async shape was considered and refused: it would either promise
  off-main-thread panels on macOS (untrue) or need a runtime the platform
  does not own.

### The tray model

`crates/alacer-platform/src/tray.rs` is the minimal tray menu model this
milestone owns (M220's `muda` menu is not in the base, and the tray needs
only items, checks and separators):

- `TrayItemId(u32)` — the app's name for one entry, `Display`ed as
  `tray item N`.
- `TrayEntry` — `Item { id, label, enabled }`, `Check { id, label, checked,
  enabled }` or `Separator`.
- `TrayMenu` — the ordered entries, with `find`, `ids`, `duplicate_id`,
  `len`/`is_empty` and `validate()` (unique ids, non-blank labels).
- `TrayIcon` — RGBA pixels validated against `width * height * 4`.
- `TrayConfig` — icon, menu, optional tooltip and title, and the
  left-click-opens-menu flag (the macOS status-item convention, on).
- `TrayEvent` — `Menu(TrayItemId)`, `Click`, `DoubleClick`.
- `TrayError` — `Unavailable`, `InvalidIcon`, `DuplicateItem`, `EmptyLabel`,
  `AlreadyOwned`, `Backend`, each with a `platform.tray.*` species.

`TrayBackend` is the engine trait (`show`, `hide`, `is_visible`,
`set_menu`, `poll_event`, `name`) and `TrayHost` is the app handle with the
show/hide `toggle`. The `tray-icon` adapter maps the model onto its `muda`
menu (ids are namespaced `alacer-tray-<n>` and parsed back), installs the
global menu/icon event handlers once and forwards them into a channel the
host polls. Because those handlers are process-global, one tray host per
process is supported; a second `show` refuses with
`TrayError::AlreadyOwned` rather than stealing the first one's events.

### Per-OS notes

- **macOS (this row).** `rfd` uses `NSOpenPanel`/`NSSavePanel`/`NSAlert`
  (AppKit, main thread); `tray-icon` creates an `NSStatusItem`. The panels
  are app-modal: the request model deliberately carries no window handle,
  so a sheet is not window-attached until the seam grows the parent (the
  `raw-window-handle` escape hatch is already there for it).
- **Windows (M232).** `rfd` uses `IFileDialog` and the task dialog;
  `tray-icon` uses `Shell_NotifyIcon`. The same model, the same sync call.
- **Linux (M216).** `rfd`'s default features are the XDG portal
  (`xdg-portal`) with Wayland support; the `gtk3`/`gtk4` alternatives are a
  packaging choice. `tray-icon` defaults to `libappindicator`; the `ksni`
  feature is the StatusNotifier alternative. Distribution packaging (M216)
  owns those choices, which is why the features stay off by default.

### Headless-verified vs live

Verified by `m221_exit_criteria` against the real model (no OS call):

- a fake backend receives exactly the request (filters, directory,
  multiplicity) and its typed answer comes back unchanged;
- each request kind keeps its outcome vocabulary, and a mismatch is a
  typed error;
- a cancellation is `DialogOutcome::Cancelled` with no path, distinct from
  an empty path or an empty vector;
- an unavailable backend and a backend failure are the typed taxonomy;
- the tray menu builds in order, refuses duplicate ids and blank labels,
  validates icons, and the host shows, toggles, updates its menu and routes
  its scripted events.

**UNVERIFIED (live, `[H]`):** the real panels, alerts and status item. No
human session was run for this cut, and the one live-leg test is
`#[ignore]`d with that reason. The exact ask: on a Mac, run
`cargo run -p alacer --example native_dialogs --features dialogs,tray`,
open the file panels and each alert, and click the tray icon and its menu
items (then drain them), recording that every typed outcome is what the OS
showed. The Windows and Linux legs belong to M232 and M216.

## Consequences

- An app can open the OS's file panels and alerts and show a status item
  through one typed model, with no `rfd` or `tray-icon` type in its source.
- The default build is unchanged: both cores ride opt-in features.
- The tray model is deliberately smaller than `muda`'s menu; when M220's
  menu model lands, a shared vocabulary can be factored out without
  changing the tray's event contract.
- **Not done here.** No live `[H]` verification; no window-attached sheets
  (no parent handle in the model); no tray submenus, accelerators or
  dynamic check-state writes from the OS back into the model; no async
  dialog wrapper; no per-OS packaging (M216/M232).
