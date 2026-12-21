//! The virtualized list at 100k rows (M264, ADR-0245): one `VirtualList`
//! declaring 100,000 rows, mounting only the window the viewport names.
//!
//! The widget keeps the window's arithmetic; the app owns the tree, so the
//! patch hook is where the window lands: a wheel scroll (or an AT scroll
//! ask) moves the offset and fires the app's wake, and the hook re-syncs
//! the mounted window before the next frame. The three buttons jump the
//! offset to a row and wake the same hook. Scroll to the middle and back:
//! the a11y tree never carries more than a window's rows, and the arena's
//! node count never moves.
//!
//! Run with `cargo run -p alacer --example virtual_list`. `ALACER_SOFTWARE=1`
//! forces the softbuffer path.

use alacer::pipeline_default;
use alacer::platform::{AlacerApp, BackendPreference, PatchChannel};
use alacer::widgets::{BoxedWidget as _, Button, Column, Label, VirtualList};

/// The roadmap row's row count.
const ROWS: usize = 100_000;
/// Uniform row height.
const ROW_HEIGHT: f32 = 26.0;
/// The viewport: 20 rows.
const VIEWPORT: f32 = 520.0;

fn main() {
    let mut pipeline = pipeline_default();
    let root = pipeline.mount_root(Column::new().gap(8.0).padding(12.0).boxed());
    let channel = PatchChannel::new();
    let wake = {
        let channel = channel.clone();
        move || channel.fire()
    };

    // The 100k-row declaration: the builder runs only for mounted rows, so
    // startup builds a window's worth of labels, never 100k.
    let list = VirtualList::new(ROWS, ROW_HEIGHT, VIEWPORT, |index| {
        Box::new(Label::new(format!("Row {index}")))
    })
    .name("100,000 rows")
    .overscan(3)
    .on_scroll(wake);
    let handle = list.handle();
    let list_node = pipeline.add_child(root, list.boxed());
    handle.mount_window(pipeline.arena_mut(), list_node);

    // The jump doors: move the offset, then wake the hook that mounts.
    for (text, target) in [
        ("Row 50,000", 50_000_usize),
        ("The end", ROWS - 1),
        ("The top", 0),
    ] {
        let handle = handle.clone();
        let channel = channel.clone();
        let _ = pipeline.add_child(
            root,
            Button::new(text)
                .on_click(move || {
                    handle.scroll_to_index(target);
                    channel.fire();
                })
                .boxed(),
        );
    }

    // One patch event = one window re-sync, then one frame.
    let mount_handle = handle;
    let mut app = AlacerApp::new(
        pipeline,
        "Alacer virtual list",
        (720.0, 640.0),
        backend_choice(),
    );
    app.set_patch_hook(Box::new(move |pipeline| {
        mount_handle.mount_window(pipeline.arena_mut(), list_node);
    }));
    if let Err(error) = app.with_patch_channel(channel).run() {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}
