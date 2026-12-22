//! The notes app (M297, ADR-0261): two windows over one reactive root, async
//! file IO through the M272 bridge, JSON persistence, the M220 menu
//! vocabulary, and a fully named a11y tree.
//!
//! The shared half lives in `examples/notes/app.rs` (the note model and its
//! file, the reactive state, the save/load futures, the main window's list
//! and editor, the separate editor window, the File commands) so the exit
//! suite drives exactly this app headlessly. This file is the two windows:
//! the main window mounts the list, the editor fields and the File menu, the
//! editor window mounts the same draft signals through `Flux::fork`, and the
//! patch hook rebuilds the list when the model moves.
//!
//! ```sh
//! cargo run -p alacer --example notes
//! ALACER_NOTES_PATH=/tmp/notes.json cargo run -p alacer --example notes
//! ```
//!
//! `ALACER_SOFTWARE=1` forces the softbuffer path (VMs, CI, no-GPU machines).

#[path = "notes/app.rs"]
mod app;

use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use alacer::platform::{AlacerApp, BackendPreference, PatchChannel, WinitPlatform};
use alacer::prelude::*;
use alacer::{WindowConfig, pipeline_with_flux};
use alacer_core::events::Key;
use alacer_core::keymap::{Chord, Keymap, install};
use alacer_core::task::{CustomExecutor, Executor, PinnedFuture, PinnedLocalFuture};

fn main() {
    install_executor();

    let flux = Flux::new();
    let notes = app::Notes::new(flux.fork(), app::notes_path());
    notes.seed_demo();

    // Two windows, one reactive root: each pipeline forks the same flux, so
    // the notes and the draft signals are one value in both (ADR-0258).
    let channel = PatchChannel::new();
    let wake = {
        let channel = channel.clone();
        Rc::new(move || channel.fire()) as Rc<dyn Fn()>
    };
    let mut main_pipeline = pipeline_with_flux(flux.fork());
    let mut editor_pipeline = pipeline_with_flux(flux.fork());
    let mut main_window = app::MainWindow::mount(&mut main_pipeline, &notes, Some(wake));
    let _editor_window = app::EditorWindow::mount(&mut editor_pipeline, &notes);

    // The menu vocabulary: the M220 dispatcher bound into the keymap, and a
    // File chord per command (the in-app MenuBar carries the same commands).
    let dispatcher = notes.menu_dispatcher();
    let mut keymap = Keymap::new();
    dispatcher.bind(&mut keymap);
    for (command, letter) in [
        (app::Command::New, 'n'),
        (app::Command::Open, 'o'),
        (app::Command::Save, 's'),
    ] {
        let notes = notes.clone();
        keymap.bind(
            Chord::new(Key::Char(letter)).primary(),
            command.id(),
            move || notes.command(command),
        );
    }
    install(Rc::new(keymap));

    let main_config = WindowConfig::default()
        .with_title(app::MAIN_TITLE)
        .with_size((520.0, 560.0));
    let editor_config = WindowConfig::default()
        .with_title(app::EDITOR_TITLE)
        .with_size((420.0, 320.0))
        .with_position((540.0, 80.0));

    let platform = WinitPlatform::new(main_config.clone(), backend_choice());
    let mut alacer_app = AlacerApp::with_windows(
        [
            (main_config, main_pipeline),
            (editor_config, editor_pipeline),
        ],
        platform,
    );
    // Window 0 only (the app's own rule): rebuild the list when a patch
    // wakes the loop, so a New from the menu appears without waiting for
    // input. The editor window edits itself.
    alacer_app.set_patch_hook(Box::new(move |pipeline| {
        main_window.render(pipeline, &notes);
    }));

    if let Err(error) = alacer_app.with_patch_channel(channel).run_windows() {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}

/// Installs the example's demo executor (once per process).
///
/// No runtime is a workspace dependency (ADR-0235), so the example plugs a
/// minimal one: it polls each spawned future to completion on the calling
/// thread. A production app installs `tokio` (`Executor::init_tokio()`) and
/// the same save/load futures run off the UI thread instead.
fn install_executor() {
    let _ = Executor::init_custom_executor(DemoExecutor);
}

/// The example's executor: completes every task inline.
struct DemoExecutor;

impl CustomExecutor for DemoExecutor {
    fn spawn(&self, future: PinnedFuture<()>) {
        block_on(future);
    }

    fn spawn_local(&self, future: PinnedLocalFuture<()>) {
        block_on(future);
    }

    fn poll_local(&self) {}
}

/// Polls `future` to completion with a no-op waker: the demo's futures are
/// file reads and writes, never parked on an external wake-up.
fn block_on<F: Future>(future: F) -> F::Output {
    let waker = Waker::noop().clone();
    let mut context = Context::from_waker(&waker);
    let mut future: Pin<Box<F>> = Box::pin(future);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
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
