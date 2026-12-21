# ADR-0248: M265 scope — context menus by pointer and keyboard

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M265; `docs/architecture.md` §12
- **Depends on:** ADR-0241 (M220 native menu model), ADR-0141 (M137 the menu tier), ADR-0031 (M25 focus scope), ADR-0197 (M186 platform seam), ADR-0028 (M22 availability tier)
- **Companion suite:** `crates/alacer-testing/tests/m265_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/context_menu.rs`

## Context

The menu tier (ADR-0141) had the words for a menubar, a summoned list and
its entries, and M220 (ADR-0241) had one command vocabulary with two sources
for the system menubar. Neither answered the other menu every desktop app
has: the transient list a secondary click or the Menu key summons at the
thing the user pointed at. The roadmap row asks for exactly that: right-click
and the Menu key, in-app popup positioning, and an optional native route.

The tempting failure is a second menu stack: a `Menu` the app mounts with no
opener, its own key handling, and a focus move nobody restores. The
milestone's point is that the opener, the popup, its rows and the keyboard
are one declaration read by every node.

## Decision

### The declaration is a shared handle

`crates/alacer-widgets/src/context_menu.rs`:

- **`ContextMenuEntry`** is one command: a label, an availability flag (the
  M22 tier) and an optional activation handler.
- **`ContextMenuHandle`** is the declaration: the entries, the open state,
  the requested anchor, the clamped position, the active entry, the viewport
  and the focus-restore target. It is cloned into every widget so the tree
  and the keyboard can never disagree. `on_change` installs the app's wake
  (the patch channel), fired on every open, close, move and activation.
- **`ContextMenuTarget`** is the opener: a focusable container around the
  content the menu belongs to.
- **`ContextMenuPopup`** (`Role::Menu`) is the summoned list and
  **`ContextMenuItem`** (`Role::MenuItem`) its rows.
- **`ContextMenuController`** is the app-level wiring: it mounts the popup
  exactly while the handle is open and moves focus. It runs from the patch
  hook, the same place a virtualized list lands its window.

### The opening rules

- **Secondary button**: `PointerEvent::Down { button: Right, position }` on
  the target opens at `position` (window coordinates). The matching `Up` is
  consumed so a right-click never clicks through.
- **Menu key**: `Key::ContextMenu` on the focused target opens anchored to
  the node. The platform normalizes the dedicated Menu key
  (`NamedKey::ContextMenu`) and Shift+F10 onto this one logical key.
  A key event carries no layout frame, so the anchor is `Node`: the
  controller resolves the opener's laid-out bounds on the next sync and
  opens under its bottom-left corner.
- **Primary press** on the target requests focus so the Menu key has a
  target; the event still bubbles to the wrapped content.
- An **empty** menu refuses to open (the M11 no-munge rule): there is
  nothing to summon and no empty popup is mounted.

### The positioning clamp

The position is `anchor.clamp(0, viewport - popup_size)` per axis, where the
popup size is the fixed width and one row per entry plus padding. The raw
request is kept beside the clamped position (the M27 data rule: the ask and
the landing are both readable). A viewport smaller than the popup pins it at
the origin. Declaring a new viewport re-clamps the live anchor.

The layout vocabulary has no absolute positioning, so the clamped position is
expressed as the popup's **layout margin**: `margin` is the uniform base
(top = y) and `margin_start` overrides the inline-start edge (left = x in
LTR). The app mounts the popup in a viewport-origin layer; the popup paints
and hit-tests where the flow puts it. This is the honest limit of a flow
layout, documented rather than simulated with a second coordinate system.

### The focus contract

- On open, the controller mounts the popup and requests focus for it. The
  popup (`Role::Menu`) holds the keyboard walk; its rows
  (`Role::MenuItem`) are never a second focus stop (the menu tier's
  container rule). The a11y tree therefore exposes `menu` with focus on it
  and `menuitem` children beside it.
- Up/Down move the active entry, skipping unavailable ones and clamping at
  the ends; Home/End land the edges; Enter and Space activate (running the
  handler and closing); Escape and the Menu key close.
- On close, the controller moves focus off the popup **before** unmounting
  it (pass 3 cannot merge masks onto a dead focus holder), removes the
  subtree, and requests focus for the opener. Focus is restored, never
  merely dropped.

### The native tradeoff

`alacer-platform`'s `native_menu` module (macOS, `native-menu` feature) gains
`NativeContextMenu::build(&MenuModel)`: the same ids, labels, availability
and accelerators as the system menubar, flattened into one `muda` popup with
separators between submenus. The model half is safe and headless.

*Showing* it is `muda::ContextMenu::show_context_menu_for_nsview`, which is
`unsafe` (it takes a raw `NSView` pointer). This workspace denies unsafe code,
so the crate builds the menu and the app's platform loop owns the unsafe
presentation. The tradeoff: the native route buys OS-native rendering and
placement (and follows the system's own dismissal behavior) at the price of
an unsafe call outside the framework's contract, no headless test, and no
keyboard walk the framework owns. The in-app popup is the verifiable route;
the native one is the optional one.

## Consequences

- One declaration spans the opener, the popup, its rows and the keyboard:
  adding an entry is one `ContextMenuEntry`, and the pointer, the Menu key,
  the AT and the focus restore all read it.
- The exit suite pins the pointer anchor, the node anchor, the arrow/Enter
  walk, the Escape restore, the clamp as arithmetic and as a layout fact, and
  the a11y words while open and their absence after close.
- The `Key::ContextMenu` variant is the one vocabulary addition; the
  platform maps both physical gestures onto it, and the recording/wire names
  round-trip it (`context_menu`).
- **Not done here.** No submenus inside the popup; no type-ahead; no
  multi-level positioning (the clamp is the viewport, not an ancestor's
  clip); no AT `ShowContextMenu` action (the platform boundary still drops
  it as `UnknownAction` until a core vocabulary owns it); no native
  presentation (the unsafe leg).
- **Human verify `[H]`.** The native popup leg is **UNVERIFIED**: no test
  shows a `muda` context menu. The ask: on macOS with `native-menu`, call
  `show_context_menu_for_nsview` from the platform loop, open it on a right
  click, choose an item, and confirm the printed action id matches the id
  the in-app entry logs.
