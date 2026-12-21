//! The smallest Alacer app: one signal, one bound label, one button.
//!
//! Run with `cargo run`. `ALACER_SOFTWARE=1` forces the software backend on a
//! machine without a GPU.

use alacer::core::{GetUntracked as _, Set as _};
use alacer::pipeline_default;
use alacer::platform::BackendPreference;
use alacer::prelude::*;
use alacer::widgets::{BoxedWidget as _, Button, Column, Label};
use alacer::{AppBuilder, WindowConfig};

fn main() {
    let result = AppBuilder::new(pipeline_default())
        // The mount closure runs once before the first frame, so wiring that
        // needs node ids (the binding) lives here.
        .mount(|pipeline| {
            let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());

            let count = pipeline.flux().signal(0_i32);
            let binding = RenderBinding::new("Clicked 0 times".to_string());
            let label = pipeline.add_child(root, Label::bound(binding.clone()).boxed());
            let _ = pipeline.add_child(
                root,
                Button::new("Increment")
                    .on_click(move || {
                        // One write batch per click: one layout+paint cycle.
                        Flux::batch_of(|| {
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
                |n: &i32| format!("Clicked {n} times"),
            );
        })
        .window(
            WindowConfig::default()
                .with_title("Alacer counter")
                .with_size((360.0, 200.0)),
        )
        .backend(backend_choice())
        .run();

    if let Err(error) = result {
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
