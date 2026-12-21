#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M220 exit criteria (ADR-0241): macOS native menus.
//!
//! - the standard [`MenuModel`] builds the documented tree: the app menu
//!   (About/Quit), the Edit menu (undo/redo/cut/copy/paste/select all) and
//!   the Window menu (minimize/zoom/close), each item's shortcut and
//!   availability pinned;
//! - a menu action maps to the same action id as its keymap chord: one
//!   vocabulary, two sources, round-tripped through the installed table;
//! - the platform feature gating is documented: the model always compiles,
//!   the native `muda` adapter is macOS-only behind `native-menu`, and the
//!   ADR says so.
//!
//! The live `NSMenu` leg (a human clicking the real macOS menubar) is `[H]`
//! and **UNVERIFIED** here: no test in this file opens a window or asserts a
//! native click. The suite pins the model and the mapping; the menubar
//! itself is the human verification ask.

use std::cell::RefCell;
use std::rc::Rc;

use alacer_core::events::Key;
use alacer_core::keymap::{Chord, Keymap, KeymapSeam as _};
use alacer_platform::{
    MenuAction, MenuDispatcher, MenuEntry, MenuItemModel, MenuModel, SubmenuModel,
};

/// The ADR this milestone ships, read from the worktree.
fn adr_text() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/adr/ADR-0241-m220-scope.md");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("the M220 ADR exists at {}: {error}", path.display()))
}

#[test]
fn the_model_builds_the_expected_tree() {
    let model = MenuModel::standard("Alacer");

    let titles: Vec<&str> = model.submenus().iter().map(SubmenuModel::title).collect();
    assert_eq!(titles, ["Alacer", "Edit", "Window"]);

    // The app menu: About / separator / Quit.
    let app = model.app().expect("the app menu is first");
    assert_eq!(
        app.entries(),
        &[
            MenuEntry::Item(MenuItemModel::new(MenuAction::About)),
            MenuEntry::Separator,
            MenuEntry::Item(MenuItemModel::new(MenuAction::Quit)),
        ]
    );

    // The Edit menu: the six editing commands, grouped by separators.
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

    // The Window menu: minimize / zoom / separator / close.
    let window = model.submenu("Window").expect("the Window menu exists");
    let window_actions: Vec<MenuAction> = window.items().map(MenuItemModel::action).collect();
    assert_eq!(
        window_actions,
        [MenuAction::Minimize, MenuAction::Zoom, MenuAction::Close]
    );

    // Every item carries its shortcut: the conventional primary chords for
    // the chorded actions, none for About and Zoom (menu-only).
    assert_eq!(
        MenuAction::Undo.chord(),
        Some(Chord::new(Key::Char('z')).primary())
    );
    assert_eq!(
        MenuAction::Redo.chord(),
        Some(Chord::new(Key::Char('z')).primary().shift())
    );
    assert_eq!(
        MenuAction::Cut.chord(),
        Some(Chord::new(Key::Char('x')).primary())
    );
    assert_eq!(
        MenuAction::Copy.chord(),
        Some(Chord::new(Key::Char('c')).primary())
    );
    assert_eq!(
        MenuAction::Paste.chord(),
        Some(Chord::new(Key::Char('v')).primary())
    );
    assert_eq!(
        MenuAction::SelectAll.chord(),
        Some(Chord::new(Key::Char('a')).primary())
    );
    assert_eq!(
        MenuAction::Quit.chord(),
        Some(Chord::new(Key::Char('q')).primary())
    );
    assert_eq!(
        MenuAction::Minimize.chord(),
        Some(Chord::new(Key::Char('m')).primary())
    );
    assert_eq!(
        MenuAction::Close.chord(),
        Some(Chord::new(Key::Char('w')).primary())
    );
    assert_eq!(MenuAction::About.chord(), None);
    assert_eq!(MenuAction::Zoom.chord(), None);

    // Every item is available by default; availability is one reported write
    // (the idle-frame property: a write that lands where the flag already is
    // moves nothing).
    assert!(
        model
            .submenus()
            .iter()
            .all(|menu| menu.items().all(MenuItemModel::enabled))
    );
    let mut model = model;
    assert!(model.set_enabled(MenuAction::Undo, false));
    assert_eq!(
        model.find(MenuAction::Undo).map(MenuItemModel::enabled),
        Some(false)
    );
    assert!(!model.set_enabled(MenuAction::Undo, false));
}

#[test]
fn a_menu_action_maps_to_the_same_id_as_its_keymap_chord() {
    // One vocabulary, two sources: the keymap binding the menu installs and
    // the native menu item id resolve to the same action, and both reach the
    // same handler.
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
            "{} names the menu item's id in the keymap",
            action.id()
        );
        assert!(keymap.dispatch(&event), "{} fires", action.id());
        assert_eq!(
            fired.borrow().last(),
            Some(&action),
            "the chord reached the dispatcher the menu event reaches"
        );
        // And the id round-trips back to the same action, the native side's
        // MenuId -> MenuAction step.
        assert_eq!(MenuAction::from_id(action.id()), Some(action));
    }
    assert_eq!(MenuAction::from_id("not.a.menu.action"), None);
}

#[test]
fn the_platform_feature_gating_is_documented() {
    let adr = adr_text();
    // The model is toolkit-free and always compiled; the native adapter is
    // macOS-only behind the feature. The ADR carries all three facts.
    assert!(adr.contains("native-menu"), "the ADR names the feature");
    assert!(adr.contains("macOS"), "the ADR names the platform");
    assert!(
        adr.contains("gated off") || adr.contains("feature-gated") || adr.contains("gates"),
        "the ADR says the native module is gated off elsewhere"
    );
    assert!(
        adr.contains("[H]"),
        "the ADR carries the human-verify ask for the live menubar"
    );
    assert!(
        adr.contains("UNVERIFIED"),
        "the live NSMenu leg is honestly marked, never faked"
    );
}

#[test]
fn the_live_ns_menu_leg_is_human_verified() {
    // [H] UNVERIFIED: no window opens here, and no native click is asserted.
    // The ask is recorded in the ADR; this test pins that it stays recorded.
    let adr = adr_text();
    assert!(adr.contains("Human verify") || adr.contains("Human verification"));
    assert!(
        adr.contains("NSMenu") || adr.contains("menubar"),
        "the ask names what a human must check"
    );
}
