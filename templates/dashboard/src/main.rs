//! An operations dashboard: a column layout, theme tokens swapped at
//! runtime, and a chart canvas painting CPU/memory bars from a shared ring
//! of samples.
//!
//! A ticker thread advances the samples and fires the patch channel; the
//! patch hook applies the pending theme and moves the CPU progress bar. The
//! canvas painter reads the samples at paint time.
//!
//! Run with `cargo run`. `ALACER_SOFTWARE=1` forces the software backend.

use alacer::core::geom::{Point, Rect, Size};
use alacer::core::scene::{PaintCtx, Quad};
use alacer::core::theme::{Palette, ThemeSeam};
use alacer::core::Set as _;
use alacer::pipeline_default;
use alacer::platform::{AlacerApp, BackendPreference, PatchChannel};
use alacer::prelude::*;
use alacer::widgets::{BoxedWidget as _, Button, Canvas, Column, Label, Progress, Row};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// One bar pair per slot: oldest left, newest right.
const SLOTS: usize = 24;

/// The midnight token set: every role distinct from the canon's, so a swap
/// visibly repaints every role that did not override a color.
struct Midnight;

impl ThemeSeam for Midnight {
    fn palette(&self) -> Palette {
        Palette {
            surface: Color::rgb(12, 14, 20),
            panel: Color::rgb(22, 26, 36),
            accent: Color::rgb(240, 180, 41),
            accent_pressed: Color::rgb(214, 156, 22),
            selection: Color::rgb(240, 180, 41).with_alpha(72),
            text: Color::rgb(230, 233, 240),
            text_muted: Color::rgb(148, 156, 172),
            border: Color::rgb(58, 64, 82),
            on_accent: Color::rgb(18, 16, 8),
        }
    }

    fn name(&self) -> &'static str {
        "midnight"
    }
}

/// The canon token set under the toggle's other half.
struct Canon;

impl ThemeSeam for Canon {
    fn palette(&self) -> Palette {
        Palette::CANON
    }

    fn name(&self) -> &'static str {
        "canon"
    }
}

/// The shared telemetry: the ticker thread writes, the painter and the hook
/// read. One writer, many readers - the patch channel's own assumption.
struct Samples {
    cpu: Vec<f32>,
    mem: Vec<f32>,
    frame: u64,
}

impl Samples {
    fn new() -> Self {
        Self {
            cpu: vec![0.4; SLOTS],
            mem: vec![0.6; SLOTS],
            frame: 0,
        }
    }

    /// One tick of synthetic telemetry: a wave, no RNG, so a run replays.
    fn advance(&mut self) {
        self.frame += 1;
        let t = self.frame as f32;
        let cpu = (0.48 + 0.22 * (t * 0.21).sin()).clamp(0.05, 1.0);
        let mem = (0.55 + 0.18 * (t * 0.13).sin()).clamp(0.05, 1.0);
        self.cpu.rotate_left(1);
        self.mem.rotate_left(1);
        let last = SLOTS - 1;
        self.cpu[last] = cpu;
        self.mem[last] = mem;
    }

    /// The newest CPU sample, for the bound progress bar.
    fn latest_cpu(&self) -> f32 {
        self.cpu.last().copied().unwrap_or(0.0)
    }
}

/// The chart painter: one bar pair per slot, the CPU bar in the accent and
/// the memory bar in the muted text role - both read from the live tokens.
fn chart_painter(samples: Arc<Mutex<Samples>>) -> impl for<'ctx> Fn(&mut PaintCtx<'ctx>) {
    move |ctx: &mut PaintCtx<'_>| {
        let samples = samples.lock().expect("samples");
        let size = ctx.size();
        let slots = SLOTS as f32;
        let slot_w = size.width / slots;
        let accent = ctx.palette().accent;
        let muted = ctx.palette().text_muted;
        for (index, cpu) in samples.cpu.iter().enumerate() {
            let x = index as f32 * slot_w;
            let cpu_h = cpu * (size.height - 8.0);
            ctx.push_quad(Quad::filled(
                Rect::new(
                    Point::new(x + 1.0, size.height - cpu_h),
                    Size::new(slot_w * 0.42, cpu_h),
                ),
                accent,
            ));
            let mem = samples.mem.get(index).copied().unwrap_or(0.0);
            let mem_h = mem * (size.height - 8.0);
            ctx.push_quad(Quad::filled(
                Rect::new(
                    Point::new(x + 1.0 + slot_w * 0.46, size.height - mem_h),
                    Size::new(slot_w * 0.42, mem_h),
                ),
                muted,
            ));
        }
    }
}

fn main() {
    let mut pipeline = pipeline_default();
    let _ = pipeline.set_theme(Box::new(Midnight));
    let channel = PatchChannel::new();
    let samples = Arc::new(Mutex::new(Samples::new()));
    let dark = Rc::new(Cell::new(true));

    // The layout: a header row, the chart, a bound stat, the theme door.
    let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());
    let header = pipeline.add_child(root, Row::new().gap(12.0).boxed());
    let _ = pipeline.add_child(header, Label::new("ALACER · operations").boxed());
    let _ = pipeline.add_child(
        header,
        Label::new("● LIVE").color(Color::rgb(31, 122, 77)).boxed(),
    );
    let _ = pipeline.add_child(
        root,
        Canvas::new("CPU and memory history")
            .size(448.0, 150.0)
            .painter(chart_painter(Arc::clone(&samples)))
            .boxed(),
    );

    let cpu = pipeline.flux().signal(0.42_f32);
    let cpu_binding = RenderBinding::new(0.42_f32);
    let bar = pipeline.add_child(
        root,
        Progress::bound("CPU", 0.0, 1.0, cpu_binding.clone()).boxed(),
    );
    pipeline.flux_mut().bind_value(
        cpu,
        bar,
        &cpu_binding,
        Change::PAINT,
        |value: &f32| *value,
    );

    let toggle_dark = Rc::clone(&dark);
    let toggle_channel = channel.clone();
    let _ = pipeline.add_child(
        root,
        Button::new("Toggle theme")
            .on_click(move || {
                toggle_dark.set(!toggle_dark.get());
                toggle_channel.fire();
            })
            .boxed(),
    );

    // The frame driver: one patch event per tick, from off-thread - the
    // watcher-thread shape the patch channel documents.
    let ticker_samples = Arc::clone(&samples);
    let ticker_channel = channel.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(50));
            ticker_samples.lock().expect("samples").advance();
            ticker_channel.fire();
        }
    });

    // The hook: one call per patch event. The theme lands only when the flag
    // actually moved; the stat rides the flux bridge.
    let hook_samples = Arc::clone(&samples);
    let hook_dark = Rc::clone(&dark);
    let mut applied_dark = true;
    let mut app = AlacerApp::new(
        pipeline,
        "Alacer operations",
        (480.0, 420.0),
        backend_choice(),
    );
    app.set_patch_hook(Box::new(move |pipeline| {
        let latest = hook_samples.lock().expect("samples").latest_cpu();
        cpu.set(latest);
        let want_dark = hook_dark.get();
        if want_dark != applied_dark {
            applied_dark = want_dark;
            let theme: Box<dyn ThemeSeam> = if want_dark {
                Box::new(Midnight)
            } else {
                Box::new(Canon)
            };
            let _ = pipeline.set_theme(theme);
        }
    }));
    if let Err(error) = app.with_patch_channel(channel).run() {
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
