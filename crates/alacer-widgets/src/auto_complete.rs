//! The auto-complete tier's popup half (M266, ADR-0228): a text field that
//! filters a suggestion list as the user types.
//!
//! The M111 word (ADR-0115) said *that* a field has completions; this
//! widget is the completions: a [`crate::TextInput`]'s editing contract
//! wearing a [`ComboHandle`] the popup shares, so the suggestions narrow
//! with every keystroke and the arrows walk what is left. The AT reads it
//! as an editable combo box (`Role::ComboBox` with the auto-complete word,
//! AccessKit's `EditableComboBox`), the popup as a [`crate::ListBox`] of
//! [`crate::OptionItem`]s.
//!
//! The field's editing is the input's own: every key the popup does not
//! claim is dispatched to the wrapped [`crate::TextInput`], which keeps the
//! selection, history, clipboard and IME tiers exactly as it always did.
//! The active suggestion is the keyboard's stand, not the AT's: the model
//! has no `aria-activedescendant` word (M188, ADR-0193), so the focus stays
//! in the field and the active option is exposed through
//! [`ComboHandle::active_index`].

use alacer_core::events::{EventCtx, ImeEvent, Key, KeyEvent, KeyState, PointerEvent};
use alacer_core::passes::ImePurpose;
use alacer_core::scene::PaintCtx;
use alacer_core::style::{MeasureSpec, Style};
use alacer_core::widget::{
    A11yAction, A11yActions, AutoCompleteKind, EventResponse, HasPopupKind, LabelSource, Role,
    TextSelection, Widget,
};

use crate::combo::{ComboHandle, Edge};
use crate::text_input::TextInput;

/// A text field with a filtered suggestion popup (the auto-complete tier,
/// M266, ADR-0228).
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::{AutoComplete, ListBox};
///
/// let field = AutoComplete::new("City").suggestions(["Paris", "Prague", "Oslo"]);
/// assert_eq!(field.role(), Role::ComboBox);
/// assert_eq!(field.auto_complete(), Some(alacer_core::AutoCompleteKind::List));
/// let popup = ListBox::new("City suggestions", field.handle());
/// assert_eq!(popup.size_of_set(), Some(3));
/// ```
///
/// # Accessibility
///
/// Role `combo_box` (an editable one: the auto-complete word makes it
/// AccessKit's `EditableComboBox`); the accessible name is the field's. It
/// exposes the typed value, the text selection, the expanded state, a
/// `listbox` has-popup target and the list auto-complete contract, and
/// advertises the text field's own actions.
///
/// # Keyboard
///
/// Typing edits the field and filters the popup; Down/Up open it (or move
/// the active suggestion), Home/End jump while it is open, Enter commits the
/// active suggestion, Escape closes without committing. Every other key is
/// the wrapped input's.
pub struct AutoComplete {
    input: TextInput,
    handle: ComboHandle,
}

impl AutoComplete {
    /// A field named `name` with no suggestions yet.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            input: TextInput::new(name),
            handle: ComboHandle::new(Vec::new()),
        }
    }

    /// Sets the suggestion list (the shared state the popup reads).
    #[must_use]
    pub fn suggestions<I, S>(self, suggestions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let suggestions: Vec<String> = suggestions.into_iter().map(Into::into).collect();
        let _ = self.handle.set_options(suggestions);
        self
    }

    /// The placeholder hint (delegated to the field).
    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.input = self.input.placeholder(placeholder);
        self
    }

    /// Availability (delegated to the field).
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.input = self.input.enabled(enabled);
        self
    }

    /// The shared handle the popup and its options read.
    #[must_use]
    pub fn handle(&self) -> ComboHandle {
        self.handle.clone()
    }

    /// The typed text.
    #[must_use]
    pub fn text(&self) -> &str {
        self.input.value()
    }

    /// Whether the popup is open.
    #[must_use]
    pub fn is_expanded(&self) -> bool {
        self.handle.is_expanded()
    }

    /// Replaces the field's accessible name in place.
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.input.set_name(name);
    }

    /// Replaces the suggestion list in place (view reconciliation); answers
    /// whether the set moved.
    pub fn set_suggestions<I, S>(&mut self, suggestions: I) -> bool
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.handle
            .set_options(suggestions.into_iter().map(Into::into).collect())
    }

    /// Replaces the placeholder hint in place; answers whether it moved.
    pub fn set_placeholder(&mut self, placeholder: impl Into<String>) -> bool {
        self.input.set_placeholder(placeholder)
    }

    /// Boxes the widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }

    /// Re-filters the popup from the field's current text, requesting the
    /// re-announcement when the visible set or the open state moved.
    fn sync(&mut self, ctx: &mut EventCtx) {
        let text = self.input.value().to_string();
        if self.handle.filter(&text) {
            ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::A11Y));
        }
    }
}

impl Widget for AutoComplete {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::ComboBox
    }

    fn label(&self) -> LabelSource {
        self.input.label()
    }

    fn style(&self) -> Style {
        self.input.style()
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        self.input.paint(ctx);
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        self.input.measure_spec()
    }

    fn on_pointer_event(&mut self, ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        self.input.on_pointer_event(ctx, event)
    }

    fn on_key_event(&mut self, ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        if event.state != KeyState::Pressed {
            return self.input.on_key_event(ctx, event);
        }
        let expanded = self.handle.is_expanded();
        let handled = match event.key {
            Key::ArrowDown if expanded => self.handle.move_active(1),
            Key::ArrowDown => self.handle.open_at(Edge::Start),
            Key::ArrowUp if expanded => self.handle.move_active(-1),
            Key::ArrowUp => self.handle.open_at(Edge::End),
            Key::Home if expanded => self.handle.move_to(Edge::Start),
            Key::End if expanded => self.handle.move_to(Edge::End),
            Key::Enter if expanded => {
                if let Some(text) = self.handle.commit_text() {
                    self.input.set_value(text);
                }
                true
            }
            Key::Escape if expanded => self.handle.close(),
            _ => false,
        };
        if handled {
            ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::A11Y));
            return EventResponse::Handled;
        }
        let before = self.input.value().to_string();
        let response = self.input.on_key_event(ctx, event);
        if self.input.value() != before.as_str() {
            self.sync(ctx);
        }
        response
    }

    fn on_ime_event(&mut self, ctx: &mut EventCtx, event: &ImeEvent) -> EventResponse {
        let before = self.input.value().to_string();
        let response = self.input.on_ime_event(ctx, event);
        if self.input.value() != before.as_str() {
            self.sync(ctx);
        }
        response
    }

    fn set_focused(&mut self, focused: bool) {
        self.input.set_focused(focused);
    }

    fn ime_purpose(&self) -> ImePurpose {
        self.input.ime_purpose()
    }

    fn value(&self) -> Option<String> {
        Widget::value(&self.input)
    }

    fn enabled(&self) -> bool {
        Widget::enabled(&self.input)
    }

    fn description(&self) -> Option<&str> {
        Widget::description(&self.input)
    }

    fn placeholder(&self) -> Option<&str> {
        Widget::placeholder(&self.input)
    }

    fn secure_entry(&self) -> bool {
        self.input.secure_entry()
    }

    fn secure_revealed(&self) -> bool {
        self.input.secure_revealed()
    }

    fn read_only(&self) -> bool {
        Widget::read_only(&self.input)
    }

    fn required(&self) -> bool {
        Widget::required(&self.input)
    }

    fn invalid(&self) -> Option<alacer_core::InvalidKind> {
        Widget::invalid(&self.input)
    }

    fn expanded(&self) -> Option<bool> {
        Some(self.handle.is_expanded())
    }

    fn auto_complete(&self) -> Option<AutoCompleteKind> {
        Some(AutoCompleteKind::List)
    }

    fn multiline(&self) -> bool {
        Widget::multiline(&self.input)
    }

    fn search_field(&self) -> bool {
        Widget::search_field(&self.input)
    }

    fn selection(&self) -> Option<TextSelection> {
        self.input.selection()
    }

    fn has_popup(&self) -> Option<HasPopupKind> {
        Some(HasPopupKind::Listbox)
    }

    fn a11y_actions(&self) -> A11yActions {
        self.input.a11y_actions()
    }

    fn on_a11y_action(&mut self, action: A11yAction) -> bool {
        let consumed = self.input.on_a11y_action(action);
        if consumed {
            let text = self.input.value().to_string();
            let _ = self.handle.filter(&text);
        }
        consumed
    }

    fn accepts_pointer(&self) -> bool {
        self.input.accepts_pointer()
    }

    fn cursor_style(&self) -> alacer_core::cursor::CursorStyle {
        self.input.cursor_style()
    }

    fn focusable(&self) -> bool {
        self.input.focusable()
    }
}

#[cfg(test)]
mod tests {
    use super::AutoComplete;
    use crate::combo::{ListBox, OptionItem};
    use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState, Modifiers};
    use alacer_core::widget::{AutoCompleteKind, HasPopupKind, Role, Widget};

    fn pressed(key: Key) -> KeyEvent {
        KeyEvent {
            key,
            state: KeyState::Pressed,
            modifiers: Modifiers::default(),
            text: None,
        }
    }

    #[test]
    fn the_field_carries_the_editable_combobox_contract() {
        let field = AutoComplete::new("City").suggestions(["Paris", "Oslo"]);
        assert_eq!(field.role(), Role::ComboBox);
        assert_eq!(field.auto_complete(), Some(AutoCompleteKind::List));
        assert_eq!(field.has_popup(), Some(HasPopupKind::Listbox));
        assert_eq!(field.expanded(), Some(false));
        assert_eq!(field.label().resolve(), "City");
    }

    #[test]
    fn typing_filters_the_popup() {
        let mut field = AutoComplete::new("City").suggestions(["Paris", "Prague", "Oslo"]);
        let handle = field.handle();
        let mut ctx = EventCtx::new();
        for ch in ['p', 'r'] {
            let _ = field.on_key_event(&mut ctx, &KeyEvent::char(ch));
        }
        assert_eq!(field.text(), "pr");
        assert_eq!(handle.query(), "pr");
        assert_eq!(
            handle.visible_indices(),
            vec![1],
            "Prague is the one carrying 'pr'"
        );
        assert!(handle.is_expanded());
        assert_eq!(
            ListBox::new("Cities", handle.clone()).size_of_set(),
            Some(1)
        );
        assert_eq!(OptionItem::new(handle, 1).position_in_set(), Some(0));
    }

    #[test]
    fn arrows_pick_and_enter_commits() {
        let mut field = AutoComplete::new("City").suggestions(["Paris", "Prague"]);
        let handle = field.handle();
        let mut ctx = EventCtx::new();
        let _ = field.on_key_event(&mut ctx, &KeyEvent::char('p'));
        assert_eq!(handle.active_index(), Some(0));
        let _ = field.on_key_event(&mut ctx, &pressed(Key::ArrowDown));
        assert_eq!(handle.active_index(), Some(1));
        let _ = field.on_key_event(&mut ctx, &pressed(Key::Enter));
        assert_eq!(field.text(), "Prague");
        assert!(!handle.is_expanded());
    }

    #[test]
    fn escape_closes_without_committing() {
        let mut field = AutoComplete::new("City").suggestions(["Paris"]);
        let handle = field.handle();
        let mut ctx = EventCtx::new();
        let _ = field.on_key_event(&mut ctx, &KeyEvent::char('p'));
        assert!(handle.is_expanded());
        let _ = field.on_key_event(&mut ctx, &pressed(Key::Escape));
        assert!(!handle.is_expanded());
        assert_eq!(field.text(), "p");
    }
}
