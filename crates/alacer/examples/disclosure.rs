#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The disclosure tier driven from the consumer side (M271, ADR-0239): a
//! header that opens a region, an accordion that herds a set of them under
//! one policy, and a tab strip that roves with the arrows.
//!
//! The beats the example shows:
//!
//! - a standalone [`Disclosure`] toggles on Enter and its expanded word is
//!   what the a11y tree announces;
//! - an [`Accordion`] is one tab stop: the arrows move the active header,
//!   Enter toggles it, and the single-open policy closes the previous one;
//! - a [`TabList`] holding a [`TabStripHandle`] roves with Left/Right and
//!   Home/End, the active page becoming the selection;
//! - the optional motion is the M251 timeline, and the reduced-motion fact
//!   completes it without a frame.
//!
//! ```sh
//! RUST_LOG=alacer=info cargo run -p alacer --example disclosure
//! ```
//!
//! `ALACER_SOFTWARE=1` forces the softbuffer path (VMs, CI, no-GPU).

use alacer::pipeline_default;
use alacer::widgets::{
    Accordion, AccordionPolicy, BoxedWidget as _, Column, Disclosure, DisclosurePanel, Tab,
    TabList, TabStripHandle,
};
use alacer_core::events::{Key, KeyEvent};
use alacer_core::passes::PassPipeline;
use alacer_core::time::ManualClock;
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

/// Sends one pressed key to the focused control.
fn press(pipeline: &mut PassPipeline, key: Key) {
    let _ = pipeline.dispatch_key(&KeyEvent::pressed(key));
    settle(pipeline);
}

/// The first node with `role` and its expanded/selected word (the a11y tree
/// is the only official query API, ADR-10).
fn state(pipeline: &PassPipeline, role: Role, name: &str) -> Option<(Option<bool>, Option<bool>)> {
    pipeline
        .a11y_snapshot()
        .and_then(|tree| tree.find(role, name))
        .map(|node| (node.expanded, node.selected))
}

fn main() {
    let mut pipeline = pipeline_default();

    let root = pipeline.mount_root(Column::new().gap(8.0).padding(16.0).boxed());

    // Beat 0: one standalone disclosure, the region it labels mounted by the
    // app's wiring while it is open.
    let section = pipeline.add_child(root, Disclosure::new("Shipping").boxed());
    settle(&mut pipeline);
    tracing::info!(
        target: "alacer::disclosure",
        state = ?state(&pipeline, Role::Disclosure, "Shipping"),
        "beat 0: the header is closed and announces it"
    );

    // Beat 1: the accordion. One tab stop, arrows rove, Enter toggles.
    let group = Accordion::new("Shipping options").policy(AccordionPolicy::Single);
    let group_handle = group.handle();
    let group_id = pipeline.add_child(root, group.boxed());
    let express = pipeline.add_child(
        group_id,
        Disclosure::new("Express")
            .in_accordion(group_handle.clone(), 0)
            .boxed(),
    );
    let standard = pipeline.add_child(
        group_id,
        Disclosure::new("Standard")
            .in_accordion(group_handle.clone(), 1)
            .boxed(),
    );
    settle(&mut pipeline);
    pipeline.request_focus(group_id);
    settle(&mut pipeline);
    press(&mut pipeline, Key::ArrowDown);
    press(&mut pipeline, Key::Enter);
    tracing::info!(
        target: "alacer::disclosure",
        active = group_handle.active(),
        express = ?state(&pipeline, Role::Disclosure, "Express"),
        standard = ?state(&pipeline, Role::Disclosure, "Standard"),
        "beat 1: the arrow moved the active header and Enter opened it"
    );

    // Beat 2: the tab strip. The strip is the composite's one tab stop; the
    // arrows rove the active page and activate it.
    let strip_handle = TabStripHandle::new();
    let strip = TabList::new("Settings pages").strip(strip_handle.clone());
    let strip_id = pipeline.add_child(root, strip.boxed());
    let _general = pipeline.add_child(
        root,
        Tab::new("General")
            .in_strip(strip_handle.clone(), 0)
            .boxed(),
    );
    let _editor = pipeline.add_child(
        root,
        Tab::new("Editor").in_strip(strip_handle.clone(), 1).boxed(),
    );
    let _terminal = pipeline.add_child(
        root,
        Tab::new("Terminal")
            .in_strip(strip_handle.clone(), 2)
            .boxed(),
    );
    settle(&mut pipeline);
    pipeline.request_focus(strip_id);
    settle(&mut pipeline);
    press(&mut pipeline, Key::ArrowRight);
    press(&mut pipeline, Key::End);
    tracing::info!(
        target: "alacer::disclosure",
        active = strip_handle.active(),
        selected = ?strip_handle.selected(),
        "beat 2: the strip roved Right then End"
    );

    // Beat 3: the region the header labels, and the reduced-motion policy.
    let region = pipeline.add_child(section, DisclosurePanel::new("Shipping").boxed());
    settle(&mut pipeline);
    tracing::info!(
        target: "alacer::disclosure",
        region = ?state(&pipeline, Role::Region, "Shipping"),
        "beat 3: the content region carries the header's name (the labelling the tree has)"
    );

    // Beat 4: the reduced-motion policy. The motion is the M251 timeline; the
    // OS fact completes it at once, so no intermediate frame is counted.
    let mut motion = Disclosure::new("Motion").animated(true);
    let _ = motion.set_expanded(true);
    let clock = ManualClock::new();
    let mask = motion.tick_with_reduced_motion(&clock, true);
    tracing::info!(
        target: "alacer::disclosure",
        frames = motion.animation_frames(),
        progress = motion.progress(),
        changed = ?mask,
        "beat 4: reduced motion completed the disclosure with zero frames"
    );

    let _ = region;
    let _ = express;
    let _ = standard;
}
