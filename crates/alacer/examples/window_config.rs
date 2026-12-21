#![allow(deprecated)]
//! The M185 window/app config API: one `WindowConfig` builder carries every
//! window attribute `run_window` used to take as loose arguments, and
//! `AppBuilder` assembles the pipeline, the root, and the config.
//!
//! Run with `cargo run -p alacer --example window_config`.
//! `ALACER_SOFTWARE=1` forces the softbuffer path (VMs, CI, no-GPU machines).

use alacer::AppBuilder;
use alacer::pipeline_default;
use alacer::platform::{BackendPreference, Icon, WindowConfig};
use alacer::widgets::{BoxedWidget as _, Button, Column, Label};
use alacer_core::flux::RenderBinding;
use reactive_graph::traits::{GetUntracked as _, Set as _};

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}

/// A tiny opaque 2×2 amber icon, when the platform's RGBA validation
/// accepts it (a malformed bitmap is an honest `None`, never a panic).
fn window_icon() -> Option<Icon> {
    let rgba = vec![
        255, 191, 0, 255, 255, 191, 0, 255, //
        255, 191, 0, 255, 255, 191, 0, 255,
    ];
    Icon::from_rgba(rgba, 2, 2).ok()
}

fn main() {
    // Every attribute the milestone names, chained. Sizes and positions are
    // logical pixels; the platform scales them per monitor.
    let mut window = WindowConfig::default()
        .with_title("Alacer window config")
        .with_size((520.0, 360.0))
        .with_min_size((320.0, 240.0))
        .with_max_size((1280.0, 800.0))
        .with_resizable(true)
        .with_decorations(true)
        // An opaque window is the shape every platform guarantees; flip
        // these to see the compositor-dependent ones.
        .with_transparent(false)
        .with_always_on_top(false)
        // Wayland may ignore the position (the client cannot place windows);
        // the window manager's answer wins there.
        .with_position((120.0, 120.0));
    if let Some(icon) = window_icon() {
        window = window.with_icon(icon);
    }

    // The getters read the same values back: the config is inspectable
    // before the window opens.
    println!(
        "window {:?}: {}×{} (min {:?}, max {:?}), resizable {}, decorated {}, \
         transparent {}, always-on-top {}, icon {}, position {:?}",
        window.title(),
        window.size().0,
        window.size().1,
        window.min_size(),
        window.max_size(),
        window.resizable(),
        window.decorations(),
        window.transparent(),
        window.always_on_top(),
        window.icon().is_some(),
        window.position(),
    );

    let pipeline = pipeline_default();
    // The mount closure is the view/widget root door: it runs once before
    // the first frame, so wiring that needs node ids (bindings) lives here.
    let result = AppBuilder::new(pipeline)
        .mount(|pipeline| {
            let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());
            let count = pipeline.flux().signal(0_i32);
            let binding = RenderBinding::new("Clicked 0 times".to_string());
            let label = pipeline.add_child(root, Label::bound(binding.clone()).boxed());
            let _ = pipeline.add_child(
                root,
                Button::new("Increment")
                    .on_click(move || {
                        alacer_core::flux::Flux::batch_of(|| {
                            let current = count.try_get_untracked().unwrap_or_default();
                            count.set(current + 1);
                        });
                    })
                    .boxed(),
            );
            pipeline.flux_mut().bind_value(
                count,
                label,
                &binding,
                alacer_core::Change::LAYOUT.union(alacer_core::Change::PAINT),
                |n: &i32| format!("Clicked {n} times"),
            );
        })
        .window(window)
        .backend(backend_choice())
        .run();

    if let Err(error) = result {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}
