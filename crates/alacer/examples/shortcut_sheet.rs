#![allow(deprecated)]
//! The shortcut cheat sheet (M278, ADR-0249): the app's keymap made
//! discoverable — one grouped, searchable dialog and the Help menu entry
//! that opens it.
//!
//! The demo builds the app's keymap the M220 way ([`MenuDispatcher::bind`]
//! installs every chorded [`MenuAction`] under its id), turns the same
//! vocabulary into [`ShortcutEntry`] rows, and mounts:
//!
//! - a `MenuBar` whose `Help` menu holds the `"Keyboard Shortcuts"` item
//!   ([`ShortcutSheetHandle::menu_item`]) — the item dispatches
//!   [`ShortcutSheet::ACTION_ID`], the sheet's own action id, so the two
//!   sources can never drift;
//! - the [`ShortcutSheet`] dialog itself, grouped by category: click it and
//!   type to filter by prefix (Backspace deletes, Escape clears).
//!
//! ```sh
//! RUST_LOG=alacer=info cargo run -p alacer --example shortcut_sheet
//! ```
//!
//! `ALACER_SOFTWARE=1` forces the softbuffer path (VMs, CI, no-GPU).

use alacer::pipeline_default;
use alacer::platform::BackendPreference;
use alacer::platform::menu::{MenuAction, MenuDispatcher};
use alacer::widgets::{
    BoxedWidget as _, Column, Label, Menu, MenuBar, ShortcutEntry, ShortcutGrouping, ShortcutSheet,
    ShortcutSheetHandle,
};
use alacer_core::keymap::Keymap;
use alacer_core::passes::PassPipeline;

/// The viewport the demo settles into.
const VIEWPORT_WIDTH: f32 = 560.0;
const VIEWPORT_HEIGHT: f32 = 420.0;

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|value| value == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}

/// Ticks until no pass has work (the idle contract's demo shape, A7).
fn settle(pipeline: &mut PassPipeline) {
    for _ in 0..16 {
        let Ok(report) = pipeline.tick(alacer_core::geom::Size::new(
            VIEWPORT_WIDTH,
            VIEWPORT_HEIGHT,
        )) else {
            return;
        };
        if report.is_idle() {
            return;
        }
    }
}

fn main() {
    let mut pipeline = pipeline_default();

    // The app's keymap: M220's dispatcher binds every chorded menu action
    // under its stable id. The cheat sheet reads the same vocabulary.
    let mut keymap = Keymap::new();
    let dispatcher = MenuDispatcher::new(|action| {
        tracing::info!(target: "alacer::shortcut_sheet", action = action.id(), "menu action");
    });
    dispatcher.bind(&mut keymap);

    let entries: Vec<ShortcutEntry> = MenuAction::ALL
        .iter()
        .copied()
        .filter_map(|action| {
            let chord = action.chord()?;
            Some(ShortcutEntry::new(action.id(), chord, action.label()))
        })
        .collect();

    let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());
    let _ = pipeline.add_child(
        root,
        Label::new("Shortcut discoverability: the cheat sheet and its Help menu door (M278)")
            .boxed(),
    );

    // The menu door: Help → Keyboard Shortcuts. The item dispatches the
    // sheet's own action id through the shared handle.
    let handle = ShortcutSheetHandle::new();
    let bar = pipeline.add_child(root, MenuBar::new("Main").gap(4.0).boxed());
    let help = pipeline.add_child(bar, Menu::new("Help").boxed());
    let _item = pipeline.add_child(help, handle.menu_item().boxed());

    // The sheet itself: grouped by category, filterable by typing once it
    // holds focus.
    let sheet = ShortcutSheet::new(entries).grouping(ShortcutGrouping::Category);
    tracing::info!(
        target: "alacer::shortcut_sheet",
        rows = sheet.entries().len(),
        action_id = ShortcutSheet::ACTION_ID,
        "the sheet lists the keymap"
    );
    let listing = sheet.listing().to_string();
    let _sheet = pipeline.add_child(root, sheet.boxed());
    let _ = pipeline.add_child(
        root,
        Label::new("Click the sheet and type to filter; Backspace deletes, Escape clears").boxed(),
    );

    // The action round trip: the menu item's id opens the sheet, an
    // unknown id is refused, and the handle closes again.
    let opened = handle.dispatch(ShortcutSheet::ACTION_ID);
    let refused = handle.dispatch("help.not_a_shortcut");
    let closed = handle.close();
    tracing::info!(
        target: "alacer::shortcut_sheet",
        opened,
        refused,
        closed,
        "the action id is the only name between the menu and the sheet"
    );
    tracing::debug!(target: "alacer::shortcut_sheet", listing, "the grouped listing");

    settle(&mut pipeline);

    if let Err(error) = alacer::run_window(
        pipeline,
        "Alacer shortcut sheet",
        (VIEWPORT_WIDTH, VIEWPORT_HEIGHT),
        backend_choice(),
    ) {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}
