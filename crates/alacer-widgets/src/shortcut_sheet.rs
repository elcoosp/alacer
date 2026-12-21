//! The shortcut cheat sheet (M278, ADR-0249): the app's chords, grouped and
//! searchable, in one dialog.
//!
//! The keymap names its bindings to the dispatch funnel (ADR-0041–0044) and
//! the shortcut tier lets a control announce its own chord (M121, ADR-0125),
//! but an app had no place to show the *whole* table: a user who forgot a
//! chord had to guess it or read the source. This module is that place.
//!
//! - [`ShortcutEntry`] is one row: the action's name (the keymap binding's
//!   identity), its [`Chord`], and a prose description, with an optional
//!   category the group can read.
//! - [`ShortcutSheet`] is the dialog: it groups the rows by category or by
//!   modifier shape, narrows them by a typed prefix, and says the listing in
//!   the a11y tree (the description) as well as painting it.
//! - [`ShortcutSheetHandle`] is the shared open state and the menu door: the
//!   "Keyboard Shortcuts" item dispatches the sheet's own action id, so the
//!   menu and the sheet can never name two different actions.
//!
//! # Grouping
//!
//! [`ShortcutGrouping::Category`] (the default) groups by the entry's
//! category — the explicit one, or the segment before the first `.` in the
//! action name (`edit.undo` is the `Edit` group), or `General` when the name
//! has no prefix. [`ShortcutGrouping::Modifier`] groups by the chord's
//! modifier shape (`Command+Shift`, `Alt`, `No modifier`, …), so the reader
//! who remembers *how* they pressed it can find it too.
//!
//! # Chord spelling
//!
//! [`ShortcutSheet::chord_label`] spells a chord the way the keymap examples
//! do, with the modifier words in a fixed order (Shift, Control, Alt,
//! Command) and the key named: because [`Chord::primary`] resolves to the
//! physical flag the platform's primary accelerator carries, a primary chord
//! reads `Command+S` on macOS and `Control+S` everywhere else without the
//! spelling branching on the platform itself.
//!
//! # Filtering
//!
//! The focused sheet takes printable text into its filter (Backspace
//! deletes, Escape clears): an entry stays when its action name, description,
//! chord label or group title *starts with* the case-insensitive query. The
//! filter is a view over the same rows, never a second table.
//!
//! ```text
//! // Assembly:
//! let handle = ShortcutSheetHandle::new();
//! let item = handle.menu_item();          // the Help menu's door
//! let sheet = ShortcutSheet::new(entries); // mounted while handle.is_open()
//! ```

use std::sync::{Arc, Mutex, MutexGuard};

use alacer_core::Change;
use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState, PointerEvent};
use alacer_core::geom::Point;
use alacer_core::keymap::Chord;
use alacer_core::scene::PaintCtx;
use alacer_core::style::{MeasureSpec, Style, TextSpec};
use alacer_core::widget::{EventResponse, LabelSource, Role, Widget};

use crate::{MenuItem, theme};

/// How a [`ShortcutSheet`] groups its rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShortcutGrouping {
    /// By category (the default): the explicit category, the action name's
    /// prefix, or `General`.
    #[default]
    Category,
    /// By the chord's modifier shape (`Command+Shift`, `Alt`, …).
    Modifier,
}

/// One row of the cheat sheet: an action's name, the chord that fires it,
/// and the words a reader understands it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutEntry {
    action: String,
    chord: Chord,
    description: String,
    category: Option<String>,
}

impl ShortcutEntry {
    /// A row for `action` (the keymap binding's name), fired by `chord`, and
    /// described by `description`.
    #[must_use]
    pub fn new(action: impl Into<String>, chord: Chord, description: impl Into<String>) -> Self {
        Self {
            action: action.into(),
            chord,
            description: description.into(),
            category: None,
        }
    }

    /// Pins the row's group explicitly, overriding the category derived from
    /// the action name.
    #[must_use]
    pub fn with_category(mut self, category: impl Into<String>) -> Self {
        self.category = Some(category.into());
        self
    }

    /// The action's name (the keymap binding's identity).
    #[must_use]
    pub fn action(&self) -> &str {
        &self.action
    }

    /// The chord that fires the action.
    #[must_use]
    pub const fn chord(&self) -> Chord {
        self.chord
    }

    /// The row's prose description.
    #[must_use]
    pub fn description(&self) -> &str {
        &self.description
    }

    /// The row's group under [`ShortcutGrouping::Category`]: the explicit
    /// category, else the title-cased segment before the first `.` in the
    /// action name, else `General`.
    #[must_use]
    pub fn category(&self) -> String {
        if let Some(category) = &self.category {
            return category.clone();
        }
        match self.action.split_once('.') {
            Some((prefix, _)) => title_case(prefix),
            None => "General".to_string(),
        }
    }

    /// The chord as the sheet spells it ([`ShortcutSheet::chord_label`]).
    #[must_use]
    pub fn chord_label(&self) -> String {
        ShortcutSheet::chord_label(self.chord)
    }

    /// The painted row: the description beside its chord.
    #[must_use]
    pub fn line(&self) -> String {
        format!("{}  {}", self.description, self.chord_label())
    }
}

/// One titled group of rows, in the order the sheet paints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutGroup {
    title: String,
    entries: Vec<ShortcutEntry>,
}

impl ShortcutGroup {
    /// The group's heading.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The rows, in painted order.
    #[must_use]
    pub fn entries(&self) -> &[ShortcutEntry] {
        &self.entries
    }
}

/// The cheat sheet as one dialog: the rows, the grouping, and the filter
/// that narrows them.
///
/// # Examples
///
/// ```rust
/// use alacer_core::events::Key;
/// use alacer_core::keymap::Chord;
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::{ShortcutEntry, ShortcutSheet};
///
/// let sheet = ShortcutSheet::new([
///     ShortcutEntry::new("edit.undo", Chord::new(Key::Char('z')).primary(), "Undo"),
/// ]);
/// assert_eq!(sheet.role(), Role::Dialog);
/// assert_eq!(sheet.label().resolve(), ShortcutSheet::TITLE);
/// ```
///
/// # Accessibility
///
/// Role `dialog`; the accessible name is [`ShortcutSheet::TITLE`] and the
/// description is the grouped listing (the filtered one while a query rides).
/// It holds focus so the filter can be typed into, and advertises no actions.
///
/// # Keyboard
///
/// Printable characters extend the filter, Backspace deletes one, and Escape
/// clears it (an empty filter falls through).
pub struct ShortcutSheet {
    entries: Vec<ShortcutEntry>,
    filter: String,
    grouping: ShortcutGrouping,
    font_size: f32,
    style: Style,
    /// The listing as the a11y description and the paint read it; recomputed
    /// by every write that moves the rows or the filter.
    listing: String,
    focused: bool,
}

impl ShortcutSheet {
    /// The sheet's accessible name and the menu item's label: one word for
    /// one action.
    pub const TITLE: &'static str = "Keyboard Shortcuts";

    /// The action id the menu item dispatches and the sheet answers
    /// ([`ShortcutSheetHandle::dispatch`]): the round-trip key between the
    /// two sources, the M220 one-vocabulary rule at the widget tier.
    pub const ACTION_ID: &'static str = "help.keyboard_shortcuts";

    /// A sheet over `entries`.
    #[must_use]
    pub fn new(entries: impl IntoIterator<Item = ShortcutEntry>) -> Self {
        let entries: Vec<ShortcutEntry> = entries.into_iter().collect();
        let listing = build_listing(&entries, "", ShortcutGrouping::Category);
        Self {
            entries,
            filter: String::new(),
            grouping: ShortcutGrouping::Category,
            font_size: theme::Typography::CANON.body,
            style: Style::column(),
            listing,
            focused: false,
        }
    }

    /// Chooses the grouping.
    #[must_use]
    pub fn grouping(mut self, grouping: ShortcutGrouping) -> Self {
        self.grouping = grouping;
        self.listing = build_listing(&self.entries, &self.filter, grouping);
        self
    }

    /// Starts with `filter` typed in.
    #[must_use]
    pub fn filter(mut self, filter: impl Into<String>) -> Self {
        self.filter = filter.into().to_lowercase();
        self.listing = build_listing(&self.entries, &self.filter, self.grouping);
        self
    }

    /// Font size of the painted listing.
    #[must_use]
    pub fn font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }

    /// Layout styles.
    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// The rows, unfiltered, in the order they were handed in.
    #[must_use]
    pub fn entries(&self) -> &[ShortcutEntry] {
        &self.entries
    }

    /// The current filter (lowercased).
    #[must_use]
    pub fn query(&self) -> &str {
        &self.filter
    }

    /// The current grouping.
    #[must_use]
    pub const fn group_by(&self) -> ShortcutGrouping {
        self.grouping
    }

    /// The filtered, grouped rows, in painted order.
    #[must_use]
    pub fn groups(&self) -> Vec<ShortcutGroup> {
        group(&self.entries, &self.filter, self.grouping)
    }

    /// The grouped listing the description and the paint carry.
    #[must_use]
    pub fn listing(&self) -> &str {
        &self.listing
    }

    /// The action names the sheet currently shows, in painted order.
    #[must_use]
    pub fn visible_actions(&self) -> Vec<String> {
        self.groups()
            .into_iter()
            .flat_map(|group| group.entries.into_iter().map(|entry| entry.action))
            .collect()
    }

    /// Replaces the filter; answers whether the listing moved.
    pub fn set_filter(&mut self, filter: impl Into<String>) -> bool {
        let filter = filter.into().to_lowercase();
        if self.filter == filter {
            return false;
        }
        self.filter = filter;
        self.listing = build_listing(&self.entries, &self.filter, self.grouping);
        true
    }

    /// Replaces the grouping; answers whether the listing moved.
    pub fn set_grouping(&mut self, grouping: ShortcutGrouping) -> bool {
        if self.grouping == grouping {
            return false;
        }
        self.grouping = grouping;
        self.listing = build_listing(&self.entries, &self.filter, self.grouping);
        true
    }

    /// Spells `chord` for a reader: the modifier words in the fixed order
    /// Shift, Control, Alt, Command, then the key. [`Chord::primary`] resolves
    /// to the platform's own flag, so a primary chord reads `Command+S` on
    /// macOS and `Control+S` elsewhere.
    #[must_use]
    pub fn chord_label(chord: Chord) -> String {
        let modifiers = chord.modifiers();
        let mut parts = Vec::new();
        if modifiers.shift {
            parts.push("Shift".to_string());
        }
        if modifiers.control {
            parts.push("Control".to_string());
        }
        if modifiers.alt {
            parts.push("Alt".to_string());
        }
        if modifiers.meta {
            parts.push("Command".to_string());
        }
        parts.push(key_label(*chord.key()));
        parts.join("+")
    }

    /// Builds the boxed widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for ShortcutSheet {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Dialog
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(Self::TITLE)
    }

    /// The listing beside the name: the grouped rows the paint draws, the
    /// filtered set while a query rides.
    fn description(&self) -> Option<&str> {
        Some(&self.listing)
    }

    fn style(&self) -> Style {
        self.style.clone()
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        let color = ctx.palette().text;
        let width = ctx.size().width;
        alacer_core::text_seam::with_seam(|seam| {
            let layout = seam.layout_glyphs(&self.listing, self.font_size, Some(width));
            for glyph in &layout.glyphs {
                ctx.push_glyph(alacer_core::scene::Glyph {
                    position: Point::new(glyph.x, glyph.y),
                    size: glyph.size,
                    color,
                    font_id: glyph.font_id,
                    glyph_id: glyph.glyph_id,
                    clip: None,
                });
            }
        });
        if self.focused {
            crate::paint_focus_ring(
                ctx,
                (ctx.size().width, ctx.size().height),
                theme::Radius::CANON.md,
                ctx.palette().accent,
            );
        }
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Text(TextSpec {
            text: self.listing.clone(),
            font_id: 0,
            font_size: self.font_size,
        }))
    }

    fn focusable(&self) -> bool {
        true
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    fn on_pointer_event(&mut self, ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        match event {
            PointerEvent::Down { .. } => {
                ctx.request(Change::FOCUS);
                EventResponse::Handled
            }
            PointerEvent::Up { .. }
            | PointerEvent::Move { .. }
            | PointerEvent::Wheel { .. }
            | PointerEvent::Leave => EventResponse::Ignored,
        }
    }

    fn on_key_event(&mut self, ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        if event.state != KeyState::Pressed {
            return EventResponse::Ignored;
        }
        let moved = match event.key {
            Key::Backspace => {
                let before = self.filter.len();
                self.filter.pop();
                self.filter.len() != before
            }
            Key::Escape => {
                !self.filter.is_empty() && {
                    self.filter.clear();
                    true
                }
            }
            Key::Char(_) => {
                let Some(text) = &event.text else {
                    return EventResponse::Ignored;
                };
                let before = self.filter.clone();
                for ch in text.chars().filter(|ch| !ch.is_control()) {
                    self.filter.extend(ch.to_lowercase());
                }
                self.filter != before
            }
            _ => false,
        };
        if !moved {
            return EventResponse::Ignored;
        }
        self.listing = build_listing(&self.entries, &self.filter, self.grouping);
        ctx.request(Change::PAINT.union(Change::A11Y));
        EventResponse::Handled
    }
}

/// The shared open state of the cheat sheet and the menu item that opens it
/// (the [`crate::ListHandle`] precedent, M50): clone it into the menu entry,
/// the view that mounts the sheet, and the app's own toggle.
#[derive(Debug, Clone, Default)]
pub struct ShortcutSheetHandle {
    open: Arc<Mutex<bool>>,
}

impl ShortcutSheetHandle {
    /// A closed handle.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The action id this handle answers (the sheet's own).
    pub const ACTION_ID: &'static str = ShortcutSheet::ACTION_ID;

    /// Locks the shared state; a poisoned lock recovers the last honest
    /// write rather than propagating the poison.
    fn lock(&self) -> MutexGuard<'_, bool> {
        match self.open.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Whether the sheet is asked to be up (the view mounts it while this
    /// answers `true` — presence is the app's wiring, never a second flag).
    #[must_use]
    pub fn is_open(&self) -> bool {
        *self.lock()
    }

    /// Opens the sheet; answers whether the state moved.
    #[must_use]
    pub fn open(&self) -> bool {
        let mut open = self.lock();
        let moved = !*open;
        *open = true;
        moved
    }

    /// Closes the sheet; answers whether the state moved.
    #[must_use]
    pub fn close(&self) -> bool {
        let mut open = self.lock();
        let moved = *open;
        *open = false;
        moved
    }

    /// Flips the sheet; answers whether the state moved (it always does).
    #[must_use]
    pub fn toggle(&self) -> bool {
        let mut open = self.lock();
        *open = !*open;
        true
    }

    /// The action router: `action_id` equal to [`ShortcutSheet::ACTION_ID`]
    /// opens the sheet and answers `true`; anything else answers `false`.
    /// Both the menu item and an app's own accelerator routing call this
    /// one door, so the id is the only name between them.
    #[must_use]
    pub fn dispatch(&self, action_id: &str) -> bool {
        if action_id != ShortcutSheet::ACTION_ID {
            return false;
        }
        let _ = self.open();
        true
    }

    /// The Help/App menu's "Keyboard Shortcuts" entry: it dispatches
    /// [`ShortcutSheet::ACTION_ID`] through this handle, exactly what an
    /// app's own action router would. Mount it inside a
    /// [`crate::Menu`] named `Help` (or the platform's app menu).
    #[must_use]
    pub fn menu_item(&self) -> MenuItem {
        let handle = self.clone();
        MenuItem::new(ShortcutSheet::TITLE).on_click(move || {
            let _ = handle.dispatch(ShortcutSheet::ACTION_ID);
        })
    }
}

/// `prefix` with its first letter capitalized and underscores as spaces.
fn title_case(prefix: &str) -> String {
    let words = prefix.replace('_', " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => words,
    }
}

/// The key's spelled name: characters uppercase without quotes, the named
/// keys the vocabulary's own words.
fn key_label(key: Key) -> String {
    match key {
        Key::Char(character) => character.to_uppercase().collect(),
        Key::Enter => "Enter".to_string(),
        Key::Backspace => "Backspace".to_string(),
        Key::Delete => "Delete".to_string(),
        Key::Tab => "Tab".to_string(),
        Key::Space => "Space".to_string(),
        Key::Escape => "Escape".to_string(),
        Key::ArrowLeft => "ArrowLeft".to_string(),
        Key::ArrowRight => "ArrowRight".to_string(),
        Key::ArrowUp => "ArrowUp".to_string(),
        Key::ArrowDown => "ArrowDown".to_string(),
        Key::Home => "Home".to_string(),
        Key::End => "End".to_string(),
        Key::ContextMenu => "ContextMenu".to_string(),
        Key::Unknown => "Unknown".to_string(),
    }
}

/// The modifier shape's group title: the same words and order as the chord
/// label, or `No modifier`.
fn modifier_title(chord: Chord) -> String {
    let modifiers = chord.modifiers();
    let mut parts = Vec::new();
    if modifiers.shift {
        parts.push("Shift");
    }
    if modifiers.control {
        parts.push("Control");
    }
    if modifiers.alt {
        parts.push("Alt");
    }
    if modifiers.meta {
        parts.push("Command");
    }
    if parts.is_empty() {
        "No modifier".to_string()
    } else {
        parts.join("+")
    }
}

/// Whether `entry` survives `query`: a case-insensitive prefix of the action
/// name, the description, the chord label or the category.
fn matches(entry: &ShortcutEntry, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let prefix = |word: &str| word.to_lowercase().starts_with(query);
    prefix(entry.action())
        || prefix(entry.description())
        || prefix(&entry.chord_label())
        || prefix(&entry.category())
}

/// The filtered rows bucketed by `grouping`, each bucket sorted for a stable
/// listing, the buckets sorted by title.
fn group(entries: &[ShortcutEntry], query: &str, grouping: ShortcutGrouping) -> Vec<ShortcutGroup> {
    let mut groups: Vec<ShortcutGroup> = Vec::new();
    for entry in entries.iter().filter(|entry| matches(entry, query)) {
        let title = match grouping {
            ShortcutGrouping::Category => entry.category(),
            ShortcutGrouping::Modifier => modifier_title(entry.chord()),
        };
        match groups.iter_mut().find(|group| group.title == title) {
            Some(group) => group.entries.push(entry.clone()),
            None => groups.push(ShortcutGroup {
                title,
                entries: vec![entry.clone()],
            }),
        }
    }
    for group in &mut groups {
        group.entries.sort_by(|left, right| {
            left.description
                .to_lowercase()
                .cmp(&right.description.to_lowercase())
                .then_with(|| left.chord_label().cmp(&right.chord_label()))
                .then_with(|| left.action.cmp(&right.action))
        });
    }
    groups.sort_by(|left, right| left.title.cmp(&right.title));
    groups
}

/// The painted listing: one heading per group, one indented line per row.
fn build_listing(entries: &[ShortcutEntry], query: &str, grouping: ShortcutGrouping) -> String {
    let groups = group(entries, query, grouping);
    if groups.is_empty() {
        return format!("No shortcuts match \"{query}\"");
    }
    let mut lines = Vec::new();
    for group in groups {
        lines.push(group.title);
        for entry in group.entries {
            lines.push(format!("  {}", entry.line()));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::{ShortcutEntry, ShortcutGrouping, ShortcutSheet, ShortcutSheetHandle, title_case};
    use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState};
    use alacer_core::keymap::Chord;
    use alacer_core::widget::{Role, Widget};

    fn entries() -> Vec<ShortcutEntry> {
        vec![
            ShortcutEntry::new("edit.undo", Chord::new(Key::Char('z')).primary(), "Undo"),
            ShortcutEntry::new(
                "edit.redo",
                Chord::new(Key::Char('z')).primary().shift(),
                "Redo",
            ),
            ShortcutEntry::new("edit.copy", Chord::new(Key::Char('c')).primary(), "Copy"),
            ShortcutEntry::new(
                "window.close",
                Chord::new(Key::Char('w')).primary(),
                "Close",
            ),
        ]
    }

    #[test]
    fn the_sheet_is_a_named_dialog_listing_every_row() {
        let sheet = ShortcutSheet::new(entries());
        assert_eq!(sheet.role(), Role::Dialog);
        assert!(sheet.role().requires_name());
        assert_eq!(sheet.label().resolve(), ShortcutSheet::TITLE);
        assert!(sheet.focusable(), "the filter needs focus");
        let listing = sheet.listing();
        for entry in entries() {
            assert!(listing.contains(entry.description()), "{listing}");
        }
        assert!(listing.contains("Edit"), "the category heading");
        assert!(listing.contains("Window"), "the second heading");
    }

    #[test]
    fn grouping_by_modifier_buckets_by_chord_shape() {
        let sheet = ShortcutSheet::new(entries()).grouping(ShortcutGrouping::Modifier);
        let titles: Vec<String> = sheet.groups().into_iter().map(|g| g.title).collect();
        // Primary alone, and primary+Shift, are different shapes.
        assert!(titles.iter().any(|title| title.contains("Shift")));
        let redo = sheet
            .groups()
            .into_iter()
            .find(|group| group.entries.iter().any(|e| e.action == "edit.redo"))
            .expect("redo rides a group");
        assert!(redo.title.contains("Shift"));
    }

    #[test]
    fn filtering_is_a_prefix_over_the_row() {
        let mut sheet = ShortcutSheet::new(entries());
        assert!(sheet.set_filter("un"));
        let visible = sheet.visible_actions();
        assert_eq!(visible, ["edit.undo"], "only Undo survives: {visible:?}");
        assert!(!sheet.listing().contains("Copy"));
        assert!(sheet.set_filter("edi"), "the action prefix matches too");
        assert_eq!(sheet.visible_actions().len(), 3);
        assert!(sheet.set_filter("zzz"));
        assert_eq!(sheet.listing(), "No shortcuts match \"zzz\"");
        assert!(sheet.set_filter(""), "clearing restores every row");
        assert_eq!(sheet.visible_actions().len(), entries().len());
    }

    #[test]
    fn typing_narrows_and_backspace_widens_through_the_key_door() {
        let mut sheet = ShortcutSheet::new(entries());
        let mut ctx = EventCtx::new();
        let typed = KeyEvent {
            text: Some("u".to_string()),
            ..KeyEvent::char('u')
        };
        assert_eq!(
            sheet.on_key_event(&mut ctx, &typed),
            alacer_core::widget::EventResponse::Handled
        );
        assert_eq!(sheet.query(), "u");
        assert_eq!(sheet.visible_actions(), ["edit.undo"]);
        assert_eq!(
            sheet.on_key_event(&mut ctx, &KeyEvent::pressed(Key::Backspace)),
            alacer_core::widget::EventResponse::Handled
        );
        assert_eq!(sheet.query(), "");
        assert_eq!(
            sheet.on_key_event(&mut ctx, &KeyEvent::pressed(Key::Backspace)),
            alacer_core::widget::EventResponse::Ignored,
            "an empty filter has nothing to delete"
        );
        // A release is never an edit.
        let released = KeyEvent {
            state: KeyState::Released,
            ..typed
        };
        assert_eq!(
            sheet.on_key_event(&mut ctx, &released),
            alacer_core::widget::EventResponse::Ignored
        );
    }

    #[test]
    fn the_chord_spelling_names_the_platform_primary() {
        let primary = Chord::new(Key::Char('s')).primary();
        let label = ShortcutSheet::chord_label(primary);
        if cfg!(target_os = "macos") {
            assert_eq!(label, "Command+S");
        } else {
            assert_eq!(label, "Control+S");
        }
        let shifted = Chord::new(Key::Enter).primary().shift();
        assert!(
            ShortcutSheet::chord_label(shifted).starts_with("Shift+"),
            "the fixed order puts Shift first"
        );
        assert!(
            !Chord::new(Key::Char('x')).modifiers().primary(),
            "a bare chord holds no primary flag"
        );
        // The physical labels stay honest off their platform.
        let control = Chord::new(Key::Char('c')).control();
        assert!(ShortcutSheet::chord_label(control).contains("Control"));
        let command = Chord::new(Key::Char('c')).meta();
        assert!(ShortcutSheet::chord_label(command).contains("Command"));
    }

    #[test]
    fn the_menu_item_and_the_sheet_share_one_action_id() {
        let handle = ShortcutSheetHandle::new();
        let item = handle.menu_item();
        assert_eq!(item.label().resolve(), ShortcutSheet::TITLE);
        assert!(!handle.is_open());
        assert!(!handle.dispatch("help.other"));
        assert!(!handle.is_open(), "an unknown id is nobody's action");
        assert!(handle.dispatch(ShortcutSheet::ACTION_ID));
        assert!(handle.is_open());
        assert!(handle.close());
        assert!(!handle.close(), "closing again moves nothing");
        assert!(handle.toggle());
        assert!(handle.is_open());
    }

    #[test]
    fn the_category_derivation_title_cases_its_prefix() {
        assert_eq!(title_case("edit"), "Edit");
        assert_eq!(title_case("select_all"), "Select all");
        let entry = ShortcutEntry::new("app.quit", Chord::new(Key::Escape), "Quit");
        assert_eq!(entry.category(), "App");
        let pinned = entry.with_category("System");
        assert_eq!(pinned.category(), "System");
        let general = ShortcutEntry::new("save", Chord::new(Key::Escape), "Save");
        assert_eq!(general.category(), "General");
    }
}
