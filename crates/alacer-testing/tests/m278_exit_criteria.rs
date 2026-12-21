#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M278 exit-criteria integration tests (ADR-0249): shortcut
//! discoverability — the cheat sheet and its menu door.
//!
//! Four claims, each executable through the real pipeline (A4):
//!
//! - **the sheet lists every chorded action from the keymap** - the set of
//!   action names on the sheet equals the set the M220 `MenuDispatcher`
//!   installed into a real `Keymap` (the keymap's own `names()` is the
//!   ground truth);
//! - **the platform spelling is correct for the host** - a `Chord::primary`
//!   reads `Command+S` on macOS and `Control+S` elsewhere, and the physical
//!   modifiers keep their honest words;
//! - **filtering narrows by prefix** - typing into the focused sheet keeps
//!   only rows whose action, description, chord or group starts with the
//!   query, and Backspace widens again;
//! - **opening it from the menu action works** - the Help menu's item
//!   dispatches the sheet's own action id, the a11y route presses it, and the
//!   sheet the view mounts while the handle is open appears in the tree.
//!
//! The a11y tree is the only official query API (ADR-10).

use std::collections::BTreeSet;

use alacer_core::events::Key;
use alacer_core::keymap::{Chord, Keymap};
use alacer_core::passes::TreeNode;
use alacer_core::widget::Role;
use alacer_platform::menu::{MenuAction, MenuDispatcher};
use alacer_testing::TestHarness;
use alacer_widgets::{
    Column, Menu, ShortcutEntry, ShortcutGrouping, ShortcutSheet, ShortcutSheetHandle,
};

/// The viewport every suite mounts into.
const WIDTH: f32 = 480.0;
const HEIGHT: f32 = 360.0;

/// The first node in the snapshot whose role and name match.
fn node(harness: &TestHarness, role: Role, name: &str) -> Option<TreeNode> {
    harness
        .pipeline()
        .a11y_snapshot()
        .and_then(|tree| tree.find(role, name).cloned())
}

/// The sheet's rows for every action the standard menu vocabulary chords.
fn menu_entries() -> Vec<ShortcutEntry> {
    MenuAction::ALL
        .iter()
        .copied()
        .filter_map(|action| {
            let chord = action.chord()?;
            Some(ShortcutEntry::new(action.id(), chord, action.label()))
        })
        .collect()
}

#[test]
fn m278_the_sheet_lists_every_chorded_action_from_the_keymap() {
    let _guard = alacer_core::flux::batch_test_lock();

    // The app's keymap, built the one way M220 builds it: the dispatcher
    // binds every chorded menu action under its id.
    let mut keymap = Keymap::new();
    let dispatcher = MenuDispatcher::new(|_action| {});
    dispatcher.bind(&mut keymap);
    let keymap_names: BTreeSet<String> = keymap.names().into_iter().map(str::to_owned).collect();
    assert_eq!(
        keymap_names.len(),
        9,
        "eleven menu actions, two without a conventional chord"
    );

    let sheet = ShortcutSheet::new(menu_entries());
    let sheet_names: BTreeSet<String> = sheet
        .entries()
        .iter()
        .map(|entry| entry.action().to_owned())
        .collect();
    assert_eq!(
        sheet_names, keymap_names,
        "the sheet and the installed keymap name the same action set"
    );

    // Every row is really in the listing, chord beside description, and
    // the sheet's visible set is the whole set with no filter.
    for entry in sheet.entries() {
        assert!(
            sheet.listing().contains(&entry.chord_label()),
            "{}: {} missing from the listing",
            entry.action(),
            entry.chord_label()
        );
    }
    let visible: BTreeSet<String> = sheet.visible_actions().into_iter().collect();
    assert_eq!(visible, keymap_names);
}

#[test]
fn m278_the_platform_spelling_is_correct_for_the_host() {
    let primary = Chord::new(Key::Char('s')).primary();
    let label = ShortcutSheet::chord_label(primary);
    if cfg!(target_os = "macos") {
        assert_eq!(label, "Command+S", "Command is the primary on macOS");
        assert!(
            !label.contains("Control"),
            "the other platform's flag never aliases the primary"
        );
    } else {
        assert_eq!(label, "Control+S", "Control is the primary elsewhere");
        assert!(!label.contains("Command"));
    }

    // The physical words stay honest wherever they are asked for, and the
    // modifier order is fixed (Shift, Control, Alt, Command).
    assert_eq!(
        ShortcutSheet::chord_label(Chord::new(Key::Char('c')).control()),
        "Control+C"
    );
    assert_eq!(
        ShortcutSheet::chord_label(Chord::new(Key::Char('c')).meta()),
        "Command+C"
    );
    assert_eq!(
        ShortcutSheet::chord_label(Chord::new(Key::Char('z')).primary().shift()),
        if cfg!(target_os = "macos") {
            "Shift+Command+Z"
        } else {
            "Shift+Control+Z"
        }
    );
    assert_eq!(
        ShortcutSheet::chord_label(Chord::new(Key::ArrowLeft).alt()),
        "Alt+ArrowLeft"
    );
}

#[test]
fn m278_filtering_narrows_by_prefix() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(WIDTH, HEIGHT);
    let root = harness.mount(Column::new().boxed());
    let sheet = harness.add_child(root, ShortcutSheet::new(menu_entries()).boxed());
    harness.settle();

    harness.pipeline_mut().request_focus(sheet);
    harness.settle();

    let all = node(&harness, Role::Dialog, ShortcutSheet::TITLE)
        .expect("the sheet is in the tree")
        .description
        .expect("the listing is the sheet's description");
    assert!(all.contains("Undo") && all.contains("Copy"));

    let outcomes = harness.type_text("un");
    assert!(
        outcomes
            .iter()
            .all(|outcome| *outcome == alacer_core::widget::EventResponse::Handled),
        "the focused sheet takes the typed prefix: {outcomes:?}"
    );
    let narrowed = node(&harness, Role::Dialog, ShortcutSheet::TITLE)
        .expect("still there")
        .description
        .expect("the listing is the sheet's description");
    assert!(narrowed.contains("Undo"), "{narrowed}");
    assert!(
        !narrowed.contains("Copy"),
        "a non-matching row is gone: {narrowed}"
    );

    // Backspace widens again; Escape clears the rest.
    harness.press_key(Key::Backspace);
    let wider = node(&harness, Role::Dialog, ShortcutSheet::TITLE)
        .expect("still there")
        .description
        .expect("a description");
    assert!(wider.contains("Undo"), "{wider}");
    harness.press_key(Key::Backspace);
    harness.press_key(Key::Escape);
    let restored = node(&harness, Role::Dialog, ShortcutSheet::TITLE)
        .expect("still there")
        .description
        .expect("a description");
    assert_eq!(
        restored, all,
        "clearing the filter restores the whole listing"
    );
}

#[test]
fn m278_opening_from_the_menu_action_mounts_the_sheet() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(WIDTH, HEIGHT);
    let root = harness.mount(Column::new().boxed());

    // The Help menu's one entry is the sheet's door.
    let handle = ShortcutSheetHandle::new();
    let help = harness.add_child(root, Menu::new("Help").boxed());
    let _item = harness.add_child(help, handle.menu_item().boxed());
    harness.settle();
    assert!(
        node(&harness, Role::MenuItem, ShortcutSheet::TITLE).is_some(),
        "the Help menu carries the item"
    );
    assert!(
        node(&harness, Role::Dialog, ShortcutSheet::TITLE).is_none(),
        "nothing is mounted before the action"
    );

    // One action id, two sources: the direct dispatch and the a11y press.
    assert_eq!(ShortcutSheetHandle::ACTION_ID, ShortcutSheet::ACTION_ID);
    assert!(!handle.dispatch("help.other"), "an unknown id is refused");
    assert!(!handle.is_open());
    assert!(handle.dispatch(ShortcutSheet::ACTION_ID));
    assert!(handle.is_open());
    assert!(handle.close());

    harness.press(Role::MenuItem, ShortcutSheet::TITLE);
    assert!(
        handle.is_open(),
        "the menu item dispatched the sheet's own action id"
    );

    // The view's wiring: the sheet is present exactly while the handle is
    // open (presence is the app's wiring, never a second visible flag).
    let mounted = if handle.is_open() {
        Some(
            harness.add_child(
                root,
                ShortcutSheet::new(menu_entries())
                    .grouping(ShortcutGrouping::Modifier)
                    .boxed(),
            ),
        )
    } else {
        None
    };
    harness.settle();
    let sheet = mounted.expect("the action left the handle open");
    let announced = node(&harness, Role::Dialog, ShortcutSheet::TITLE)
        .expect("the sheet mounted after the action");
    assert!(
        announced.description.is_some(),
        "the listing rides the description"
    );

    // Closing the handle is the app's cue to unmount it again.
    assert!(handle.close());
    harness.pipeline_mut().arena_mut().remove_subtree(sheet);
    harness.settle();
    assert!(
        node(&harness, Role::Dialog, ShortcutSheet::TITLE).is_none(),
        "the sheet unmounted with its state"
    );
    assert!(node(&harness, Role::MenuItem, ShortcutSheet::TITLE).is_some());
}
