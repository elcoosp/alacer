#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M231 exit criteria (ADR-0252): Windows native menus through `muda`.
//!
//! - the standard [`MenuModel`] builds the same documented tree on every OS,
//!   with every action present exactly once and the model source free of any
//!   OS arm;
//! - the action-id mapping is shared, not duplicated: the adapter carries no
//!   id literal and maps native ids through [`MenuAction::from_id`], the one
//!   vocabulary the keymap also binds;
//! - the Windows adapter source exists behind the right cfg: `native_menu` is
//!   gated on `native-menu` plus macOS *or* Windows, and the Windows attach is
//!   the documented `init_for_hwnd` call, with no `unsafe` block in the crate
//!   (`unsafe_code = "forbid"`);
//! - the record `docs/production/windows-menus.md` labels the Win32 live leg
//!   **UNVERIFIED** `[HW]` and names the exact ask.
//!
//! No test here opens a window, attaches an `HMENU` or clicks a menu. The
//! suite pins the model and the mapping; the Win32 live leg is the hardware
//! verification ask the record carries.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use alacer_core::keymap::{Keymap, KeymapSeam as _};
use alacer_platform::{
    MenuAction, MenuDispatcher, MenuEntry, MenuItemModel, MenuModel, SubmenuModel,
};

/// A repository-relative path, resolved from this crate's manifest.
fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

/// Reads a repository file and normalizes a CRLF checkout to LF.
fn read_repo(relative: &str) -> String {
    let path = repo_path(relative);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} exists: {error}", path.display()))
        .replace("\r\n", "\n")
}

/// The library half of a source file: everything before its inline test
/// module (the test module is allowed to name platforms and ids).
fn library_half(source: &str) -> &str {
    source.split("#[cfg(test)]").next().unwrap_or(source)
}

#[test]
fn the_model_builds_the_same_tree_on_every_os() {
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

    // The Edit menu: the six editing commands.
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

    // The Window menu: minimize / zoom / close.
    let window = model.submenu("Window").expect("the Window menu exists");
    let window_actions: Vec<MenuAction> = window.items().map(MenuItemModel::action).collect();
    assert_eq!(
        window_actions,
        [MenuAction::Minimize, MenuAction::Zoom, MenuAction::Close]
    );

    // Every action appears exactly once across the tree.
    let mut seen = Vec::new();
    for submenu in model.submenus() {
        seen.extend(submenu.items().map(MenuItemModel::action));
    }
    for action in MenuAction::ALL.iter().copied() {
        assert_eq!(
            seen.iter()
                .filter(|candidate| **candidate == action)
                .count(),
            1,
            "{} appears exactly once",
            action.id()
        );
    }

    // The model is toolkit-free: the library half has no OS arm.
    let source = read_repo("crates/alacer-platform/src/menu.rs");
    assert!(
        !library_half(&source).contains("target_os"),
        "the model has no OS-specific branch"
    );
}

#[test]
fn the_action_id_mapping_is_shared_not_duplicated() {
    let menu_source = read_repo("crates/alacer-platform/src/menu.rs");
    let native_source = read_repo("crates/alacer-platform/src/native_menu.rs");
    let menu = library_half(&menu_source);
    let native = library_half(&native_source);

    // The vocabulary is defined once, in the model.
    assert_eq!(
        menu.matches("pub const fn id(self)").count(),
        1,
        "one id table in the model"
    );

    // The adapter carries no id literal: it reads the model's id.
    for action in MenuAction::ALL.iter().copied() {
        assert_eq!(
            native.matches(&format!("\"{}\"", action.id())).count(),
            0,
            "the adapter does not repeat {}",
            action.id()
        );
    }
    assert!(
        native.contains("action.id()"),
        "the native item id is the model's id"
    );
    assert!(
        native.contains("action.chord()"),
        "the native accelerator is the model's chord"
    );
    assert_eq!(
        native.matches("MenuAction::from_id(").count(),
        1,
        "one native-id mapping, through the shared vocabulary"
    );

    // One tree builder serves both OS paths.
    assert_eq!(
        native.matches("fn build_menubar").count(),
        1,
        "one menubar builder"
    );
    assert_eq!(
        native.matches("build_menubar(model)").count(),
        1,
        "the install path calls the shared builder"
    );

    // And the dispatcher is the one sink: the id path and the chord path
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
            "the keymap names the native item's id"
        );
        assert!(keymap.dispatch(&event));
        assert_eq!(fired.borrow().last(), Some(&action));
        assert_eq!(MenuAction::from_id(action.id()), Some(action));
    }
    assert_eq!(MenuAction::from_id("win32.predefined"), None);
}

#[test]
fn the_windows_adapter_source_exists_behind_the_right_cfg() {
    let lib_source = read_repo("crates/alacer-platform/src/lib.rs");
    let native_source = read_repo("crates/alacer-platform/src/native_menu.rs");
    let native = library_half(&native_source);

    let module = lib_source
        .find("pub mod native_menu;")
        .expect("the native module is declared");
    let preceding = &lib_source[..module];
    let attribute = &preceding[preceding
        .rfind("#[cfg")
        .expect("the module carries a cfg attribute")..];
    assert!(
        attribute.contains("feature = \"native-menu\"")
            && attribute.contains("target_os = \"macos\"")
            && attribute.contains("target_os = \"windows\""),
        "native_menu is gated on the feature and macOS-or-Windows: {attribute}"
    );
    let normalized: String = lib_source.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        !normalized.contains("feature = \"native-menu\", target_os = \"macos\""),
        "the gate is not macOS-only"
    );

    // Both OS arms exist in the adapter; the Windows one documents the
    // unsafe attach instead of hiding it.
    assert!(native.contains("#[cfg(target_os = \"macos\")]"));
    assert!(native.contains("#[cfg(target_os = \"windows\")]"));
    assert!(native.contains("init_for_nsapp"));
    assert!(native.contains("init_for_hwnd"));
    assert!(native.contains("HMENU") || native.contains("haccel"));

    // The workspace forbids unsafe code, so the crate never writes an
    // unsafe block: the attach stays the platform loop's leg.
    assert!(
        !native.contains("unsafe {"),
        "the crate makes no unsafe call (unsafe_code = forbid)"
    );
}

#[test]
fn the_record_labels_the_win32_live_leg() {
    let record = read_repo("docs/production/windows-menus.md");

    assert!(
        record.contains("UNVERIFIED"),
        "the Win32 live leg is labeled, never claimed"
    );
    assert!(
        record.contains("[HW]"),
        "the live leg is a hardware verification"
    );
    assert!(
        record.contains("cargo run -p alacer --example native_menu --features native-menu"),
        "the record names the command to run"
    );
    assert!(
        record.contains("init_for_hwnd"),
        "the record names the attach call"
    );
    assert!(
        record.contains("action id"),
        "the record names what a human confirms"
    );
    assert!(
        record.contains("Windows") && record.contains("macOS"),
        "the record separates the Windows leg from the macOS host"
    );
    assert!(
        !record.contains("passed; 0 failed"),
        "the record claims no test counts for a run that did not happen"
    );
}

#[test]
fn the_scope_adr_names_the_shared_mapping_and_the_limit() {
    let adr = read_repo("docs/adr/ADR-0252-m231-scope.md");

    assert!(adr.contains("M231"));
    assert!(adr.contains("muda"));
    assert!(adr.contains("Win32"));
    assert!(adr.contains("HMENU"));
    assert!(adr.contains("unsafe"));
    assert!(adr.contains("UNVERIFIED"));
    assert!(adr.contains("[HW]"));
    assert!(
        adr.contains("same") || adr.contains("shared"),
        "the ADR states that both OS paths share the model and mapping"
    );
}
