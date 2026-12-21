//! Context menus by pointer and keyboard (M265, ADR-0248): one declaration,
//! two opening gestures, one app-level controller.
//!
//! Right-click the panel (or press the Menu key / Shift+F10 while it is
//! focused) and the popup opens at the pointer or under the node, clamped to
//! the window. Up/Down/Home/End walk the entries, Enter activates, Escape
//! closes and focus returns to the panel. The handle wakes the patch channel,
//! the hook reconciles the popup and the focus between frames.
//!
//! Run with `cargo run -p alacer --example context_menu`. `ALACER_SOFTWARE=1`
//! forces the softbuffer path.

use alacer::pipeline_default;
use alacer::platform::{AlacerApp, BackendPreference, PatchChannel};
use alacer::widgets::{
    BoxedWidget as _, Column, ContextMenuController, ContextMenuEntry, ContextMenuHandle,
    ContextMenuTarget, Label,
};
use alacer_core::geom::Size;

fn main() {
    let mut pipeline = pipeline_default();
    let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());

    let handle = ContextMenuHandle::new([
        ContextMenuEntry::new("Cut").on_select(|| println!("context menu: cut")),
        ContextMenuEntry::new("Copy").on_select(|| println!("context menu: copy")),
        ContextMenuEntry::new("Paste").on_select(|| println!("context menu: paste")),
        ContextMenuEntry::new("Disabled").enabled(false),
    ]);
    // The clamp bound is the window the app is about to open.
    handle.set_viewport(Size::new(560.0, 320.0));

    let target = pipeline.add_child(
        root,
        ContextMenuTarget::new(handle.clone())
            .name("Editor panel")
            .padding(24.0)
            .boxed(),
    );
    let _ = pipeline.add_child(
        target,
        Label::new("Right-click here, or focus me and press the Menu key.").boxed(),
    );

    let mut controller = ContextMenuController::new(handle.clone(), root, target);
    let channel = PatchChannel::new();
    handle.on_change({
        let channel = channel.clone();
        move || channel.fire()
    });

    let mut app = AlacerApp::new(
        pipeline,
        "Alacer context menu",
        (560.0, 320.0),
        backend_choice(),
    );
    app.set_patch_hook(Box::new(move |pipeline| controller.sync(pipeline)));
    if let Err(error) = app.with_patch_channel(channel).run() {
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
