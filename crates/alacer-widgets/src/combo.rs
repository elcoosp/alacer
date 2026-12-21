//! The combo-box tier (M266, ADR-0228): a control that opens a popup and
//! carries one chosen value, the popup it opens, and the choices inside it.
//!
//! "Picks one of a list" was a vocabulary hole: an app wiring a picker
//! reached for a [`crate::Button`] wearing a label (a button *fires an
//! action*; a combo box *holds a choice*, and the popup is where the
//! choice is made), for a [`crate::TextInput`] with no set to pick from,
//! or for a bare [`crate::List`] that scrolls but chooses nothing.
//! [`Role::ComboBox`], [`Role::ListBox`] and [`Role::Option`] carry the
//! words the AT announces — the member-and-container shape (ADR-0128)
//! grown to the popup tier: the opener, the popup, the choice.
//!
//! The three widgets share one [`ComboHandle`] (the [`crate::List`]
//! handle precedent, M50): the control owns the open state, the active
//! option and the pick; the popup and its options read the same state, so
//! the tree and the keyboard can never disagree about which option stands
//! where. The popup is present exactly while the app mounts it (the
//! reconciler's own shape, the menu tier's presence rule, ADR-0141) — the
//! control never guesses at a second `visible` flag.
//!
//! The active option is the keyboard's stand, not the AT's: the model has
//! no `aria-activedescendant` word (the frozen extension contract, M188,
//! ADR-0193), so the focus stays on the combo box and the active option is
//! exposed through [`ComboHandle::active_index`] for the app and the
//! tests. The pick and the place are the tree's words (the M108 selected
//! property, the M119 position in set).

use alacer_core::color::Color;
use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState, PointerEvent};
use alacer_core::geom::Point;
use alacer_core::scene::PaintCtx;
use alacer_core::style::{MeasureSpec, Style, TextSpec};
use alacer_core::widget::{
    A11yAction, A11yActions, EventResponse, HasPopupKind, LabelSource, Role, Widget,
};
use std::sync::{Arc, Mutex, MutexGuard};

/// Where a keyboard move aims when the control has no active option yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    /// The first visible option (Down from nothing).
    Start,
    /// The last visible option (Up from nothing).
    End,
}

/// The shared popup state: the option texts, the subset the popup shows,
/// the active option, the pick, and the open flag.
#[derive(Debug, Default)]
struct ComboState {
    options: Vec<String>,
    /// Indices into `options` the popup shows, in option order. For a
    /// combo box this is every option; an auto-complete narrows it as the
    /// user types.
    visible: Vec<usize>,
    /// The option the keyboard stands on (ARIA's active descendant,
    /// carried on the control).
    active: Option<usize>,
    /// The picked option.
    selected: Option<usize>,
    expanded: bool,
    /// The accumulated printable prefix (type-ahead).
    type_ahead: String,
    /// The text the visible set was filtered by (the auto-complete field's
    /// value, lowercased).
    query: String,
}

/// The shared handle between a combo control and its popup (the
/// [`crate::ListHandle`] precedent, M50): clone it into the [`ListBox`] and
/// its [`OptionItem`]s so every node reads one state.
#[derive(Debug, Clone)]
pub struct ComboHandle(Arc<Mutex<ComboState>>);

impl ComboHandle {
    pub(crate) fn new(options: Vec<String>) -> Self {
        let visible = (0..options.len()).collect();
        Self(Arc::new(Mutex::new(ComboState {
            options,
            visible,
            ..ComboState::default()
        })))
    }

    /// Locks the shared state; a poisoned lock recovers the inner state
    /// rather than propagating the poison (a widget panicked mid-write,
    /// the state is still the last honest write).
    fn lock(&self) -> MutexGuard<'_, ComboState> {
        match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// The option texts, in order.
    #[must_use]
    pub fn options(&self) -> Vec<String> {
        self.lock().options.clone()
    }

    /// The picked option's index.
    #[must_use]
    pub fn selected_index(&self) -> Option<usize> {
        self.lock().selected
    }

    /// The picked option's text.
    #[must_use]
    pub fn selected_value(&self) -> Option<String> {
        let state = self.lock();
        state.selected.and_then(|i| state.options.get(i).cloned())
    }

    /// The option the keyboard stands on (the active descendant).
    #[must_use]
    pub fn active_index(&self) -> Option<usize> {
        self.lock().active
    }

    /// The active option's text.
    #[must_use]
    pub fn active_value(&self) -> Option<String> {
        let state = self.lock();
        state.active.and_then(|i| state.options.get(i).cloned())
    }

    /// Whether the popup is open.
    #[must_use]
    pub fn is_expanded(&self) -> bool {
        self.lock().expanded
    }

    /// The indices the popup shows, in option order.
    #[must_use]
    pub fn visible_indices(&self) -> Vec<usize> {
        self.lock().visible.clone()
    }

    /// How many options the popup shows.
    #[must_use]
    pub fn visible_len(&self) -> usize {
        self.lock().visible.len()
    }

    /// The option's zero-based place among the visible options.
    #[must_use]
    pub fn position_of(&self, index: usize) -> Option<usize> {
        self.lock().visible.iter().position(|i| *i == index)
    }

    /// The option's text.
    #[must_use]
    pub fn label_of(&self, index: usize) -> Option<String> {
        self.lock().options.get(index).cloned()
    }

    /// The text the visible set was filtered by.
    #[must_use]
    pub fn query(&self) -> String {
        self.lock().query.clone()
    }

    /// Replaces the option set; the visible set follows and the pick is
    /// dropped when it no longer names an option. Answers whether
    /// anything moved.
    pub(crate) fn set_options(&self, options: Vec<String>) -> bool {
        let mut state = self.lock();
        if state.options == options {
            return false;
        }
        state.options = options;
        state.visible = (0..state.options.len()).collect();
        if state.selected.is_some_and(|i| i >= state.options.len()) {
            state.selected = None;
        }
        if state.active.is_some_and(|i| i >= state.options.len()) {
            state.active = None;
        }
        true
    }

    /// Opens the popup and lands the active option (the pick when there is
    /// one, else the first visible option). Answers whether anything
    /// moved.
    pub(crate) fn open(&self) -> bool {
        self.open_at(Edge::Start)
    }

    /// Opens the popup and lands on the edge named.
    pub(crate) fn open_at(&self, edge: Edge) -> bool {
        let mut state = self.lock();
        if state.visible.is_empty() {
            return false;
        }
        let landing = match edge {
            Edge::Start => state.visible.first().copied(),
            Edge::End => state.visible.last().copied(),
        };
        let active = state
            .selected
            .filter(|i| state.visible.contains(i))
            .or(landing);
        let changed = !state.expanded || state.active != active;
        state.expanded = true;
        state.active = active;
        changed
    }

    /// Closes the popup; the active option returns to the pick. Answers
    /// whether anything moved.
    pub(crate) fn close(&self) -> bool {
        let mut state = self.lock();
        let changed = state.expanded;
        state.expanded = false;
        state.active = state.selected;
        state.type_ahead.clear();
        changed
    }

    /// Moves the active option one place through the visible set,
    /// clamped at the ends (Home/End name the edges explicitly). From no
    /// active option, a forward move lands first and a backward move
    /// lands last. Answers whether anything moved.
    pub(crate) fn move_active(&self, delta: isize) -> bool {
        let mut state = self.lock();
        if state.visible.is_empty() {
            return false;
        }
        let current = state
            .active
            .and_then(|i| state.visible.iter().position(|v| *v == i));
        let next = match current {
            Some(position) => {
                let last = state.visible.len().saturating_sub(1);
                position.saturating_add_signed(delta).min(last)
            }
            None if delta < 0 => state.visible.len().saturating_sub(1),
            None => 0,
        };
        let active = state.visible.get(next).copied();
        let changed = state.active != active;
        state.active = active;
        state.expanded = true;
        changed
    }

    /// Lands the active option on an edge of the visible set. Answers
    /// whether anything moved.
    pub(crate) fn move_to(&self, edge: Edge) -> bool {
        let mut state = self.lock();
        let active = match edge {
            Edge::Start => state.visible.first().copied(),
            Edge::End => state.visible.last().copied(),
        };
        let changed = state.active != active;
        state.active = active;
        changed
    }

    /// Picks the active option and closes. Answers whether anything
    /// moved.
    pub(crate) fn commit(&self) -> bool {
        let mut state = self.lock();
        let Some(active) = state.active else {
            return false;
        };
        let changed = state.selected != Some(active) || state.expanded;
        state.selected = Some(active);
        state.expanded = false;
        state.type_ahead.clear();
        changed
    }

    /// Picks the active option, closes, and answers its text (the typed
    /// field's commit door: the text lands in the field and the query
    /// follows it without re-opening the popup).
    pub(crate) fn commit_text(&self) -> Option<String> {
        let mut state = self.lock();
        let active = state.active?;
        let text = state.options.get(active)?.clone();
        state.selected = Some(active);
        state.expanded = false;
        state.query = text.to_lowercase();
        Some(text)
    }

    /// Picks `index` outright (the pointer's door on an option) and
    /// closes. Answers whether anything moved.
    pub(crate) fn pick(&self, index: usize) -> bool {
        let mut state = self.lock();
        if index >= state.options.len() {
            return false;
        }
        let changed = state.selected != Some(index) || state.expanded;
        state.selected = Some(index);
        state.active = Some(index);
        state.expanded = false;
        state.type_ahead.clear();
        changed
    }

    /// Extends the type-ahead prefix by `ch` and lands the first visible
    /// option whose text starts with it (falling back to `ch` alone when
    /// the longer prefix matches nothing). Answers whether the popup or
    /// the active option moved.
    pub(crate) fn type_ahead(&self, ch: char) -> bool {
        let mut state = self.lock();
        let before = (state.expanded, state.active);
        state.type_ahead.push(ch.to_ascii_lowercase());
        let mut landing = find_prefix(&state, &state.type_ahead);
        if landing.is_none() {
            let single = ch.to_ascii_lowercase().to_string();
            state.type_ahead.clone_from(&single);
            landing = find_prefix(&state, &single);
        }
        if let Some(index) = landing {
            state.active = Some(index);
            state.expanded = true;
        }
        (state.expanded, state.active) != before
    }

    /// Narrows the visible set to the options carrying `text`
    /// (case-insensitive substring), the auto-complete field's filter. The
    /// active option follows the visible set; the popup opens exactly when
    /// the query is non-empty and something matches. Answers whether the
    /// visible set or the open state moved.
    pub(crate) fn filter(&self, text: &str) -> bool {
        let mut state = self.lock();
        let query = text.to_lowercase();
        if state.query == query {
            return false;
        }
        let before = (state.visible.clone(), state.expanded, state.active);
        state.query.clone_from(&query);
        state.visible = state
            .options
            .iter()
            .enumerate()
            .filter(|(_, option)| option.to_lowercase().contains(&query))
            .map(|(index, _)| index)
            .collect();
        if state.active.is_none_or(|i| !state.visible.contains(&i)) {
            state.active = state.visible.first().copied();
        }
        state.expanded = !query.is_empty() && !state.visible.is_empty();
        (state.visible.clone(), state.expanded, state.active) != before
    }
}

/// The first visible option whose text starts with `prefix`.
fn find_prefix(state: &ComboState, prefix: &str) -> Option<usize> {
    state.visible.iter().copied().find(|index| {
        state
            .options
            .get(*index)
            .is_some_and(|option| option.to_lowercase().starts_with(prefix))
    })
}

/// A control that opens a popup and carries one chosen value (the
/// combo-box tier, M266, ADR-0228) — the button-like opener the AT reads
/// as a combo box.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::ComboBox;
///
/// let combo = ComboBox::new("Fruit").options(["Apple", "Banana"]).selected(1);
/// assert_eq!(combo.role(), Role::ComboBox);
/// assert_eq!(combo.selected_value().as_deref(), Some("Banana"));
/// assert_eq!(Widget::value(&combo).as_deref(), Some("Banana"));
/// ```
///
/// # Accessibility
///
/// Role `combo_box`; the accessible name is the control's name. It exposes
/// the chosen value, the expanded state and a `listbox` has-popup target,
/// and advertises the default press (which opens or closes the popup).
///
/// # Keyboard
///
/// Down/Up open the popup (or move the active option once open), Alt+Down
/// opens, Alt+Up closes, Home/End jump to the first/last option, Enter and
/// Space commit the active option (or open), Escape closes without
/// committing, and printable keys jump by type-ahead prefix.
pub struct ComboBox {
    name: String,
    handle: ComboHandle,
    style: Style,
    enabled: bool,
    focused: bool,
}

impl ComboBox {
    /// A combo box named `name` with no options yet.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            handle: ComboHandle::new(Vec::new()),
            style: Style::default(),
            enabled: true,
            focused: false,
        }
    }

    /// Sets the option list (the shared state the popup reads).
    #[must_use]
    pub fn options<I, S>(self, options: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let options: Vec<String> = options.into_iter().map(Into::into).collect();
        let _ = self.handle.set_options(options);
        self
    }

    /// Picks option `index` (out of range is the honest no-op).
    #[must_use]
    pub fn selected(self, index: usize) -> Self {
        let _ = self.handle.pick(index);
        self
    }

    /// Initial availability (M22, ADR-0028): an unavailable combo box holds
    /// no focus and refuses every door.
    #[must_use]
    pub const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The shared handle the popup and its options read.
    #[must_use]
    pub fn handle(&self) -> ComboHandle {
        self.handle.clone()
    }

    /// The picked option's text.
    #[must_use]
    pub fn selected_value(&self) -> Option<String> {
        self.handle.selected_value()
    }

    /// Whether the popup is open.
    #[must_use]
    pub fn is_expanded(&self) -> bool {
        self.handle.is_expanded()
    }

    /// Layout style override (view reconciliation keeps it in place).
    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Replaces the control's accessible name in place.
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// Replaces the option list in place (view reconciliation); answers
    /// whether the set moved.
    pub fn set_options<I, S>(&mut self, options: I) -> bool
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.handle
            .set_options(options.into_iter().map(Into::into).collect())
    }

    /// Picks option `index` in place; answers whether the pick moved.
    pub fn set_selected(&mut self, index: usize) -> bool {
        self.handle.pick(index)
    }

    /// Boxes the widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for ComboBox {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::ComboBox
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn style(&self) -> Style {
        Style {
            size: alacer_core::style::Size2 {
                width: Some(240.0),
                height: Some(32.0),
            },
            ..self.style.clone()
        }
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        let width = alacer_core::text_seam::with_seam(|seam| {
            seam.measure(
                &TextSpec {
                    text: self.name.clone(),
                    font_id: 0,
                    font_size: crate::theme::Typography::CANON.body,
                },
                None,
            )
        });
        Some(MeasureSpec::Fixed(alacer_core::geom::Size::new(
            width.width.max(160.0) + 48.0,
            32.0,
        )))
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        let size = (ctx.size().width, ctx.size().height);
        let palette = ctx.palette();
        let fill = if self.enabled {
            palette.panel
        } else {
            palette.border
        };
        let text_color = if self.enabled {
            palette.text
        } else {
            palette.text_muted
        };
        crate::paint_background(
            ctx,
            size,
            fill,
            crate::theme::Radius::CANON.sm,
            (palette.border, 1.0),
        );
        if self.focused && self.enabled {
            crate::paint_focus_ring(ctx, size, crate::theme::Radius::CANON.sm, palette.accent);
        }
        let value = self
            .handle
            .selected_value()
            .unwrap_or_else(|| self.name.clone());
        let font_size = crate::theme::Typography::CANON.body;
        alacer_core::text_seam::with_seam(|seam| {
            let layout = seam.layout_glyphs(&value, font_size, Some((size.0 - 28.0).max(0.0)));
            let origin = Point::new(10.0, (size.1 - layout.height).max(0.0) * 0.5);
            for glyph in &layout.glyphs {
                ctx.push_glyph(alacer_core::scene::Glyph {
                    position: Point::new(origin.x + glyph.x, origin.y + glyph.y),
                    size: glyph.size,
                    color: text_color,
                    font_id: glyph.font_id,
                    glyph_id: glyph.glyph_id,
                    clip: None,
                });
            }
        });
        // The caret: a small mark at the trailing edge, raised while the
        // popup is open (the affordance says what the next press does).
        let x = size.0 - 16.0;
        let y = size.1 * 0.5;
        let tip = if self.handle.is_expanded() { -4.0 } else { 4.0 };
        ctx.push_quad(alacer_core::scene::Quad {
            rect: alacer_core::geom::Rect::new(
                Point::new(x - 4.0, y - tip * 0.5),
                alacer_core::geom::Size::new(8.0, 8.0),
            ),
            color: text_color,
            corner_radius: 0.0,
            border_color: Color::TRANSPARENT,
            border_width: 0.0,
            clip: None,
        });
    }

    fn on_pointer_event(&mut self, ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        if !self.enabled {
            return EventResponse::Ignored;
        }
        match event {
            PointerEvent::Down { .. } => {
                ctx.request(alacer_core::Change::FOCUS);
                EventResponse::Handled
            }
            PointerEvent::Up { .. } => {
                let changed = if self.handle.is_expanded() {
                    self.handle.close()
                } else {
                    self.handle.open()
                };
                if changed {
                    ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::A11Y));
                }
                EventResponse::Handled
            }
            _ => EventResponse::Ignored,
        }
    }

    fn on_key_event(&mut self, ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        if !self.enabled {
            return EventResponse::Ignored;
        }
        if event.state != KeyState::Pressed {
            return EventResponse::Ignored;
        }
        let expanded = self.handle.is_expanded();
        let alt = event.modifiers.alt;
        let (changed, handled) = match event.key {
            Key::ArrowDown if alt => (self.handle.open(), true),
            Key::ArrowDown if expanded => (self.handle.move_active(1), true),
            Key::ArrowDown => (self.handle.open_at(Edge::Start), true),
            Key::ArrowUp if alt => (self.handle.close(), true),
            Key::ArrowUp if expanded => (self.handle.move_active(-1), true),
            Key::ArrowUp => (self.handle.open_at(Edge::End), true),
            Key::Home if expanded => (self.handle.move_to(Edge::Start), true),
            Key::End if expanded => (self.handle.move_to(Edge::End), true),
            Key::Enter | Key::Space if expanded => (self.handle.commit(), true),
            Key::Enter | Key::Space => (self.handle.open(), true),
            Key::Escape if expanded => (self.handle.close(), true),
            Key::Char(ch) => (self.handle.type_ahead(ch), true),
            _ => (false, false),
        };
        if changed {
            ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::A11Y));
        }
        if handled {
            EventResponse::Handled
        } else {
            EventResponse::Ignored
        }
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    fn value(&self) -> Option<String> {
        self.handle.selected_value()
    }

    fn enabled(&self) -> bool {
        self.enabled
    }

    fn expanded(&self) -> Option<bool> {
        Some(self.handle.is_expanded())
    }

    fn has_popup(&self) -> Option<HasPopupKind> {
        Some(HasPopupKind::Listbox)
    }

    fn a11y_actions(&self) -> A11yActions {
        if self.enabled {
            A11yActions::DEFAULT_PRESS
        } else {
            A11yActions::empty()
        }
    }

    fn on_a11y_action(&mut self, action: A11yAction) -> bool {
        if !self.enabled || action != A11yAction::DefaultPress {
            return false;
        }
        if self.handle.is_expanded() {
            self.handle.close()
        } else {
            self.handle.open()
        }
    }

    fn accepts_pointer(&self) -> bool {
        self.enabled
    }

    fn cursor_style(&self) -> alacer_core::cursor::CursorStyle {
        alacer_core::cursor::CursorStyle::Pointer
    }

    fn focusable(&self) -> bool {
        self.enabled
    }
}

/// The picker vocabulary's name for the same control: a `Select` is a
/// [`ComboBox`] whose popup is always a list (the platform's `select`
/// element shape). One type, two words, the constructors shared.
pub type Select = ComboBox;

/// The popup a combo box opens (the combo-box tier, M266, ADR-0228): the
/// named list the options read as members of.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::{ComboBox, ListBox};
///
/// let combo = ComboBox::new("Fruit").options(["Apple", "Banana"]);
/// let popup = ListBox::new("Fruit options", combo.handle());
/// assert_eq!(popup.role(), Role::ListBox);
/// assert_eq!(popup.size_of_set(), Some(2));
/// ```
///
/// # Accessibility
///
/// Role `list_box`; the accessible name is the popup's name. It carries the
/// set's span (the M119 size word) and is not multiselectable; its option
/// children carry the pick and the place.
///
/// # Keyboard
///
/// None: it is not focusable. The combo box keeps the focus and the active
/// option (the active-descendant pattern).
pub struct ListBox {
    name: String,
    handle: ComboHandle,
    style: Style,
}

impl ListBox {
    /// A popup named `name`, reading the control's shared state.
    #[must_use]
    pub fn new(name: impl Into<String>, handle: ComboHandle) -> Self {
        Self {
            name: name.into(),
            handle,
            style: Style::column(),
        }
    }

    /// Gap between the options.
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

    /// The shared handle the options read.
    #[must_use]
    pub fn handle(&self) -> ComboHandle {
        self.handle.clone()
    }

    /// Boxes the widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for ListBox {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::ListBox
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn style(&self) -> Style {
        self.style.clone()
    }

    fn size_of_set(&self) -> Option<usize> {
        Some(self.handle.visible_len())
    }

    fn multiselectable(&self) -> bool {
        false
    }

    fn focusable(&self) -> bool {
        false
    }
}

/// One choice in a [`ListBox`] (the combo-box tier, M266, ADR-0228): the
/// text of option `index` beside its pick and its place, read from the
/// shared [`ComboHandle`].
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::{ComboBox, OptionItem};
///
/// let combo = ComboBox::new("Fruit").options(["Apple", "Banana"]).selected(0);
/// let option = OptionItem::new(combo.handle(), 0);
/// assert_eq!(option.role(), Role::Option);
/// assert_eq!(option.selected(), Some(true));
/// assert_eq!(option.position_in_set(), Some(0));
/// ```
///
/// # Accessibility
///
/// Role `option`; the accessible name is the option's text. It carries the
/// selected word (the M108 property) and the zero-based position in set
/// (the M119 property); an option outside the visible set answers the
/// honest absence for both.
///
/// # Keyboard
///
/// None: it is not focusable. A pointer press picks it; the combo box's
/// arrows move the active option.
pub struct OptionItem {
    handle: ComboHandle,
    index: usize,
    style: Style,
}

impl OptionItem {
    /// The option at `index`, reading the control's shared state.
    #[must_use]
    pub fn new(handle: ComboHandle, index: usize) -> Self {
        Self {
            handle,
            index,
            style: Style::default(),
        }
    }

    /// The option's index in the control's option list.
    #[must_use]
    pub const fn index(&self) -> usize {
        self.index
    }

    /// Whether the option is the pick.
    #[must_use]
    pub fn is_selected(&self) -> bool {
        self.handle.selected_index() == Some(self.index)
    }

    /// Whether the option is the keyboard's active stand.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.handle.active_index() == Some(self.index)
    }

    /// The shared handle the option reads.
    #[must_use]
    pub fn handle(&self) -> ComboHandle {
        self.handle.clone()
    }

    /// Boxes the widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for OptionItem {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Option
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.handle.label_of(self.index).unwrap_or_default())
    }

    fn style(&self) -> Style {
        self.style.clone()
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Fixed(alacer_core::geom::Size::new(
            200.0, 24.0,
        )))
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        let size = (ctx.size().width, ctx.size().height);
        let palette = ctx.palette();
        let background = if self.is_selected() {
            palette.accent
        } else if self.is_active() {
            palette.border
        } else {
            Color::TRANSPARENT
        };
        crate::paint_background(
            ctx,
            size,
            background,
            crate::theme::Radius::CANON.sm,
            (Color::TRANSPARENT, 0.0),
        );
        let color = if self.is_selected() {
            palette.on_accent
        } else {
            palette.text
        };
        let text = self.handle.label_of(self.index).unwrap_or_default();
        alacer_core::text_seam::with_seam(|seam| {
            let layout =
                seam.layout_glyphs(&text, crate::theme::Typography::CANON.body, Some(size.0));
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

    fn on_pointer_event(&mut self, ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        match event {
            PointerEvent::Down { .. } => EventResponse::Handled,
            PointerEvent::Up { .. } => {
                if self.handle.pick(self.index) {
                    ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::A11Y));
                }
                EventResponse::Handled
            }
            _ => EventResponse::Ignored,
        }
    }

    fn selected(&self) -> Option<bool> {
        self.handle.position_of(self.index)?;
        Some(self.is_selected())
    }

    fn position_in_set(&self) -> Option<usize> {
        self.handle.position_of(self.index)
    }

    fn multiselectable(&self) -> bool {
        false
    }

    fn accepts_pointer(&self) -> bool {
        true
    }

    fn cursor_style(&self) -> alacer_core::cursor::CursorStyle {
        alacer_core::cursor::CursorStyle::Pointer
    }

    fn focusable(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{ComboBox, ListBox, OptionItem};
    use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState, Modifiers};
    use alacer_core::widget::{HasPopupKind, Role, Widget};

    fn pressed(key: Key) -> KeyEvent {
        KeyEvent {
            key,
            state: KeyState::Pressed,
            modifiers: Modifiers::default(),
            text: None,
        }
    }

    #[test]
    fn the_control_carries_the_combobox_contract() {
        let combo = ComboBox::new("Fruit").options(["Apple", "Banana"]);
        assert_eq!(combo.role(), Role::ComboBox);
        assert_eq!(combo.label().resolve(), "Fruit");
        assert!(combo.role().requires_name());
        assert!(combo.focusable());
        assert_eq!(combo.expanded(), Some(false));
        assert_eq!(combo.has_popup(), Some(HasPopupKind::Listbox));
        assert_eq!(combo.role().name(), "combo_box");
    }

    #[test]
    fn arrows_move_the_active_option_and_enter_commits() {
        let mut combo = ComboBox::new("Fruit").options(["Apple", "Banana", "Cherry"]);
        let handle = combo.handle();
        let mut ctx = EventCtx::new();
        assert_eq!(
            combo.on_key_event(&mut ctx, &pressed(Key::ArrowDown)),
            alacer_core::widget::EventResponse::Handled
        );
        assert!(handle.is_expanded());
        assert_eq!(handle.active_index(), Some(0));
        let _ = combo.on_key_event(&mut ctx, &pressed(Key::ArrowDown));
        assert_eq!(handle.active_index(), Some(1));
        let _ = combo.on_key_event(&mut ctx, &pressed(Key::Enter));
        assert!(!handle.is_expanded());
        assert_eq!(handle.selected_value().as_deref(), Some("Banana"));
        assert_eq!(combo.value().as_deref(), Some("Banana"));
    }

    #[test]
    fn escape_closes_without_committing() {
        let mut combo = ComboBox::new("Fruit")
            .options(["Apple", "Banana"])
            .selected(1);
        let handle = combo.handle();
        let mut ctx = EventCtx::new();
        let _ = combo.on_key_event(&mut ctx, &pressed(Key::ArrowDown));
        let _ = combo.on_key_event(&mut ctx, &pressed(Key::ArrowUp));
        assert_eq!(handle.active_index(), Some(0));
        let _ = combo.on_key_event(&mut ctx, &pressed(Key::Escape));
        assert!(!handle.is_expanded());
        assert_eq!(handle.selected_value().as_deref(), Some("Banana"));
    }

    #[test]
    fn type_ahead_lands_by_prefix() {
        let mut combo = ComboBox::new("Fruit").options(["Apple", "Banana", "Blueberry"]);
        let handle = combo.handle();
        let mut ctx = EventCtx::new();
        let _ = combo.on_key_event(&mut ctx, &pressed(Key::Char('b')));
        assert_eq!(handle.active_value().as_deref(), Some("Banana"));
        let _ = combo.on_key_event(&mut ctx, &pressed(Key::Char('l')));
        assert_eq!(handle.active_value().as_deref(), Some("Blueberry"));
        let _ = combo.on_key_event(&mut ctx, &pressed(Key::Char('b')));
        assert_eq!(
            handle.active_value().as_deref(),
            Some("Banana"),
            "the fallback reads the last character alone"
        );
    }

    #[test]
    fn select_names_the_same_control() {
        let select = crate::Select::new("Fruit").options(["Apple", "Banana"]);
        assert_eq!(select.role(), Role::ComboBox);
        assert_eq!(select.handle().visible_len(), 2);
    }

    #[test]
    fn the_popup_and_option_carry_pick_and_place() {
        let combo = ComboBox::new("Fruit")
            .options(["Apple", "Banana", "Cherry"])
            .selected(1);
        let handle = combo.handle();
        let popup = ListBox::new("Fruit options", handle.clone());
        assert_eq!(popup.role(), Role::ListBox);
        assert_eq!(popup.size_of_set(), Some(3));
        let option = OptionItem::new(handle.clone(), 1);
        assert_eq!(option.role(), Role::Option);
        assert_eq!(option.label().resolve(), "Banana");
        assert_eq!(option.selected(), Some(true));
        assert_eq!(option.position_in_set(), Some(1));
        assert!(
            !option.focusable(),
            "the active-descendant pattern keeps focus on the control"
        );
    }

    #[test]
    fn a_filtered_option_keeps_the_honest_absence() {
        let combo = ComboBox::new("Fruit")
            .options(["Apple", "Banana"])
            .selected(1);
        let handle = combo.handle();
        let _ = handle.filter("app");
        let option = OptionItem::new(handle.clone(), 1);
        assert_eq!(option.selected(), None);
        assert_eq!(option.position_in_set(), None);
        assert_eq!(ListBox::new("Fruit options", handle).size_of_set(), Some(1));
    }
}
