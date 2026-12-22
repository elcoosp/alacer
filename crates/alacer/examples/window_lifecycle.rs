//! M214: window lifecycle, close interception and state persistence
//! (ADR-0265).
//!
//! The window's position, size, maximized and fullscreen state are loaded
//! from a small file beside the app and restored into its `WindowConfig`
//! before it opens; when it closes, the same state is written back. The
//! first close request is vetoed (the app keeps the window open), the
//! second is accepted and the loop ends.
//!
//! Run with `cargo run -p alacer --example window_lifecycle`.
//! `ALACER_SOFTWARE=1` forces the softbuffer path (VMs, CI, no-GPU machines).

use std::path::{Path, PathBuf};

use alacer::platform::{BackendPreference, CloseRequest, WindowConfig, WindowState};
use alacer::widgets::{BoxedWidget as _, Column, Label};
use alacer::{AppBuilder, pipeline_default};

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}

/// The state file: the framework never picks a location, the app does.
fn state_path() -> PathBuf {
    std::env::temp_dir().join("alacer-window-lifecycle.state")
}

/// Reads a state saved by [`save`]: one `key value...` line per fact.
fn load(path: &Path) -> Option<WindowState> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut state = WindowState::default();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match parts.next()? {
            "size" => {
                let w = parts.next()?.parse().ok()?;
                let h = parts.next()?.parse().ok()?;
                state.size = Some((w, h));
            }
            "position" => {
                let x = parts.next()?.parse().ok()?;
                let y = parts.next()?.parse().ok()?;
                state.position = Some((x, y));
            }
            "maximized" => state.maximized = parts.next()? == "1",
            "fullscreen" => state.fullscreen = parts.next()? == "1",
            _ => {}
        }
    }
    Some(state)
}

/// Writes the persisted half of `state`: the four facts a next run restores.
fn save(path: &Path, state: WindowState) {
    use std::fmt::Write as _;
    let mut text = String::new();
    if let Some((w, h)) = state.size {
        let _ = writeln!(text, "size {w} {h}");
    }
    if let Some((x, y)) = state.position {
        let _ = writeln!(text, "position {x} {y}");
    }
    let _ = writeln!(text, "maximized {}", u8::from(state.maximized));
    let _ = writeln!(text, "fullscreen {}", u8::from(state.fullscreen));
    if let Err(error) = std::fs::write(path, text) {
        eprintln!("alacer: could not save window state: {error}");
    }
}

fn main() {
    let path = state_path();
    let restored = load(&path);
    match &restored {
        Some(state) => println!("restoring window state: {state:?}"),
        None => println!("no saved window state: opening at the configured size"),
    }

    let mut pipeline = pipeline_default();
    let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());
    let _ = pipeline.add_child(
        root,
        Label::new(
            "Close the window once: the close is vetoed. Close it again: the state is saved \
             and the app exits. Reopen it to see the restored size and position.",
        )
        .boxed(),
    );

    let save_path = path.clone();
    let mut first_close = true;
    let result = AppBuilder::new(pipeline)
        .window(
            WindowConfig::default()
                .with_title("Alacer window lifecycle")
                .with_size((520.0, 260.0)),
        )
        // The load hook: the saved state folds into the WindowConfig
        // before the window opens.
        .restore_window_state(move |_identity| restored)
        // The interception hook: keep open once, then accept.
        .on_close_request(move |_identity| {
            if first_close {
                first_close = false;
                println!("close vetoed: close again to save and exit");
                CloseRequest::KeepOpen
            } else {
                CloseRequest::Close
            }
        })
        // The persistence hook: each closing window's state, saved.
        .on_window_state(move |identity, state| {
            println!("window {identity} closing: {state:?}");
            save(&save_path, state);
        })
        .backend(backend_choice())
        .run();

    if let Err(error) = result {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}
