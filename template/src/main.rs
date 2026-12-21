//! A minimal hot-reload app: one signal, one bound label, one button, and a
//! patch control that swaps the view generation in place.
//!
//! The counter keeps counting across the patch: state lives in the flux,
//! and code is the only thing a patch replaces. Under the `hot-reload`
//! feature (enabled by this template) the generation is wrapped in
//! `subsecond::call`, so a subsecond-aware patcher can swap it at the binary
//! level; the "simulate patch" control takes the same path without one.
//!
//! `ALACER_SOFTWARE=1` forces the softbuffer backend (VMs, no-GPU machines).

use alacer::pipeline_default;
use alacer::platform::{AlacerApp, BackendPreference, PatchChannel};
use alacer::prelude::*;
use reactive_graph::traits::{GetUntracked as _, Set as _};
use std::cell::Cell;
use std::rc::Rc;

fn main() {
    let mut pipeline = pipeline_default();
    let count = pipeline.flux().signal(0_i32);
    let binding = RenderBinding::new("Clicked 0 times".to_string());

    // The generation slot and the patch channel: the handles the patch
    // control drives and the subsecond handler fires.
    let generation = Rc::new(Cell::new(0_u32));
    let channel = PatchChannel::new();

    let gen_reader = Rc::clone(&generation);
    let gen_writer = Rc::clone(&generation);
    let gen_binding = binding.clone();
    let patch_fire = channel.clone();
    let simulate_patch: Rc<dyn Fn()> = Rc::new(move || {
        // The patch arrives: swap the generation, wake the loop. The
        // counter never notices.
        gen_writer.set(1);
        patch_fire.fire();
    });

    // The view generation, wrapped in `subsecond::call` by `mount_hot`.
    let mut hot = alacer::hot::mount_hot(&mut pipeline, move || {
        view(
            count,
            &gen_binding,
            gen_reader.get(),
            Rc::clone(&simulate_patch),
        )
    });

    // The flux bridge drives the bound label across generations.
    let label_node = bound_count_label(&pipeline);
    pipeline.flux_mut().bind_value(
        count,
        label_node,
        &binding,
        Change::LAYOUT.union(Change::PAINT),
        |n: &i32| format!("Clicked {n} times"),
    );

    let mut app = AlacerApp::new(
        pipeline,
        "{{project-name}}",
        (360.0, 240.0),
        backend_choice(),
    );
    app.set_patch_hook(Box::new(move |pipeline| {
        hot.regenerate(pipeline);
    }));
    alacer::hot::register_patch_handler(&channel);

    if let Err(error) = app.with_patch_channel(channel).run() {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}

/// What a hot patch replaces: the view function. `0` is the shipped UI; `1`
/// stands in for "the code the patcher swapped in" - a different layout and
/// a new widget. A real patch performs the swap at the binary level; the
/// pipeline path is identical.
fn view(
    count: FluxRwSignal<i32>,
    binding: &RenderBinding<String>,
    generation: u32,
    simulate_patch: Rc<dyn Fn()>,
) -> ViewNode {
    let binding = binding.clone();
    let increment = move || {
        // One write batch per click. The same signal serves every
        // generation - state outlives patches.
        Flux::batch_of(|| {
            let current = count.try_get_untracked().unwrap_or_default();
            count.set(current + 1);
        });
    };
    match generation {
        0 => rsx! {
            column { gap: 12.0, padding: 16.0,
                label { binding: binding }
                button { text: "Increment", on_click: increment }
                button { text: "Simulate patch", on_click: move || simulate_patch() }
            }
        },
        _ => rsx! {
            column { gap: 8.0, padding: 24.0,
                label { binding: binding }
                label { text: "patched layout — same signal, same count" }
                button { text: "Still incrementing", on_click: increment }
            }
        },
    }
}

/// The arena node of the bound count label: the first Label-role node whose
/// resolved name starts with "Clicked".
fn bound_count_label(pipeline: &alacer::PassPipeline) -> alacer::core::NodeId {
    let arena = pipeline.arena();
    let mut found = None;
    arena.for_each_pre_order(&mut |id, slot| {
        if found.is_none()
            && slot.widget().role() == alacer::core::Role::Label
            && slot.widget().label().resolve().starts_with("Clicked")
        {
            found = Some(id);
        }
    });
    found.expect("the view mounted a bound count label")
}

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}
