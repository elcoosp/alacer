//! The native-menu model (M220, ADR-0241): one command vocabulary, two
//! sources.
//!
//! A native menubar and the in-app keymap are the same commands wearing
//! two platform dresses: the OS menu item the user clicks and the chord
//! they press must resolve to one action, never two parallel tables that
//! drift. This module is that one vocabulary:
//!
//! - [`MenuAction`] names every command the standard menubar offers, with a
//!   stable id ([`MenuAction::id`]) and the keymap chord that also fires it
//!   ([`MenuAction::chord`], built through [`Chord::primary`] so Command on
//!   macOS and Control elsewhere mean the same action).
//! - [`MenuModel`] is the documented tree the native menubar is built from
//!   (app / Edit / Window), independent of any toolkit: it builds and tests
//!   headlessly, on every OS.
//! - [`MenuDispatcher`] is the one handler both sources call: the keymap
//!   binds its chords ([`MenuDispatcher::bind`]) and the native menu routes
//!   its events into it ([`MenuDispatcher::dispatch`]).
//!
//! The native half lives in [`crate::native_menu`] (macOS and Windows,
//! behind the `native-menu` feature): it turns this model into `muda` items
//! and sends [`crate::PlatformEvent::Menu`] back into the loop. On every other
//! OS the model still compiles and the native module is gated off
//! (ADR-0241, ADR-0252).

use std::rc::Rc;

use alacer_core::events::{Key, KeyEvent, KeyState};
use alacer_core::keymap::{Chord, Keymap};

/// One command the standard menubar offers (M220, ADR-0241).
///
/// The variant set is the shared vocabulary: the native menu item and the
/// keymap binding are keyed by the same [`MenuAction::id`], so a menu event
/// and its chord resolve to the same action. Actions with no conventional
/// chord ([`MenuAction::About`], [`MenuAction::Zoom`]) answer `None` and are
/// reachable from the menu alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MenuAction {
    /// The app's About panel.
    About,
    /// Quit the app.
    Quit,
    /// Undo the newest edit.
    Undo,
    /// Redo the newest undone edit.
    Redo,
    /// Cut the selection.
    Cut,
    /// Copy the selection.
    Copy,
    /// Paste the clipboard.
    Paste,
    /// Select everything.
    SelectAll,
    /// Minimize the window.
    Minimize,
    /// Zoom the window.
    Zoom,
    /// Close the window.
    Close,
}

impl MenuAction {
    /// Every action, in the order the standard menubar reads them.
    pub const ALL: &'static [Self] = &[
        Self::About,
        Self::Quit,
        Self::Undo,
        Self::Redo,
        Self::Cut,
        Self::Copy,
        Self::Paste,
        Self::SelectAll,
        Self::Minimize,
        Self::Zoom,
        Self::Close,
    ];

    /// The action's stable id: the native menu item's `MenuId`, the keymap
    /// binding's name, and the wire tag in one string (`edit.undo`,
    /// `window.close`, …). It is the round-trip key between the two
    /// sources.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::About => "app.about",
            Self::Quit => "app.quit",
            Self::Undo => "edit.undo",
            Self::Redo => "edit.redo",
            Self::Cut => "edit.cut",
            Self::Copy => "edit.copy",
            Self::Paste => "edit.paste",
            Self::SelectAll => "edit.select_all",
            Self::Minimize => "window.minimize",
            Self::Zoom => "window.zoom",
            Self::Close => "window.close",
        }
    }

    /// The user-visible menu label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::About => "About",
            Self::Quit => "Quit",
            Self::Undo => "Undo",
            Self::Redo => "Redo",
            Self::Cut => "Cut",
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::SelectAll => "Select All",
            Self::Minimize => "Minimize",
            Self::Zoom => "Zoom",
            Self::Close => "Close",
        }
    }

    /// The action named by `id`, or `None` for a native menu id this
    /// vocabulary does not own (a predefined OS item, another app's id).
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|action| action.id() == id)
    }

    /// The keymap chord that fires this action, when it has one.
    ///
    /// The chords are the platform's primary accelerator
    /// ([`Chord::primary`]): Command on macOS, Control elsewhere. Redo is
    /// `primary+Shift+Z`; the rest are the conventional single-letter
    /// chords.
    #[must_use]
    pub fn chord(self) -> Option<Chord> {
        let chord = match self {
            Self::About | Self::Zoom => return None,
            Self::Quit => Chord::new(Key::Char('q')),
            Self::Undo => Chord::new(Key::Char('z')),
            Self::Redo => Chord::new(Key::Char('z')).shift(),
            Self::Cut => Chord::new(Key::Char('x')),
            Self::Copy => Chord::new(Key::Char('c')),
            Self::Paste => Chord::new(Key::Char('v')),
            Self::SelectAll => Chord::new(Key::Char('a')),
            Self::Minimize => Chord::new(Key::Char('m')),
            Self::Close => Chord::new(Key::Char('w')),
        };
        Some(chord.primary())
    }

    /// The pressed key event the action's chord is: the shape the keymap
    /// matches. The platform's own key translation produces the same shape
    /// from a real press, so a test can drive the round trip headlessly.
    #[must_use]
    pub fn key_event(self) -> Option<KeyEvent> {
        let chord = self.chord()?;
        Some(KeyEvent {
            key: *chord.key(),
            state: KeyState::Pressed,
            modifiers: chord.modifiers(),
            text: None,
        })
    }
}

impl std::fmt::Display for MenuAction {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.id())
    }
}

/// One command entry in the model: the action and the availability the
/// native item carries (a disabled item is greyed and refuses its click,
/// the in-app availability tier's word at the menubar).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuItemModel {
    action: MenuAction,
    enabled: bool,
}

impl MenuItemModel {
    /// An enabled item for `action`.
    #[must_use]
    pub const fn new(action: MenuAction) -> Self {
        Self {
            action,
            enabled: true,
        }
    }

    /// The command this entry offers.
    #[must_use]
    pub const fn action(&self) -> MenuAction {
        self.action
    }

    /// Whether the entry is available.
    #[must_use]
    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    /// Sets availability, answering whether the flag moved (the M21
    /// idle-frame property: a write that lands where the flag already is
    /// moves nothing).
    pub const fn set_enabled(&mut self, enabled: bool) -> bool {
        if self.enabled == enabled {
            return false;
        }
        self.enabled = enabled;
        true
    }
}

/// One row of a submenu: a command entry or a separator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEntry {
    /// A command entry.
    Item(MenuItemModel),
    /// A native separator.
    Separator,
}

impl MenuEntry {
    /// The command this row offers, when it is an item.
    #[must_use]
    pub const fn action(&self) -> Option<MenuAction> {
        match self {
            Self::Item(item) => Some(item.action()),
            Self::Separator => None,
        }
    }

    /// The availability this row carries, when it is an item.
    #[must_use]
    pub const fn enabled(&self) -> Option<bool> {
        match self {
            Self::Item(item) => Some(item.enabled()),
            Self::Separator => None,
        }
    }
}

/// One named menu in the model (the Edit menu, the Window menu, …).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmenuModel {
    title: String,
    entries: Vec<MenuEntry>,
}

impl SubmenuModel {
    /// A submenu titled `title` holding `entries`.
    #[must_use]
    pub fn new(title: impl Into<String>, entries: Vec<MenuEntry>) -> Self {
        Self {
            title: title.into(),
            entries,
        }
    }

    /// The menu's title, the word the native menubar shows.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The menu's rows in order.
    #[must_use]
    pub fn entries(&self) -> &[MenuEntry] {
        &self.entries
    }

    /// The command entries only, in order.
    pub fn items(&self) -> impl Iterator<Item = &MenuItemModel> {
        self.entries.iter().filter_map(|entry| match entry {
            MenuEntry::Item(item) => Some(item),
            MenuEntry::Separator => None,
        })
    }

    /// The entry offering `action`, when this menu carries it.
    #[must_use]
    pub fn find(&self, action: MenuAction) -> Option<&MenuItemModel> {
        self.items().find(|item| item.action == action)
    }

    /// Sets `action`'s availability, answering whether the flag moved.
    /// `false` when this menu does not carry the action.
    pub fn set_enabled(&mut self, action: MenuAction, enabled: bool) -> bool {
        self.entries
            .iter_mut()
            .find_map(|entry| match entry {
                MenuEntry::Item(item) if item.action == action => Some(item.set_enabled(enabled)),
                _ => None,
            })
            .unwrap_or(false)
    }
}

/// The documented menubar tree (M220, ADR-0241): the app menu, the Edit
/// menu, and the Window menu, as data.
///
/// Building the tree is toolkit-free: [`MenuModel::standard`] runs on every
/// OS, and the native adapter ([`crate::native_menu`]) is the macOS and
/// Windows consumer that maps it onto `muda` items. That split is what lets
/// the exit suites pin the tree headlessly while the live native leg stays a
/// human verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuModel {
    submenus: Vec<SubmenuModel>,
}

impl MenuModel {
    /// A model from `submenus`, in menubar order (the first is the app
    /// menu on macOS).
    #[must_use]
    pub fn new(submenus: Vec<SubmenuModel>) -> Self {
        Self { submenus }
    }

    /// The standard menubar for an app named `app_name`: the app menu
    /// (About / Quit), the Edit menu (undo, redo, cut, copy, paste, select
    /// all), and the Window menu (minimize, zoom, close).
    #[must_use]
    pub fn standard(app_name: impl Into<String>) -> Self {
        use MenuEntry::{Item, Separator};

        let app = SubmenuModel::new(
            app_name,
            vec![
                Item(MenuItemModel::new(MenuAction::About)),
                Separator,
                Item(MenuItemModel::new(MenuAction::Quit)),
            ],
        );
        let edit = SubmenuModel::new(
            "Edit",
            vec![
                Item(MenuItemModel::new(MenuAction::Undo)),
                Item(MenuItemModel::new(MenuAction::Redo)),
                Separator,
                Item(MenuItemModel::new(MenuAction::Cut)),
                Item(MenuItemModel::new(MenuAction::Copy)),
                Item(MenuItemModel::new(MenuAction::Paste)),
                Separator,
                Item(MenuItemModel::new(MenuAction::SelectAll)),
            ],
        );
        let window = SubmenuModel::new(
            "Window",
            vec![
                Item(MenuItemModel::new(MenuAction::Minimize)),
                Item(MenuItemModel::new(MenuAction::Zoom)),
                Separator,
                Item(MenuItemModel::new(MenuAction::Close)),
            ],
        );
        Self::new(vec![app, edit, window])
    }

    /// The submenus in menubar order.
    #[must_use]
    pub fn submenus(&self) -> &[SubmenuModel] {
        &self.submenus
    }

    /// The submenu titled `title`.
    #[must_use]
    pub fn submenu(&self, title: &str) -> Option<&SubmenuModel> {
        self.submenus.iter().find(|menu| menu.title() == title)
    }

    /// The app menu (the first submenu; on macOS the one the OS owns).
    #[must_use]
    pub fn app(&self) -> Option<&SubmenuModel> {
        self.submenus.first()
    }

    /// The entry offering `action`, wherever it lives.
    #[must_use]
    pub fn find(&self, action: MenuAction) -> Option<&MenuItemModel> {
        self.submenus.iter().find_map(|menu| menu.find(action))
    }

    /// Sets `action`'s availability, answering whether the flag moved.
    pub fn set_enabled(&mut self, action: MenuAction, enabled: bool) -> bool {
        self.submenus
            .iter_mut()
            .any(|menu| menu.set_enabled(action, enabled))
    }
}

/// The one handler both menu sources call (M220, ADR-0241): the native
/// menubar's events and the in-app keymap's chords resolve to the same
/// [`MenuAction`], so the app reacts once, in one place.
///
/// [`MenuDispatcher::bind`] installs every action's chord into a
/// [`Keymap`] under the action's id; the native adapter
/// ([`crate::native_menu`]) maps its `MenuId` back through
/// [`MenuAction::from_id`] and calls [`MenuDispatcher::dispatch`].
#[derive(Clone)]
pub struct MenuDispatcher {
    handler: Rc<dyn Fn(MenuAction)>,
}

impl MenuDispatcher {
    /// A dispatcher around `handler`.
    pub fn new(handler: impl Fn(MenuAction) + 'static) -> Self {
        Self {
            handler: Rc::new(handler),
        }
    }

    /// Runs the handler for `action`.
    pub fn dispatch(&self, action: MenuAction) {
        (self.handler)(action);
    }

    /// Binds every action's chord into `keymap`, named by
    /// [`MenuAction::id`] — the in-app source of the same vocabulary.
    pub fn bind(&self, keymap: &mut Keymap) {
        for action in MenuAction::ALL.iter().copied() {
            let Some(chord) = action.chord() else {
                continue;
            };
            let handler = Rc::clone(&self.handler);
            keymap.bind(chord, action.id(), move || handler(action));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MenuAction, MenuDispatcher, MenuEntry, MenuItemModel, MenuModel, SubmenuModel};
    use alacer_core::keymap::{Keymap, KeymapSeam as _};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn the_standard_model_builds_the_documented_tree() {
        let model = MenuModel::standard("Alacer");
        let titles: Vec<&str> = model.submenus().iter().map(SubmenuModel::title).collect();
        assert_eq!(titles, ["Alacer", "Edit", "Window"]);

        let app = model.app().expect("the app menu is the first submenu");
        let app_actions: Vec<MenuAction> = app.items().map(MenuItemModel::action).collect();
        assert_eq!(app_actions, [MenuAction::About, MenuAction::Quit]);

        let edit = model.submenu("Edit").expect("the Edit menu exists");
        let edit_actions: Vec<MenuAction> = edit.items().map(MenuItemModel::action).collect();
        assert_eq!(
            edit_actions,
            [
                MenuAction::Undo,
                MenuAction::Redo,
                MenuAction::Cut,
                MenuAction::Copy,
                MenuAction::Paste,
                MenuAction::SelectAll,
            ]
        );

        let window = model.submenu("Window").expect("the Window menu exists");
        let window_actions: Vec<MenuAction> = window.items().map(MenuItemModel::action).collect();
        assert_eq!(
            window_actions,
            [MenuAction::Minimize, MenuAction::Zoom, MenuAction::Close]
        );

        // Separators are rows too, and every non-separator row is enabled
        // by default.
        assert!(
            edit.entries()
                .iter()
                .any(|entry| matches!(entry, MenuEntry::Separator)),
            "the Edit menu groups its commands with separators"
        );
        assert!(edit.items().all(MenuItemModel::enabled));
    }

    #[test]
    fn every_action_round_trips_through_its_id() {
        for action in MenuAction::ALL.iter().copied() {
            assert_eq!(
                MenuAction::from_id(action.id()),
                Some(action),
                "{} names itself",
                action.id()
            );
        }
        assert_eq!(MenuAction::from_id("edit.nope"), None);
    }

    #[test]
    fn the_availability_write_reports_the_move() {
        let mut model = MenuModel::standard("Alacer");
        assert!(
            model
                .find(MenuAction::Undo)
                .is_some_and(MenuItemModel::enabled)
        );
        assert!(model.set_enabled(MenuAction::Undo, false));
        assert_eq!(
            model.find(MenuAction::Undo).map(MenuItemModel::enabled),
            Some(false)
        );
        assert!(
            !model.set_enabled(MenuAction::Undo, false),
            "the write that lands where the flag already is moves nothing"
        );
        assert!(model.set_enabled(MenuAction::Undo, true));
        assert!(
            model
                .find(MenuAction::Undo)
                .is_some_and(MenuItemModel::enabled)
        );
    }

    #[test]
    fn a_menu_action_and_its_keymap_chord_name_the_same_id() {
        // One vocabulary, two sources: the keymap binding the menu installs
        // and the native menu item resolve to the same action id, and both
        // reach the same handler.
        let fired = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&fired);
        let dispatcher = MenuDispatcher::new(move |action| log.borrow_mut().push(action));
        let mut keymap = Keymap::new();
        dispatcher.bind(&mut keymap);

        for action in MenuAction::ALL
            .iter()
            .copied()
            .filter(|action| action.chord().is_some())
        {
            let event = action.key_event().expect("a chorded action has an event");
            assert_eq!(
                keymap.fired_name(&event),
                Some(action.id().to_owned()),
                "the keymap names the same id the menu item carries"
            );
            assert!(keymap.dispatch(&event), "the chord fires");
            assert_eq!(
                fired.borrow().last(),
                Some(&action),
                "the chord reached the same handler the menu event would"
            );
        }
    }

    #[test]
    fn the_unchorded_actions_are_menu_only() {
        for action in MenuAction::ALL.iter().copied() {
            assert_eq!(
                action.chord().is_none(),
                action.key_event().is_none(),
                "the chord and the synthesized event agree"
            );
        }
        assert_eq!(MenuAction::About.chord(), None);
        assert_eq!(MenuAction::Zoom.chord(), None);
    }

    #[test]
    fn the_primary_chords_resolve_per_platform() {
        let undo = MenuAction::Undo.chord().expect("undo has a chord");
        assert!(undo.modifiers().primary());
        #[cfg(target_os = "macos")]
        assert!(undo.modifiers().meta && !undo.modifiers().control);
        #[cfg(not(target_os = "macos"))]
        assert!(undo.modifiers().control && !undo.modifiers().meta);
    }
}
