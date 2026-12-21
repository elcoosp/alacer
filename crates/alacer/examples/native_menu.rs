//! The native menubar (M220 macOS, M231 Windows; ADR-0241, ADR-0252) driven
//! from the consumer side: one menu model, one dispatcher, two sources.
//!
//! The App menu (About/Quit), the Edit menu (undo/redo/cut/copy/paste/select
//! all) and the Window menu (minimize/zoom/close) are built from
//! `MenuModel::standard`. The same dispatcher is bound into the in-app
//! keymap, so a chord and a menubar click log the same action id. On macOS
//! with the `native-menu` feature the menubar is the system one; on Windows
//! the adapter builds the Win32 menu and routes its ids, while attaching the
//! `HMENU` is the platform loop's `unsafe` call (the workspace forbids unsafe
//! code, see `docs/production/windows-menus.md`). Everywhere else the app
//! still runs and the chords still fire (the native module is gated off,
//! ADR-0241).
//!
//! Run with `cargo run -p alacer --example native_menu --features native-menu`
//! on macOS or Windows. `ALACER_SOFTWARE=1` forces the softbuffer path.
//!
//! # Human verify `[H]`
//!
//! The live native leg is a human check: open the window on macOS or Windows,
//! confirm the Alacer / Edit / Window menus appear in the menubar, click an
//! item, and confirm the same action id that the chord logs is printed.

use alacer::platform::menu::{MenuDispatcher, MenuModel};
use alacer::platform::{AppBuilder, BackendPreference, WindowConfig};
use alacer::widgets::{BoxedWidget as _, Column, Label};
use alacer_core::keymap::Keymap;
use std::rc::Rc;

fn main() {
    let mut pipeline = alacer::pipeline_default();
    let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());
    let _ = pipeline.add_child(
        root,
        Label::new("Use the menubar, or press a chord: both log the same action id.").boxed(),
    );

    // One handler, two sources: the native menu events and the keymap chords
    // both land here, named by the same action id.
    let dispatcher = MenuDispatcher::new(|action| {
        tracing::info!(
            target: "alacer::native_menu",
            action = action.id(),
            label = action.label(),
            "menu action chosen"
        );
        println!("menu action: {} ({})", action.id(), action.label());
    });
    let mut keymap = Keymap::new();
    dispatcher.bind(&mut keymap);
    alacer_core::keymap::install(Rc::new(keymap));

    let model = MenuModel::standard("Alacer");
    if let Err(error) = AppBuilder::new(pipeline)
        .window(
            WindowConfig::default()
                .with_title("Alacer native menu")
                .with_size((480.0, 240.0)),
        )
        .menu(model, dispatcher)
        .backend(backend_choice())
        .run()
    {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|value| value == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}
