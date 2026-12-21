#![allow(deprecated)]
//! Custom font loading (M242, ADR-0226) driven from the consumer side: the
//! app registers a font file from the host's own font set under a stable
//! family name, declares several faces of it (regular and bold), requests the
//! family, and every label in the window renders in it.
//!
//! The repo ships no font binary, so the demo reads a system font file instead
//! of embedding one (`include_bytes!` of a bundled font would be the same two
//! calls). Both registration doors are shown: bytes for the regular face and
//! a path for the bold one. A host with none of the candidate files still
//! runs, in the system font, and says so.
//!
//! ```sh
//! cargo run -p alacer --example custom_font
//! ```
//!
//! `ALACER_SOFTWARE=1` forces the softbuffer path (VMs, CI, no-GPU machines).

use alacer::pipeline_default;
use alacer::platform::BackendPreference;
use alacer::widgets::{BoxedWidget as _, Column, Label};
use alacer_text::fonts::{FontFace, FontStyle};

/// The app's stable family name: the name every face registers under, never
/// the name inside the file.
const FAMILY: &str = "Alacer Custom Font Demo";

/// Well-known system font files, one per OS, in preference order.
const CANDIDATES: &[&str] = &[
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/System/Library/Fonts/Supplemental/Times New Roman.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "C:\\Windows\\Fonts\\arial.ttf",
    "C:\\Windows\\Fonts\\times.ttf",
];

fn main() {
    // The facade installs the thread's text seam; the registration rides the
    // same thread-local context every widget measures through.
    let mut pipeline = pipeline_default();
    let loaded = register_demo_family();

    let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());
    let _ = pipeline.add_child(root, Label::new("Custom font loading (M242)").boxed());
    let _ = pipeline.add_child(
        root,
        Label::new(if loaded {
            "Every label in this window renders in the registered family."
        } else {
            "No system font file was found: this window renders in the system font."
        })
        .boxed(),
    );
    let _ = pipeline.add_child(
        root,
        Label::new("The quick brown fox jumps over the lazy dog").boxed(),
    );
    let _ = pipeline.add_child(
        root,
        Label::new("Sphinx of black quartz, judge my vow").boxed(),
    );

    if let Err(error) = alacer::run_window(
        pipeline,
        "Alacer custom font",
        (480.0, 240.0),
        backend_choice(),
    ) {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}

/// Registers the demo family from the first available system font file:
/// the regular face from bytes, the bold face from the path, then requests
/// the family. Answers whether the registration landed.
fn register_demo_family() -> bool {
    let Some(path) = CANDIDATES
        .iter()
        .copied()
        .find(|path| std::path::Path::new(path).is_file())
    else {
        return false;
    };
    alacer_text::with_text(|ctx| {
        let Ok(bytes) = std::fs::read(path) else {
            return false;
        };
        let regular = ctx.register_font_bytes(FAMILY, bytes, FontFace::REGULAR);
        let bold = ctx
            .register_font_path(FAMILY, path, FontFace::new(700, FontStyle::Normal))
            .unwrap_or(false);
        let requested = ctx.set_primary_family(Some(FAMILY));
        regular && bold && requested
    })
}

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}
