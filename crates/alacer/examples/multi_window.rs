//! M213: two windows over one flux (ADR-0258).
//!
//! Each window drives its own pipeline (arena, focus, a11y sink, damage);
//! both pipelines were assembled from `Flux::fork` of one root, so the
//! shared `count` signal is one value: a click in either window reruns the
//! other's bound label on its next frame. Focus stays per window.
//!
//! Run with `cargo run -p alacer --example multi_window`.
//! `ALACER_SOFTWARE=1` forces the softbuffer path (VMs, CI, no-GPU machines).

use alacer::platform::BackendPreference;
use alacer::prelude::*;
use alacer::widgets::{BoxedWidget as _, Button, Column, Label};
use alacer::{AppBuilder, PassPipeline, WindowConfig, pipeline_with_flux};
use reactive_graph::traits::{GetUntracked as _, Set as _};

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}

/// Mounts one window's view: a bound label and an increment button, both
/// wired to the shared signal.
fn mount_window(pipeline: &mut PassPipeline, count: FluxRwSignal<i32>, title: &'static str) {
    let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());
    let binding = RenderBinding::new(format!("{title}: {} clicks", count.get_untracked()));
    let label = pipeline.add_child(root, Label::bound(binding.clone()).boxed());
    let _ = pipeline.add_child(
        root,
        Button::new("Increment")
            .on_click(move || {
                // One write batch per click: the shared signal reruns every
                // window's effect once (ADR-6).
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
        Change::LAYOUT.union(Change::PAINT),
        move |n: &i32| format!("{title}: {n} clicks"),
    );
}

fn main() {
    // One reactive root, two windows' pipelines forked from it: signals
    // created on either are visible to both.
    let flux = Flux::new();
    let count = flux.signal(0_i32);

    let mut left = pipeline_with_flux(flux.fork());
    let mut right = pipeline_with_flux(flux.fork());
    mount_window(&mut left, count, "left");
    mount_window(&mut right, count, "right");

    let result = AppBuilder::new(left)
        .window(
            WindowConfig::default()
                .with_title("Alacer multi-window (left)")
                .with_size((360.0, 220.0)),
        )
        .window_with(
            WindowConfig::default()
                .with_title("Alacer multi-window (right)")
                .with_size((360.0, 220.0))
                .with_position((380.0, 80.0)),
            right,
        )
        .backend(backend_choice())
        .run();

    if let Err(error) = result {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}
