#![allow(deprecated)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The split-pane tier as a consumer's vocabulary (M268, ADR-0234): two
//! panes sharing an extent, the divider between them draggable and
//! keyboard-resizable.
//!
//! The beat the example exists to show: the divider is a focusable control
//! (role `splitter`) carrying the ratio as a percentage, the panes resize as
//! it moves through the real pointer capture and the real key route, and the
//! min/max walls re-normalize the ratio instead of letting a pane collapse
//! past its floor. The panes are ordinary containers: the app mounts its
//! content under them and each child keeps its own role.
//!
//! ```sh
//! RUST_LOG=alacer=info cargo run -p alacer --example split_pane
//! ```
//!
//! `ALACER_SOFTWARE=1` forces the softbuffer path (VMs, CI, no-GPU).

use alacer::pipeline_default;
use alacer::widgets::{BoxedWidget as _, Label, Orientation, SplitPane, SplitPaneChild, Splitter};
use alacer_core::events::{Key, KeyEvent, MouseButton, PointerEvent};
use alacer_core::geom::Point;
use alacer_core::passes::PassPipeline;
use alacer_core::widget::Role;

/// The viewport the demo's beats settle into.
const VIEWPORT_WIDTH: f32 = 640.0;
const VIEWPORT_HEIGHT: f32 = 400.0;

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

/// The divider's laid-out center, found by role.
fn divider_center(pipeline: &PassPipeline) -> Point {
    let arena = pipeline.arena();
    let mut found = None;
    arena.for_each_pre_order(&mut |_id, slot| {
        if found.is_none() && slot.widget().role() == Role::Splitter {
            let bounds = slot.bounds.expect("the divider is laid out");
            found = Some(Point::new(
                bounds.min_x() + bounds.width() * 0.5,
                bounds.min_y() + bounds.height() * 0.5,
            ));
        }
    });
    found.expect("the divider is mounted and laid out")
}

/// The announced value of the first node with `role`.
fn announced_value(pipeline: &PassPipeline, role: Role) -> Option<String> {
    pipeline
        .a11y_snapshot()
        .and_then(|tree| tree.find(role, ""))
        .and_then(|node| node.value.clone())
}

/// Sends one pressed key to the focused control.
fn press(pipeline: &mut PassPipeline, key: Key) {
    let _ = pipeline.dispatch_key(&KeyEvent::pressed(key));
    settle(pipeline);
}

fn main() {
    let mut pipeline = pipeline_default();

    let split = SplitPane::new(Orientation::Horizontal)
        .ratio(0.35)
        .first_min(120.0)
        .second_min(160.0);
    let handle = split.handle();
    let root = pipeline.mount_root(split.boxed());
    let first = pipeline.add_child(root, SplitPaneChild::first(handle.clone()).boxed());
    let _ = pipeline.add_child(first, Label::new("Editor").boxed());
    let _ = pipeline.add_child(
        first,
        Splitter::new(handle.clone()).name("Resize panes").boxed(),
    );
    let second = pipeline.add_child(root, SplitPaneChild::second(handle.clone()).boxed());
    let _ = pipeline.add_child(second, Label::new("Preview").boxed());
    settle(&mut pipeline);
    tracing::info!(
        target: "alacer::split_pane",
        ratio = handle.ratio(),
        value = announced_value(&pipeline, Role::Splitter).unwrap_or_default(),
        "beat 0: the split mounted at its initial ratio"
    );

    // Beat one: the press arms the drag on the divider, the move lands a new
    // ratio, the release ends the gesture. The panes re-lay out because the
    // divider is the first pane's child: its mask reaches the pane whose
    // weight reads the ratio.
    let center = divider_center(&pipeline);
    let _ = pipeline.dispatch_pointer(&PointerEvent::Down {
        position: center,
        button: MouseButton::Left,
        click_count: 1,
    });
    settle(&mut pipeline);
    let target = Point::new(center.x + 120.0, center.y);
    let _ = pipeline.dispatch_pointer(&PointerEvent::Move { position: target });
    settle(&mut pipeline);
    let _ = pipeline.dispatch_pointer(&PointerEvent::Up {
        position: target,
        button: MouseButton::Left,
    });
    settle(&mut pipeline);
    tracing::info!(
        target: "alacer::split_pane",
        ratio = handle.ratio(),
        "beat 1: the drag moved the divider and both panes followed"
    );

    // Beat two: the keyboard owns the same ratio. The press focused the
    // divider, so the arrows step it and Shift takes the large step.
    press(&mut pipeline, Key::ArrowLeft);
    press(&mut pipeline, Key::ArrowLeft);
    tracing::info!(
        target: "alacer::split_pane",
        ratio = handle.ratio(),
        "beat 2: two small steps left"
    );
    let shift_left = KeyEvent {
        key: Key::ArrowLeft,
        modifiers: alacer_core::events::Modifiers {
            shift: true,
            ..alacer_core::events::Modifiers::default()
        },
        ..KeyEvent::pressed(Key::ArrowLeft)
    };
    let _ = pipeline.dispatch_key(&shift_left);
    settle(&mut pipeline);
    tracing::info!(
        target: "alacer::split_pane",
        ratio = handle.ratio(),
        "beat 3: Shift+Left is the documented large step"
    );

    // Beat three: Home/End are the walls, and the walls re-normalize the
    // ratio (the second pane's 160 px floor holds before the divider can
    // cross it).
    press(&mut pipeline, Key::End);
    tracing::info!(
        target: "alacer::split_pane",
        ratio = handle.ratio(),
        value = announced_value(&pipeline, Role::Splitter).unwrap_or_default(),
        "beat 4: End asks the extreme; the wall answers the clamped ratio"
    );
    press(&mut pipeline, Key::Home);
    tracing::info!(
        target: "alacer::split_pane",
        ratio = handle.ratio(),
        value = announced_value(&pipeline, Role::Splitter).unwrap_or_default(),
        "beat 5: Home asks the other extreme"
    );
}
