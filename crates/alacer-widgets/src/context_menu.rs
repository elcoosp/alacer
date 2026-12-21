//! The context-menu tier (M265, ADR-0248): the menu a right-click or the
//! Menu key summons at the pointer or the node, and the popup it opens.
//!
//! "The menu belongs to this thing" was a vocabulary hole: an app wiring a
//! context menu reached for a [`crate::Menu`] it mounted itself with no
//! opener, or for a [`crate::Dialog`] wearing the wrong transient (a dialog
//! is a modal window the walk bounds itself into; a context menu is a
//! transient list an anchor summons). The tier is three widgets and one
//! shared handle:
//!
//! - [`ContextMenuHandle`] is the declaration: the entries, the open state,
//!   the requested anchor, the clamped position, and the active entry. The
//!   app owns it; every widget reads it.
//! - [`ContextMenuTarget`] is the opener: it wraps the content the menu
//!   belongs to and answers the two opening gestures (the secondary button
//!   at the pointer, the Menu key at the node).
//! - [`ContextMenuPopup`] is the summoned list (`Role::Menu`) and
//!   [`ContextMenuItem`] its rows (`Role::MenuItem`).
//! - [`ContextMenuController`] is the app-level wiring the framework's
//!   retained tree needs: the popup is mounted exactly while the handle is
//!   open (the reconciler's own shape, the menu tier's presence rule,
//!   ADR-0141) and keyboard focus moves into it on open and back to the
//!   opener on close.
//!
//! The popup's position is the clamped anchor. The layout vocabulary has no
//! absolute positioning, so the popup expresses the position as its layout
//! margin inside the layer the app mounts it in: a viewport-sized layer
//! whose content box starts at the window origin. That is the documented
//! placement contract, and the honest limit of the framework's flow layout.

use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;

use alacer_core::arena::NodeId;
use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState, MouseButton, PointerEvent};
use alacer_core::geom::{Point, Size};
use alacer_core::passes::{FocusMove, PassPipeline};
use alacer_core::scene::PaintCtx;
use alacer_core::style::{CrossAxisAlignment, MeasureSpec, Style};
use alacer_core::widget::{EventResponse, LabelSource, Role, Widget};

/// The popup's fixed width, in logical pixels.
const POPUP_WIDTH: f32 = 220.0;
/// One row's height, in logical pixels.
const ROW_HEIGHT: f32 = 28.0;
/// The popup's uniform padding, in logical pixels.
const POPUP_PADDING: f32 = 6.0;

/// One command a context menu offers: the label the AT reads, the
/// availability the row carries, and the handler activation runs.
pub struct ContextMenuEntry {
    label: String,
    enabled: bool,
    on_select: Option<Rc<dyn Fn()>>,
}

impl ContextMenuEntry {
    /// An enabled entry labeled `label`.
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            enabled: true,
            on_select: None,
        }
    }

    /// Initial availability (M22, ADR-0028): an unavailable entry paints
    /// muted and refuses activation.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Installs the activation handler.
    #[must_use]
    pub fn on_select(mut self, handler: impl Fn() + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    /// The entry's label.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Whether the entry is available.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Replaces the availability; answers whether the flag moved (the M21
    /// idle-frame property).
    pub const fn set_enabled(&mut self, enabled: bool) -> bool {
        if self.enabled == enabled {
            return false;
        }
        self.enabled = enabled;
        true
    }
}

impl std::fmt::Debug for ContextMenuEntry {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ContextMenuEntry")
            .field("label", &self.label)
            .field("enabled", &self.enabled)
            .field("has_handler", &self.on_select.is_some())
            .finish()
    }
}

/// What an opening request anchors to: the pointer, or the node that
/// answered the Menu key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ContextMenuAnchor {
    /// The pointer position, in window coordinates.
    Point(Point),
    /// The opener node: the controller resolves its laid-out bounds on the
    /// next sync (a key event carries no frame).
    Node,
}

struct ContextMenuState {
    entries: Vec<ContextMenuEntry>,
    open: bool,
    anchor: ContextMenuAnchor,
    /// The unclamped anchor point (the pointer, or the resolved node).
    requested: Point,
    /// The clamped position the popup lays out at.
    position: Point,
    /// The viewport the position clamps into.
    viewport: Size,
    /// The keyboard's stand, an index into `entries`.
    active: Option<usize>,
    /// Where focus returns when the popup closes.
    restore: Option<NodeId>,
    /// Wakes the app when the state moved (the patch channel's door).
    on_change: Option<Rc<dyn Fn()>>,
}

/// The shared context-menu declaration (M265, ADR-0248): the entries, the
/// open state and the clamped anchor, cloned into the opener, the popup and
/// its rows so every node reads one state.
///
/// # Examples
///
/// ```rust
/// use alacer_core::geom::Size;
/// use alacer_widgets::{ContextMenuEntry, ContextMenuHandle};
///
/// let handle = ContextMenuHandle::new([
///     ContextMenuEntry::new("Cut"),
///     ContextMenuEntry::new("Copy"),
/// ]);
/// handle.set_viewport(Size::new(640.0, 480.0));
/// assert!(handle.open_at(alacer_core::geom::Point::new(12.0, 20.0)));
/// assert_eq!(handle.active_label().as_deref(), Some("Cut"));
/// ```
#[derive(Clone)]
pub struct ContextMenuHandle(Rc<RefCell<ContextMenuState>>);

impl ContextMenuHandle {
    /// A declaration holding `entries`, closed.
    #[must_use]
    pub fn new<I>(entries: I) -> Self
    where
        I: IntoIterator<Item = ContextMenuEntry>,
    {
        let entries: Vec<ContextMenuEntry> = entries.into_iter().collect();
        let active = entries.iter().position(ContextMenuEntry::is_enabled);
        Self(Rc::new(RefCell::new(ContextMenuState {
            entries,
            open: false,
            anchor: ContextMenuAnchor::Point(Point::zero()),
            requested: Point::zero(),
            position: Point::zero(),
            viewport: Size::new(0.0, 0.0),
            active,
            restore: None,
            on_change: None,
        })))
    }

    /// Shared access to the state.
    fn borrow(&self) -> Ref<'_, ContextMenuState> {
        self.0.borrow()
    }

    /// Exclusive access to the state.
    fn borrow_mut(&self) -> RefMut<'_, ContextMenuState> {
        self.0.borrow_mut()
    }

    /// Installs the wake callback (the patch channel's `fire`): called on
    /// every open, close, move and activation so the app can mount, unmount
    /// or refocus before the next frame.
    pub fn on_change(&self, callback: impl Fn() + 'static) {
        self.borrow_mut().on_change = Some(Rc::new(callback));
    }

    /// Runs the installed wake callback, if any.
    fn notify(&self) {
        let callback = self.borrow().on_change.clone();
        if let Some(callback) = callback {
            callback();
        }
    }

    /// The declared entries.
    #[must_use]
    pub fn entries(&self) -> Vec<ContextMenuEntry> {
        self.borrow()
            .entries
            .iter()
            .map(|entry| ContextMenuEntry {
                label: entry.label.clone(),
                enabled: entry.enabled,
                on_select: entry.on_select.clone(),
            })
            .collect()
    }

    /// How many entries the menu holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.borrow().entries.len()
    }

    /// Whether the menu holds no entries.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.borrow().entries.is_empty()
    }

    /// Entry `index`'s label, the honest absence when out of range.
    #[must_use]
    pub fn label_of(&self, index: usize) -> Option<String> {
        self.borrow()
            .entries
            .get(index)
            .map(|entry| entry.label.clone())
    }

    /// Entry `index`'s availability, the honest absence when out of range.
    #[must_use]
    pub fn enabled_of(&self, index: usize) -> Option<bool> {
        self.borrow()
            .entries
            .get(index)
            .map(ContextMenuEntry::is_enabled)
    }

    /// Replaces the entries; the active stand follows to the first
    /// available entry when the old one no longer exists. Answers whether
    /// anything moved.
    pub fn set_entries<I>(&self, entries: I) -> bool
    where
        I: IntoIterator<Item = ContextMenuEntry>,
    {
        let entries: Vec<ContextMenuEntry> = entries.into_iter().collect();
        let mut state = self.borrow_mut();
        let same = state.entries.len() == entries.len()
            && state.entries.iter().zip(&entries).all(|(old, new)| {
                let same_handler = match (&old.on_select, &new.on_select) {
                    (None, None) => true,
                    (Some(old), Some(new)) => Rc::ptr_eq(old, new),
                    _ => false,
                };
                old.label == new.label && old.enabled == new.enabled && same_handler
            });
        if same {
            return false;
        }
        state.entries = entries;
        if state
            .active
            .is_none_or(|index| index >= state.entries.len() || !state.entries[index].enabled)
        {
            state.active = state.entries.iter().position(ContextMenuEntry::is_enabled);
        }
        true
    }

    /// The viewport the popup clamps into (the app's window, in logical
    /// pixels). Zero until the app declares it.
    #[must_use]
    pub fn viewport(&self) -> Size {
        self.borrow().viewport
    }

    /// Declares the clamp bound and re-clamps the current anchor.
    pub fn set_viewport(&self, viewport: Size) {
        let mut state = self.borrow_mut();
        state.viewport = viewport;
        state.position = clamp(
            state.requested,
            state.viewport,
            popup_size(state.entries.len()),
        );
    }

    /// The estimated popup size: a fixed width, one row per entry, padding.
    #[must_use]
    pub fn popup_size(&self) -> Size {
        popup_size(self.len())
    }

    /// Whether the popup is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.borrow().open
    }

    /// What the current open request anchors to.
    #[must_use]
    pub fn anchor(&self) -> ContextMenuAnchor {
        self.borrow().anchor
    }

    /// The unclamped anchor point.
    #[must_use]
    pub fn requested_position(&self) -> Point {
        self.borrow().requested
    }

    /// The clamped position the popup lays out at.
    #[must_use]
    pub fn position(&self) -> Point {
        self.borrow().position
    }

    /// Opens at `point` (window coordinates), clamped into the viewport.
    /// Answers whether the popup opened (an empty menu refuses honestly).
    #[must_use]
    pub fn open_at(&self, point: Point) -> bool {
        let mut state = self.borrow_mut();
        if state.entries.is_empty() {
            return false;
        }
        state.anchor = ContextMenuAnchor::Point(point);
        state.requested = point;
        state.position = clamp(point, state.viewport, popup_size(state.entries.len()));
        state.active = state.entries.iter().position(ContextMenuEntry::is_enabled);
        state.open = true;
        drop(state);
        self.notify();
        true
    }

    /// Opens anchored to the opener node: the controller resolves its
    /// bounds on the next sync. Answers whether the popup opened.
    #[must_use]
    pub fn open_at_node(&self) -> bool {
        let mut state = self.borrow_mut();
        if state.entries.is_empty() {
            return false;
        }
        state.anchor = ContextMenuAnchor::Node;
        state.open = true;
        state.active = state.entries.iter().position(ContextMenuEntry::is_enabled);
        drop(state);
        self.notify();
        true
    }

    /// Resolves a node anchor to `point`: the controller's read of the
    /// laid-out bounds, clamped into the viewport.
    pub fn resolve_node_anchor(&self, point: Point) {
        let mut state = self.borrow_mut();
        if !state.open || state.anchor != ContextMenuAnchor::Node {
            return;
        }
        state.requested = point;
        state.position = clamp(point, state.viewport, popup_size(state.entries.len()));
    }

    /// Closes the popup. Answers whether it was open.
    #[must_use]
    pub fn close(&self) -> bool {
        let was_open = {
            let mut state = self.borrow_mut();
            let was_open = state.open;
            state.open = false;
            was_open
        };
        if was_open {
            self.notify();
        }
        was_open
    }

    /// The active entry's index.
    #[must_use]
    pub fn active_index(&self) -> Option<usize> {
        self.borrow().active
    }

    /// The active entry's label.
    #[must_use]
    pub fn active_label(&self) -> Option<String> {
        let state = self.borrow();
        state
            .active
            .and_then(|index| state.entries.get(index))
            .map(|entry| entry.label.clone())
    }

    /// Moves the active stand `delta` entries, skipping unavailable ones and
    /// clamping at both ends (Home/End name the edges explicitly). From no
    /// active entry, a forward move lands first and a backward move last.
    /// Answers whether it moved.
    #[must_use]
    pub fn move_active(&self, delta: isize) -> bool {
        let mut state = self.borrow_mut();
        let available: Vec<usize> = state
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.enabled)
            .map(|(index, _)| index)
            .collect();
        if available.is_empty() {
            return false;
        }
        let position = state
            .active
            .and_then(|active| available.iter().position(|index| *index == active));
        let next = match position {
            Some(position) => {
                let last = available.len() - 1;
                available[position.saturating_add_signed(delta).min(last)]
            }
            None if delta < 0 => available[available.len() - 1],
            None => available[0],
        };
        let moved = state.active != Some(next);
        state.active = Some(next);
        moved
    }

    /// Lands the first available entry. Answers whether it moved.
    #[must_use]
    pub fn move_first(&self) -> bool {
        let mut state = self.borrow_mut();
        let first = state.entries.iter().position(ContextMenuEntry::is_enabled);
        let moved = first.is_some() && state.active != first;
        state.active = first;
        moved
    }

    /// Lands the last available entry. Answers whether it moved.
    #[must_use]
    pub fn move_last(&self) -> bool {
        let mut state = self.borrow_mut();
        let last = state.entries.iter().rposition(ContextMenuEntry::is_enabled);
        let moved = last.is_some() && state.active != last;
        state.active = last;
        moved
    }

    /// Activates the active entry (running its handler) and closes. Answers
    /// whether an available entry ran.
    #[must_use]
    pub fn activate(&self) -> bool {
        let handler = {
            let mut state = self.borrow_mut();
            let Some(index) = state.active else {
                return false;
            };
            if !state
                .entries
                .get(index)
                .is_some_and(ContextMenuEntry::is_enabled)
            {
                return false;
            }
            let handler = state.entries[index].on_select.clone();
            state.open = false;
            handler
        };
        if let Some(handler) = handler {
            handler();
        }
        self.notify();
        true
    }

    /// Declares where focus returns when the popup closes (the opener node).
    pub fn set_restore_target(&self, node: NodeId) {
        self.borrow_mut().restore = Some(node);
    }

    /// The declared focus-restore target.
    #[must_use]
    pub fn restore_target(&self) -> Option<NodeId> {
        self.borrow().restore
    }
}

/// The estimated popup size for `rows` entries.
fn popup_size(rows: usize) -> Size {
    Size::new(
        POPUP_WIDTH,
        POPUP_PADDING.mul_add(2.0, alacer_core::num::usize_to_f32(rows) * ROW_HEIGHT),
    )
}

/// Clamps `anchor` so a `size` popup stays inside `viewport`.
fn clamp(anchor: Point, viewport: Size, size: Size) -> Point {
    Point::new(
        anchor.x.clamp(0.0, (viewport.width - size.width).max(0.0)),
        anchor
            .y
            .clamp(0.0, (viewport.height - size.height).max(0.0)),
    )
}

/// The opener a context menu belongs to (M265, ADR-0248): a focusable
/// container around the content, answering the two opening gestures.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::{ContextMenuEntry, ContextMenuHandle, ContextMenuTarget};
///
/// let handle = ContextMenuHandle::new([ContextMenuEntry::new("Copy")]);
/// let target = ContextMenuTarget::new(handle).name("Editor");
/// assert_eq!(target.role(), Role::Container);
/// assert!(target.focusable(), "the Menu key needs a focus target");
/// ```
///
/// # Accessibility
///
/// Role `container`; the accessible name is the opener's name. It holds the
/// focus for the Menu key; the popup carries the menu words while open.
///
/// # Keyboard
///
/// The Menu key (or Shift+F10, normalized by the platform) opens the menu at
/// the node. A secondary-button press opens it at the pointer.
pub struct ContextMenuTarget {
    handle: ContextMenuHandle,
    name: String,
    style: Style,
    focused: bool,
}

impl ContextMenuTarget {
    /// An opener named "Context menu target" for `handle`.
    #[must_use]
    pub fn new(handle: ContextMenuHandle) -> Self {
        Self {
            handle,
            name: "Context menu target".to_string(),
            style: Style::column(),
            focused: false,
        }
    }

    /// Replaces the opener's accessible name.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Gap between the wrapped content's children.
    #[must_use]
    pub fn gap(mut self, gap: f32) -> Self {
        self.style.gap = gap;
        self
    }

    /// Uniform padding.
    #[must_use]
    pub fn padding(mut self, padding: f32) -> Self {
        self.style.padding = padding;
        self
    }

    /// Fixed width.
    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.style.size.width = Some(width);
        self
    }

    /// Fixed height.
    #[must_use]
    pub fn height(mut self, height: f32) -> Self {
        self.style.size.height = Some(height);
        self
    }

    /// The shared declaration.
    #[must_use]
    pub fn handle(&self) -> ContextMenuHandle {
        self.handle.clone()
    }

    /// Boxes the widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for ContextMenuTarget {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Container
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn style(&self) -> Style {
        self.style.clone()
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        if self.focused {
            let size = (ctx.size().width, ctx.size().height);
            crate::paint_focus_ring(
                ctx,
                size,
                crate::theme::Radius::CANON.sm,
                ctx.palette().accent,
            );
        }
    }

    fn focusable(&self) -> bool {
        true
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    fn on_pointer_event(&mut self, ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        match event {
            PointerEvent::Down {
                position,
                button: MouseButton::Right,
                ..
            } => {
                if self.handle.open_at(*position) {
                    ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::A11Y));
                }
                EventResponse::Handled
            }
            PointerEvent::Up {
                button: MouseButton::Right,
                ..
            } => EventResponse::Handled,
            // A primary press focuses the opener so the Menu key has a
            // target; the event still bubbles to the wrapped content.
            PointerEvent::Down {
                button: MouseButton::Left,
                ..
            } => {
                ctx.request(alacer_core::Change::FOCUS);
                EventResponse::Ignored
            }
            _ => EventResponse::Ignored,
        }
    }

    fn on_key_event(&mut self, ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        if event.state != KeyState::Pressed || event.key != Key::ContextMenu {
            return EventResponse::Ignored;
        }
        if self.handle.open_at_node() {
            ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::A11Y));
        }
        EventResponse::Handled
    }
}

/// The summoned context menu (M265, ADR-0248): the named list the entries
/// read as members of, holding the keyboard while it is open.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::{ContextMenuEntry, ContextMenuHandle, ContextMenuPopup};
///
/// let handle = ContextMenuHandle::new([ContextMenuEntry::new("Paste")]);
/// let popup = ContextMenuPopup::new(handle);
/// assert_eq!(popup.role(), Role::Menu);
/// assert_eq!(popup.label().resolve(), "Context menu");
/// ```
///
/// # Accessibility
///
/// Role `menu`; the accessible name is the popup's name. It carries the
/// entry count as its set span; its `menuitem` children carry the labels and
/// availability, and keyboard focus sits on the menu while it is open.
///
/// # Keyboard
///
/// Up/Down move the active entry (wrapping), Home/End land the edges, Enter
/// and Space activate, Escape and the Menu key close.
pub struct ContextMenuPopup {
    handle: ContextMenuHandle,
    name: String,
    style: Style,
    focused: bool,
}

impl ContextMenuPopup {
    /// A popup named "Context menu" reading `handle`.
    #[must_use]
    pub fn new(handle: ContextMenuHandle) -> Self {
        Self {
            handle,
            name: "Context menu".to_string(),
            style: Style::column(),
            focused: false,
        }
    }

    /// Replaces the popup's accessible name.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// The shared declaration.
    #[must_use]
    pub fn handle(&self) -> ContextMenuHandle {
        self.handle.clone()
    }

    /// Boxes the widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for ContextMenuPopup {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Menu
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn style(&self) -> Style {
        let position = self.handle.position();
        Style {
            padding: POPUP_PADDING,
            align: CrossAxisAlignment::Start,
            // The placement contract (ADR-0248): no absolute positioning
            // exists, so the clamped anchor is the popup's layout margin
            // inside a viewport-origin layer. `margin` is the uniform base
            // (top = y) and `margin_start` overrides the inline-start edge
            // (left = x in LTR).
            margin: position.y,
            margin_start: Some(position.x),
            ..self.style.clone()
        }
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Fixed(self.handle.popup_size()))
    }

    fn size_of_set(&self) -> Option<usize> {
        Some(self.handle.len())
    }

    fn focusable(&self) -> bool {
        true
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    fn on_key_event(&mut self, ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        if event.state != KeyState::Pressed {
            return EventResponse::Ignored;
        }
        let changed = match event.key {
            Key::ArrowDown => self.handle.move_active(1),
            Key::ArrowUp => self.handle.move_active(-1),
            Key::Home => self.handle.move_first(),
            Key::End => self.handle.move_last(),
            Key::Enter | Key::Space => self.handle.activate(),
            Key::Escape | Key::ContextMenu => self.handle.close(),
            _ => return EventResponse::Ignored,
        };
        if changed {
            ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::A11Y));
        }
        EventResponse::Handled
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        let size = (ctx.size().width, ctx.size().height);
        let palette = ctx.palette();
        crate::paint_background(
            ctx,
            size,
            palette.panel,
            crate::theme::Radius::CANON.md,
            (palette.border, 1.0),
        );
        if self.focused {
            crate::paint_focus_ring(ctx, size, crate::theme::Radius::CANON.md, palette.accent);
        }
    }
}

/// One row of the summoned menu (M265, ADR-0248): the entry's label and
/// availability beside its active stand.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::{ContextMenuEntry, ContextMenuItem, ContextMenuHandle};
///
/// let handle = ContextMenuHandle::new([ContextMenuEntry::new("Undo")]);
/// let item = ContextMenuItem::new(handle, 0);
/// assert_eq!(item.role(), Role::MenuItem);
/// assert_eq!(item.label().resolve(), "Undo");
/// ```
///
/// # Accessibility
///
/// Role `menu_item`; the accessible name is the entry's label. It carries
/// its availability and its zero-based place in the set. It holds no focus:
/// the popup owns the keyboard walk.
///
/// # Keyboard
///
/// None: the popup's keys move the active entry.
pub struct ContextMenuItem {
    handle: ContextMenuHandle,
    index: usize,
}

impl ContextMenuItem {
    /// The row for entry `index`, reading `handle`.
    #[must_use]
    pub fn new(handle: ContextMenuHandle, index: usize) -> Self {
        Self { handle, index }
    }

    /// The entry's index.
    #[must_use]
    pub const fn index(&self) -> usize {
        self.index
    }

    /// Whether this row is the keyboard's active stand.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.handle.active_index() == Some(self.index)
    }

    /// Boxes the widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for ContextMenuItem {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::MenuItem
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.handle.label_of(self.index).unwrap_or_default())
    }

    fn enabled(&self) -> bool {
        self.handle.enabled_of(self.index).unwrap_or(false)
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Fixed(Size::new(
            POPUP_WIDTH - POPUP_PADDING * 2.0,
            ROW_HEIGHT,
        )))
    }

    fn position_in_set(&self) -> Option<usize> {
        Some(self.index)
    }

    /// The popup owns the keyboard walk: a row is a word the AT reads, never
    /// a second focus stop (the menu tier's container rule, ADR-0141).
    fn focusable(&self) -> bool {
        false
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        let size = (ctx.size().width, ctx.size().height);
        let palette = ctx.palette();
        let active = self.is_active();
        let available = self.enabled();
        let background = if active {
            palette.accent
        } else {
            alacer_core::color::Color::TRANSPARENT
        };
        crate::paint_background(
            ctx,
            size,
            background,
            crate::theme::Radius::CANON.sm,
            (alacer_core::color::Color::TRANSPARENT, 0.0),
        );
        let color = if !available {
            palette.text_muted
        } else if active {
            palette.on_accent
        } else {
            palette.text
        };
        let label = self.handle.label_of(self.index).unwrap_or_default();
        alacer_core::text_seam::with_seam(|seam| {
            let layout = seam.layout_glyphs(
                &label,
                crate::theme::Typography::CANON.body,
                Some((size.0 - 16.0).max(0.0)),
            );
            let origin = Point::new(8.0, (size.1 - layout.height).max(0.0) * 0.5);
            for glyph in &layout.glyphs {
                ctx.push_glyph(alacer_core::scene::Glyph {
                    position: Point::new(origin.x + glyph.x, origin.y + glyph.y),
                    size: glyph.size,
                    color,
                    font_id: glyph.font_id,
                    glyph_id: glyph.glyph_id,
                    clip: None,
                });
            }
        });
    }
}

/// The app-level wiring a context menu needs in a retained tree (M265,
/// ADR-0248): mounts the popup exactly while the handle is open, moves focus
/// into it on open, and restores focus to the opener on close.
///
/// The controller runs from the app's patch hook (the `PatchChannel` wake the
/// handle fires), the same place a virtualized list lands its window. It is
/// the honest division of labour: widgets cannot mount siblings or move focus
/// to another node, and the pipeline can.
///
/// # Examples
///
/// ```rust
/// use alacer_core::geom::Size;
/// use alacer_core::passes::PassPipeline;
/// use alacer_widgets::{Column, ContextMenuController, ContextMenuEntry, ContextMenuHandle, ContextMenuTarget};
///
/// # fn build(pipeline: &mut PassPipeline) {
/// let root = pipeline.mount_root(Column::new().boxed());
/// let handle = ContextMenuHandle::new([ContextMenuEntry::new("Copy")]);
/// handle.set_viewport(Size::new(640.0, 480.0));
/// let target = pipeline.add_child(root, ContextMenuTarget::new(handle.clone()).boxed());
/// let mut controller = ContextMenuController::new(handle, root, target);
/// controller.sync(pipeline);
/// # }
/// ```
pub struct ContextMenuController {
    handle: ContextMenuHandle,
    layer: NodeId,
    opener: NodeId,
    popup: Option<NodeId>,
}

impl ContextMenuController {
    /// A controller that mounts `handle`'s popup into `layer` and restores
    /// focus to `opener`.
    #[must_use]
    pub fn new(handle: ContextMenuHandle, layer: NodeId, opener: NodeId) -> Self {
        handle.set_restore_target(opener);
        Self {
            handle,
            layer,
            opener,
            popup: None,
        }
    }

    /// The shared declaration.
    #[must_use]
    pub fn handle(&self) -> ContextMenuHandle {
        self.handle.clone()
    }

    /// The mounted popup's node, when it is up.
    #[must_use]
    pub const fn popup_node(&self) -> Option<NodeId> {
        self.popup
    }

    /// Reconciles the popup against the handle: mount and focus while open,
    /// unmount and restore focus once closed. Runs between frames (the patch
    /// hook), never during event dispatch.
    pub fn sync(&mut self, pipeline: &mut PassPipeline) {
        if self.handle.is_open() {
            if self.handle.anchor() == ContextMenuAnchor::Node
                && let Some(bounds) = pipeline.arena().bounds(self.opener)
            {
                // The node anchor: the menu opens under the opener's
                // bottom-left corner, then clamps.
                self.handle.resolve_node_anchor(Point::new(
                    bounds.origin.x,
                    bounds.origin.y + bounds.size.height,
                ));
            }
            if self.popup.is_none() {
                let popup = pipeline.add_child(
                    self.layer,
                    ContextMenuPopup::new(self.handle.clone()).boxed(),
                );
                for index in 0..self.handle.len() {
                    let _ = pipeline.add_child(
                        popup,
                        ContextMenuItem::new(self.handle.clone(), index).boxed(),
                    );
                }
                self.popup = Some(popup);
            }
            if let Some(popup) = self.popup
                && pipeline.focus() != Some(popup)
            {
                pipeline.request_focus(popup);
            }
        } else if let Some(popup) = self.popup.take() {
            // Move focus off the popup before it dies: pass 3 cannot merge
            // masks onto a removed focus holder. The walk lands the opener
            // (the next live candidate), then the restore request pins it.
            if pipeline.focus() == Some(popup) {
                let _ = pipeline.focus_move(FocusMove::Next);
            }
            pipeline.arena_mut().remove_subtree(popup);
            if pipeline.arena().is_live(self.opener) {
                pipeline.request_focus(self.opener);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ContextMenuEntry, ContextMenuHandle, clamp, popup_size};
    use alacer_core::geom::{Point, Size};

    #[test]
    fn the_clamp_pins_each_edge() {
        let viewport = Size::new(640.0, 480.0);
        let popup = popup_size(2);
        assert_eq!(
            clamp(Point::new(10.0, 20.0), viewport, popup),
            Point::new(10.0, 20.0),
            "an anchor with room stays put"
        );
        assert_eq!(
            clamp(Point::new(630.0, 470.0), viewport, popup),
            Point::new(640.0 - popup.width, 480.0 - popup.height),
            "an anchor past the edge pins the popup inside"
        );
        assert_eq!(
            clamp(Point::new(-5.0, -5.0), viewport, popup),
            Point::zero(),
            "an anchor before the origin pins at the origin"
        );
        assert_eq!(
            clamp(Point::new(10.0, 10.0), Size::new(10.0, 10.0), popup),
            Point::zero(),
            "a viewport smaller than the popup pins at the origin"
        );
    }

    #[test]
    fn the_active_stand_skips_unavailable_entries_and_clamps() {
        let handle = ContextMenuHandle::new([
            ContextMenuEntry::new("One"),
            ContextMenuEntry::new("Two").enabled(false),
            ContextMenuEntry::new("Three"),
        ]);
        assert_eq!(handle.active_index(), Some(0));
        assert!(handle.move_active(1), "skips the unavailable row to Three");
        assert_eq!(handle.active_index(), Some(2));
        assert!(
            !handle.move_active(1),
            "the forward edge clamps on the last available row"
        );
        assert_eq!(handle.active_index(), Some(2));
        assert!(handle.move_active(-1), "the backward move leaves the edge");
        assert_eq!(handle.active_index(), Some(0));
        assert!(!handle.move_active(-1), "the backward edge clamps");
        assert!(handle.move_last());
        assert_eq!(handle.active_index(), Some(2));
        assert!(handle.move_first());
        assert_eq!(handle.active_index(), Some(0));
    }

    #[test]
    fn an_empty_menu_refuses_to_open() {
        let handle = ContextMenuHandle::new(Vec::new());
        assert!(handle.is_empty());
        assert!(!handle.open_at(Point::new(1.0, 2.0)));
        assert!(!handle.is_open(), "an empty menu is never up");
    }

    #[test]
    fn the_viewport_reclamps_the_open_anchor() {
        let handle = ContextMenuHandle::new([ContextMenuEntry::new("Copy")]);
        handle.set_viewport(Size::new(640.0, 480.0));
        assert!(handle.open_at(Point::new(620.0, 460.0)));
        let clamped = handle.position();
        handle.set_viewport(Size::new(100.0, 100.0));
        assert!(
            handle.position().x <= clamped.x && handle.position().y <= clamped.y,
            "a smaller viewport can only pull the popup inward"
        );
    }
}
