#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The sysmon app (M298, ADR-0251): a small system monitor with a live
//! Canvas line chart, a virtualized process table and a tray status item.
//!
//! The shared half lives in `examples/sysmon/app.rs` (the data source trait,
//! the seeded synthetic generator, the chart painter, the table and the tray
//! menu model) so the exit suite drives exactly this app headlessly. This
//! file is the window: a timer thread advances the model and fires the patch
//! channel, the hook syncs the chart, the stats line and the table window,
//! and the tray's menu events pause/resume or quit.
//!
//! The process source is synthetic by default (seeded, deterministic, runs
//! everywhere). On macOS, `--real` reads the OS's process list through `ps`
//! (no new dependency); elsewhere the flag falls back honestly.
//!
//! ```sh
//! cargo run -p alacer --example sysmon
//! cargo run -p alacer --example sysmon -- --real
//! cargo run -p alacer --example sysmon -- --headless
//! cargo run -p alacer --example sysmon --features tray   # the live status item
//! ```
//!
//! `ALACER_SOFTWARE=1` forces the softbuffer path (VMs, CI, no-GPU machines).

#[path = "sysmon/app.rs"]
mod sysmon;

use std::rc::Rc;
use std::time::Duration;

use alacer::pipeline_default;
use alacer::platform::{AlacerApp, BackendPreference, PatchChannel};
use alacer_core::geom::Size;
use alacer_core::passes::PassPipeline;

/// The window's logical viewport.
const VIEWPORT: Size = Size::new(640.0, 620.0);
/// The timer's period: ten samples a second.
const TICK: Duration = Duration::from_millis(100);
/// The headless beat's frame count (deterministic, no sleeps).
const BEAT_FRAMES: usize = 60;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let headless = args.iter().any(|arg| arg == "--headless");
    let real = args.iter().any(|arg| arg == "--real");
    let channel = PatchChannel::new();
    let mut pipeline = pipeline_default();
    let wake = {
        let channel = channel.clone();
        Rc::new(move || channel.fire()) as Rc<dyn Fn()>
    };
    let mut app_handles = sysmon::Sysmon::mount(
        &mut pipeline,
        sysmon::source_for(sysmon::SEED, real),
        Some(wake),
    );

    if headless {
        run_headless(&mut pipeline, &mut app_handles);
        return;
    }

    // The live tray leg: the model is always built; the status item itself
    // needs the `tray` feature (the feature-less build says so and runs on).
    #[cfg(feature = "tray")]
    let mut tray = TrayLeg::show();
    #[cfg(not(feature = "tray"))]
    let mut tray: Option<()> = {
        eprintln!(
            "sysmon: tray model built ({} entries); enable the `tray` feature for the live status item",
            sysmon::tray_menu(false).len(),
        );
        None
    };

    // The timer: one tick advances the shared model from off-thread and
    // fires the patch channel; the hook does the pipeline-side writes on
    // the main thread (the dashboard's shape). While paused the advance is
    // a no-op, so the fired patch settles into an idle frame: no repaint.
    let ticker_model = app_handles.model();
    let ticker_channel = channel.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(TICK);
            let _ = ticker_model.lock().expect("sysmon state").advance();
            ticker_channel.fire();
        }
    });

    let mut app = AlacerApp::new(
        pipeline,
        "Alacer sysmon",
        (VIEWPORT.width, VIEWPORT.height),
        backend_choice(),
    );
    app.set_patch_hook(Box::new(move |pipeline| {
        #[cfg(feature = "tray")]
        if let Some(tray) = tray.as_mut() {
            tray.poll(&app_handles);
        }
        #[cfg(not(feature = "tray"))]
        let _ = &mut tray;
        app_handles.sync(pipeline);
    }));
    if let Err(error) = app.with_patch_channel(channel).run() {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}

#[cfg(feature = "tray")]
struct TrayLeg {
    host: alacer_platform::TrayHost,
}

#[cfg(feature = "tray")]
impl TrayLeg {
    fn show() -> Option<Self> {
        let mut host = alacer_platform::TrayHost::new();
        match host.show(&sysmon::tray_config(false)) {
            Ok(()) => Some(Self { host }),
            Err(error) => {
                eprintln!("sysmon: tray unavailable: {error}");
                None
            }
        }
    }

    fn poll(&mut self, app: &sysmon::Sysmon) {
        while let Some(event) = self.host.poll_event() {
            let alacer_platform::TrayEvent::Menu(id) = event else {
                continue;
            };
            match sysmon::tray_action(id) {
                Some(sysmon::TrayAction::TogglePause) => {
                    let paused = app.toggle_paused();
                    let _ = self.host.set_menu(&sysmon::tray_menu(paused));
                }
                Some(sysmon::TrayAction::Quit) => std::process::exit(0),
                Some(sysmon::TrayAction::Open) | None => {}
            }
        }
    }
}

/// The headless beat: the same model and the same pipeline for
/// [`BEAT_FRAMES`] deterministic ticks, then the printed facts.
fn run_headless(pipeline: &mut PassPipeline, app: &mut sysmon::Sysmon) {
    for _ in 0..BEAT_FRAMES {
        app.advance();
        app.sync(pipeline);
        settle(pipeline);
    }
    let report = pipeline.tick(VIEWPORT).expect("the settled frame");
    let quads = report
        .scene
        .primitives
        .iter()
        .filter(|primitive| matches!(primitive, alacer_core::scene::Primitive::Quad(_)))
        .count();
    let window = app.window();
    let model = app.model();
    let state = model.lock().expect("sysmon state");
    println!(
        "sysmon: {} samples, {} processes, window {}..{} ({} rows), {quads} quads",
        state.cpu_history().len(),
        state.processes().len(),
        window.first(),
        window.end(),
        window.len(),
    );
    assert!(quads > 0, "the chart painted something");
    assert!(
        window.len() < 100,
        "the table mounts a window, not 10k rows"
    );
}

/// Ticks until no pass has work (bounded; the idle contract, A7).
fn settle(pipeline: &mut PassPipeline) {
    for _ in 0..16 {
        let report = pipeline.tick(VIEWPORT).expect("a frame");
        if report.is_idle() {
            return;
        }
    }
    panic!("the pipeline did not settle within 16 frames");
}

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}
