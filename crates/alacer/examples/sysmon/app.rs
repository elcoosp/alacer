//! The sysmon app's shared half (M298, ADR-0251): the process data source,
//! the metric history the chart paints, the virtualized process table, and
//! the tray menu model.
//!
//! Two consumers mount the same code: the example
//! (`crates/alacer/examples/sysmon.rs`) assembles it behind a window with a
//! timer thread and the live tray leg, and the exit suite
//! (`crates/alacer-testing/tests/m298_exit_criteria.rs`) drives it headlessly
//! through the real pipeline. The app code stays an example (the roadmap row's
//! crate) rather than being promoted into a library: the suite includes this
//! file by path, the way the canon builders are shared from `alacer-widgets`.
//!
//! The data source is a trait with two honest implementations: the seeded
//! synthetic generator (deterministic, runs everywhere) and, on macOS only,
//! `ps` read through `std::process::Command` (no new dependency). Every other
//! OS falls back to the synthetic source and says so.
#![allow(dead_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cmp::Ordering;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use alacer_core::Change;
use alacer_core::arena::NodeId;
use alacer_core::color::Color;
use alacer_core::flux::{FluxRwSignal, RenderBinding};
use alacer_core::geom::{Point, Rect, Size};
use alacer_core::num::{f64_to_f32, u64_to_f32, usize_to_f32};
use alacer_core::passes::PassPipeline;
use alacer_core::scene::{PaintCtx, Quad};
use alacer_platform::tray::{TrayConfig, TrayIcon, TrayItemId, TrayMenu};
use alacer_widgets::{
    BoxedWidget as _, Canvas, Column, Label, VirtualList, VirtualListHandle, VirtualWindow,
};
use reactive_graph::traits::Set as _;

/// The default seed: the synthetic stream is a pure function of it.
pub(crate) const SEED: u64 = 0x5EED_0298;
/// Metric samples the chart keeps (the newest at the end).
pub(crate) const HISTORY: usize = 64;
/// The synthetic process count: the table's virtualization story at scale.
pub(crate) const DEFAULT_ROWS: usize = 10_000;
/// Uniform process-row height.
pub(crate) const ROW_HEIGHT: f32 = 22.0;
/// The process table's viewport (about fifteen rows).
pub(crate) const TABLE_VIEWPORT: f32 = 330.0;
/// The chart surface's width.
pub(crate) const CHART_WIDTH: f32 = 560.0;
/// The chart surface's height.
pub(crate) const CHART_HEIGHT: f32 = 150.0;

/// The tray's "open" item.
pub(crate) const TRAY_OPEN: TrayItemId = TrayItemId::new(1);
/// The tray's pause/resume item.
pub(crate) const TRAY_PAUSE: TrayItemId = TrayItemId::new(2);
/// The tray's quit item.
pub(crate) const TRAY_QUIT: TrayItemId = TrayItemId::new(3);

/// One process row: what the table shows and the chart averages.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ProcessRow {
    /// The process id.
    pub(crate) pid: u32,
    /// The process name (a command path on `ps`).
    pub(crate) name: String,
    /// CPU share, 0..=100.
    pub(crate) cpu: f32,
    /// Resident memory in megabytes.
    pub(crate) memory: f32,
}

/// Where the process rows come from.
///
/// The example ships two: [`SyntheticSource`] everywhere, and [`PsSource`]
/// on macOS. A source that cannot read the OS returns an empty snapshot
/// (the honest absence) instead of inventing rows.
pub(crate) trait ProcessSource: Send {
    /// The source's name for the status line.
    fn name(&self) -> &'static str;
    /// The next snapshot, newest state first.
    fn snapshot(&mut self) -> Vec<ProcessRow>;
}

/// The deterministic generator: a small LCG, one seeded stream.
///
/// The same seed produces the same rows for the same number of snapshots,
/// on every platform and every run — the property the exit suite pins.
pub(crate) struct SyntheticSource {
    rng: Lcg,
    processes: Vec<ProcessRow>,
    frame: u64,
}

impl SyntheticSource {
    /// A source of [`DEFAULT_ROWS`] processes, seeded.
    pub(crate) fn new(seed: u64) -> Self {
        Self::with_rows(seed, DEFAULT_ROWS)
    }

    /// A source of `rows` processes, seeded.
    pub(crate) fn with_rows(seed: u64, rows: usize) -> Self {
        let mut rng = Lcg::new(seed);
        let processes = (0..rows)
            .map(|index| ProcessRow {
                pid: u32::try_from(index)
                    .unwrap_or(u32::MAX)
                    .saturating_add(1000),
                name: format!("proc-{index:05}"),
                cpu: rng.unit() * 40.0,
                memory: rng.unit() * 512.0,
            })
            .collect();
        Self {
            rng,
            processes,
            frame: 0,
        }
    }
}

impl ProcessSource for SyntheticSource {
    fn name(&self) -> &'static str {
        "synthetic"
    }

    fn snapshot(&mut self) -> Vec<ProcessRow> {
        self.frame += 1;
        for process in &mut self.processes {
            process.cpu = (process.cpu * 0.7 + self.rng.unit() * 35.0).clamp(0.0, 100.0);
            process.memory = (process.memory + (self.rng.unit() - 0.5) * 8.0).clamp(0.1, 4096.0);
        }
        let mut rows = self.processes.clone();
        rows.sort_by(|left, right| {
            right
                .cpu
                .partial_cmp(&left.cpu)
                .unwrap_or(Ordering::Equal)
                .then_with(|| left.pid.cmp(&right.pid))
        });
        rows
    }
}

/// The real source: macOS `ps` through [`std::process::Command`], no new
/// dependency. Every other OS has no implementation and the app falls back
/// to the synthetic source.
#[cfg(target_os = "macos")]
pub(crate) struct PsSource;

#[cfg(target_os = "macos")]
impl ProcessSource for PsSource {
    fn name(&self) -> &'static str {
        "ps"
    }

    fn snapshot(&mut self) -> Vec<ProcessRow> {
        let output = std::process::Command::new("ps")
            .env("LC_ALL", "C")
            .args(["-A", "-o", "pid=,comm=,%cpu=,rss="])
            .output();
        let Ok(output) = output else {
            return Vec::new();
        };
        if !output.status.success() {
            return Vec::new();
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let mut rows: Vec<ProcessRow> = text.lines().filter_map(parse_ps_line).collect();
        rows.sort_by(|left, right| {
            right
                .cpu
                .partial_cmp(&left.cpu)
                .unwrap_or(Ordering::Equal)
                .then_with(|| left.pid.cmp(&right.pid))
        });
        rows
    }
}

/// One `ps` line: `pid comm %cpu rss-kb` (the name may hold spaces).
#[cfg(target_os = "macos")]
fn parse_ps_line(line: &str) -> Option<ProcessRow> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    if fields.len() < 4 {
        return None;
    }
    let pid: u32 = fields.first()?.parse().ok()?;
    let cpu: f32 = fields.get(fields.len().checked_sub(2)?)?.parse().ok()?;
    let rss_kb: f64 = fields.last()?.parse().ok()?;
    let name = fields.get(1..fields.len() - 2)?.join(" ");
    Some(ProcessRow {
        pid,
        name,
        cpu,
        memory: f64_to_f32(rss_kb / 1024.0),
    })
}

/// The source the app runs: the real one when asked and available, the
/// synthetic one otherwise (the honest fallback, announced on stderr).
pub(crate) fn source_for(seed: u64, real: bool) -> Box<dyn ProcessSource> {
    if real {
        #[cfg(target_os = "macos")]
        {
            return Box::new(PsSource);
        }
        #[cfg(not(target_os = "macos"))]
        {
            eprintln!(
                "sysmon: real process sampling is implemented for macOS only; \
                 using the synthetic source"
            );
        }
    }
    Box::new(SyntheticSource::new(seed))
}

/// A tiny linear congruential generator (the fuzz scene's shape): the
/// numerical-recipe constants, full 64-bit state.
struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }

    /// A uniform value in `0.0..1.0` from the top 24 bits.
    fn unit(&mut self) -> f32 {
        u64_to_f32(self.next_u64() >> 40) / 16_777_216.0
    }
}

/// The app's state: the source, the chart's two histories, the process
/// snapshot, the pause flag and the generation the views catch up on.
pub(crate) struct SysmonModel {
    source: Box<dyn ProcessSource>,
    cpu: Vec<f32>,
    memory: Vec<f32>,
    processes: Vec<ProcessRow>,
    frame: u64,
    generation: u64,
    paused: bool,
}

impl SysmonModel {
    /// A model over `source`, empty histories, running.
    pub(crate) fn new(source: Box<dyn ProcessSource>) -> Self {
        Self {
            source,
            cpu: vec![0.0; HISTORY],
            memory: vec![0.0; HISTORY],
            processes: Vec::new(),
            frame: 0,
            generation: 0,
            paused: false,
        }
    }

    /// One timer tick: unless paused, take a snapshot, roll the histories
    /// and bump the generation. Returns whether anything moved (paused is
    /// the honest `false`: no write, no repaint).
    pub(crate) fn advance(&mut self) -> bool {
        if self.paused {
            return false;
        }
        let rows = self.source.snapshot();
        let count = rows.len();
        let cpu = if count == 0 {
            0.0
        } else {
            rows.iter().map(|row| row.cpu).sum::<f32>() / usize_to_f32(count)
        };
        let memory = rows.iter().map(|row| row.memory).sum::<f32>();
        self.cpu.rotate_left(1);
        self.memory.rotate_left(1);
        if let Some(last) = self.cpu.last_mut() {
            *last = cpu;
        }
        if let Some(last) = self.memory.last_mut() {
            *last = memory;
        }
        self.processes = rows;
        self.frame = self.frame.saturating_add(1);
        self.generation = self.generation.saturating_add(1);
        true
    }

    /// Pauses or resumes sampling; answers whether the flag moved.
    pub(crate) fn set_paused(&mut self, paused: bool) -> bool {
        if self.paused == paused {
            return false;
        }
        self.paused = paused;
        true
    }

    /// Whether sampling is paused.
    pub(crate) fn paused(&self) -> bool {
        self.paused
    }

    /// The current process snapshot.
    pub(crate) fn processes(&self) -> &[ProcessRow] {
        &self.processes
    }

    /// The CPU history, oldest first.
    pub(crate) fn cpu_history(&self) -> Vec<f32> {
        self.cpu.clone()
    }

    /// The memory history, oldest first.
    pub(crate) fn memory_history(&self) -> Vec<f32> {
        self.memory.clone()
    }

    /// The frames advanced so far.
    pub(crate) fn frame(&self) -> u64 {
        self.frame
    }

    /// The data generation: bumped once per advancing tick.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    /// The source's name for the status line.
    pub(crate) fn source_name(&self) -> &'static str {
        self.source.name()
    }
}

/// The chart's painter: reads the histories at paint time and draws both
/// series (CPU in the accent, total memory muted) over a four-band grid.
pub(crate) fn chart_painter(
    model: Arc<Mutex<SysmonModel>>,
) -> impl for<'ctx> Fn(&mut PaintCtx<'ctx>) {
    move |ctx: &mut PaintCtx<'_>| {
        let (cpu, memory) = {
            let state = model.lock().expect("sysmon state");
            (state.cpu.clone(), state.memory.clone())
        };
        let size = ctx.size();
        let border = ctx.palette().border;
        for band in 1..=3 {
            let y = size.height * usize_to_f32(band) / 4.0;
            ctx.push_quad(Quad::filled(
                Rect::new(Point::new(0.0, y), Size::new(size.width, 1.0)),
                border,
            ));
        }
        let accent = ctx.palette().accent;
        let muted = ctx.palette().text_muted;
        draw_series(ctx, &cpu, size, accent);
        draw_series(ctx, &memory, size, muted);
    }
}

/// One series as a step line: a thin vertical quad between each pair of
/// samples, normalized to the series' own maximum.
fn draw_series(ctx: &mut PaintCtx<'_>, samples: &[f32], size: Size, color: Color) {
    if samples.len() < 2 {
        return;
    }
    let max = samples.iter().copied().fold(0.0_f32, f32::max).max(1.0);
    let plot = (size.height - 8.0).max(1.0);
    let step = size.width / usize_to_f32(samples.len() - 1);
    let mut previous = samples.first().copied().unwrap_or(0.0);
    for (index, value) in samples.iter().enumerate().skip(1) {
        let x = usize_to_f32(index) * step;
        let y0 = plot - (previous / max).clamp(0.0, 1.0) * plot + 4.0;
        let y1 = plot - (value / max).clamp(0.0, 1.0) * plot + 4.0;
        let top = y0.min(y1);
        let height = (y0 - y1).abs().max(1.5);
        ctx.push_quad(Quad::filled(
            Rect::new(Point::new(x - 1.0, top), Size::new(2.0, height)),
            color,
        ));
        previous = *value;
    }
}

/// The tray menu model: open, pause/resume (checked while paused), quit.
pub(crate) fn tray_menu(paused: bool) -> TrayMenu {
    TrayMenu::new()
        .item(TRAY_OPEN, "Open sysmon")
        .check(
            TRAY_PAUSE,
            if paused {
                "Resume sampling"
            } else {
                "Pause sampling"
            },
            paused,
        )
        .separator()
        .item(TRAY_QUIT, "Quit")
}

/// A generated 16 × 16 RGBA status icon (a green disc on transparent).
pub(crate) fn tray_icon() -> TrayIcon {
    const SIDE: usize = 16;
    let mut rgba = vec![0_u8; SIDE * SIDE * 4];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let dx = usize_to_f32(x) - 7.5;
            let dy = usize_to_f32(y) - 7.5;
            if dx * dx + dy * dy <= 6.5 * 6.5 {
                let index = (y * SIDE + x) * 4;
                rgba[index] = 46;
                rgba[index + 1] = 160;
                rgba[index + 2] = 67;
                rgba[index + 3] = 255;
            }
        }
    }
    TrayIcon::from_rgba(rgba, 16, 16).expect("a 16 x 16 RGBA icon")
}

/// The tray's whole model: icon, menu, tooltip and title.
pub(crate) fn tray_config(paused: bool) -> TrayConfig {
    TrayConfig::new(tray_icon(), tray_menu(paused))
        .tooltip("Alacer sysmon")
        .title("sysmon")
}

/// What a tray press means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrayAction {
    /// Bring the dashboard up (a no-op the live leg may grow).
    Open,
    /// Pause or resume sampling.
    TogglePause,
    /// Quit the app.
    Quit,
}

/// Maps a tray item id onto its action (`None` for an id the app does not
/// own).
pub(crate) fn tray_action(id: TrayItemId) -> Option<TrayAction> {
    match id.get() {
        1 => Some(TrayAction::Open),
        2 => Some(TrayAction::TogglePause),
        3 => Some(TrayAction::Quit),
        _ => None,
    }
}

/// The mounted app: the shared model plus the pipeline-side handles the
/// update loop drives.
pub(crate) struct Sysmon {
    model: Arc<Mutex<SysmonModel>>,
    frame_signal: FluxRwSignal<u64>,
    canvas: NodeId,
    table: VirtualListHandle,
    table_node: NodeId,
    synced: u64,
}

impl Sysmon {
    /// Mounts the app under a fresh root and wires the stats binding, the
    /// chart painter and the virtualized table. `wake` is the app's patch
    /// trigger (the table's scroll asks fire it); headless callers pass
    /// `None` and mount the window explicitly through [`Self::sync`].
    pub(crate) fn mount(
        pipeline: &mut PassPipeline,
        source: Box<dyn ProcessSource>,
        wake: Option<Rc<dyn Fn()>>,
    ) -> Self {
        let model = Arc::new(Mutex::new(SysmonModel::new(source)));
        let root = pipeline.mount_root(Column::new().gap(10.0).padding(14.0).boxed());
        let _ = pipeline.add_child(root, Label::new("Alacer sysmon").boxed());

        let stats_binding = RenderBinding::new(String::new());
        let frame_signal = pipeline.flux().signal(0_u64);
        let stats = pipeline.add_child(root, Label::bound(stats_binding.clone()).boxed());
        let stats_model = Arc::clone(&model);
        pipeline.flux_mut().bind_value(
            frame_signal,
            stats,
            &stats_binding,
            Change::PAINT,
            move |_frame: &u64| {
                let telemetry = stats_model.lock().expect("sysmon state");
                let cpu = telemetry.cpu.last().copied().unwrap_or(0.0);
                let memory = telemetry.memory.last().copied().unwrap_or(0.0);
                format!(
                    "{} · CPU {cpu:>5.1}% · MEM {memory:>8.1} MB · {} processes · frame {}",
                    telemetry.source_name(),
                    telemetry.processes().len(),
                    telemetry.frame(),
                )
            },
        );

        let canvas = pipeline.add_child(
            root,
            Canvas::new("CPU and memory history")
                .size(CHART_WIDTH, CHART_HEIGHT)
                .painter(chart_painter(Arc::clone(&model)))
                .boxed(),
        );

        let row_model = Arc::clone(&model);
        let scroll_wake = wake;
        let table = VirtualList::table(0, ROW_HEIGHT, TABLE_VIEWPORT, move |index| {
            process_row(index, &row_model)
        })
        .name("Processes")
        .overscan(2)
        .on_scroll(move || {
            if let Some(wake) = &scroll_wake {
                wake();
            }
        });
        let table_handle = table.handle();
        let table_node = pipeline.add_child(root, table.boxed());
        table_handle.mount_window(pipeline.arena_mut(), table_node);

        Self {
            model,
            frame_signal,
            canvas,
            table: table_handle,
            table_node,
            synced: 0,
        }
    }

    /// Advances the model one tick and writes the frame signal when it
    /// moved. Returns whether it moved (`false` while paused).
    pub(crate) fn advance(&self) -> bool {
        let moved = {
            let mut state = self.model.lock().expect("sysmon state");
            state.advance()
        };
        if moved {
            let frame = self.model.lock().expect("sysmon state").frame();
            self.frame_signal.set(frame);
        }
        moved
    }

    /// The patch hook's body: when the data generation moved, write the
    /// stats signal, repaint the chart and re-mount the table's window. An
    /// unchanged generation is the idle frame (nothing requested).
    pub(crate) fn sync(&mut self, pipeline: &mut PassPipeline) {
        let (generation, frame, rows) = {
            let state = self.model.lock().expect("sysmon state");
            (state.generation(), state.frame(), state.processes().len())
        };
        if generation == self.synced {
            return;
        }
        self.synced = generation;
        self.frame_signal.set(frame);
        {
            let mut guard = pipeline.arena_mut().mutate(self.canvas);
            guard.request(Change::PAINT);
        }
        // The virtual list recycles rows that stay and rebuilds rows that
        // enter; a fresh snapshot changes every row's content, so the
        // window is emptied and mounted again. The pool stays bounded by
        // the viewport at every step.
        self.table.set_row_count(rows);
        self.table.set_row_count(0);
        self.table
            .mount_window(pipeline.arena_mut(), self.table_node);
        self.table.set_row_count(rows);
        self.table
            .mount_window(pipeline.arena_mut(), self.table_node);
    }

    /// Pauses or resumes sampling; answers whether the flag moved.
    pub(crate) fn set_paused(&self, paused: bool) -> bool {
        self.model.lock().expect("sysmon state").set_paused(paused)
    }

    /// Flips the pause flag, answering the new state.
    pub(crate) fn toggle_paused(&self) -> bool {
        let mut state = self.model.lock().expect("sysmon state");
        let next = !state.paused();
        state.set_paused(next);
        next
    }

    /// Whether sampling is paused.
    pub(crate) fn is_paused(&self) -> bool {
        self.model.lock().expect("sysmon state").paused()
    }

    /// The shared model (the timer thread and the tests read it).
    pub(crate) fn model(&self) -> Arc<Mutex<SysmonModel>> {
        Arc::clone(&self.model)
    }

    /// The table's handle.
    pub(crate) fn table(&self) -> VirtualListHandle {
        self.table.clone()
    }

    /// The window the table currently mounts.
    pub(crate) fn window(&self) -> VirtualWindow {
        self.table.window()
    }

    /// The chart canvas's node.
    pub(crate) fn canvas(&self) -> NodeId {
        self.canvas
    }

    /// The table container's node (the mount's parent).
    pub(crate) fn table_node(&self) -> NodeId {
        self.table_node
    }
}

/// One process row: a single label whose columns line up in the default
/// proportional face well enough for a demo, and whose text is rebuilt when
/// the window mounts it.
fn process_row(
    index: usize,
    model: &Arc<Mutex<SysmonModel>>,
) -> Box<dyn alacer_core::widget::Widget> {
    let row = {
        let state = model.lock().expect("sysmon state");
        state.processes().get(index).cloned()
    };
    match row {
        Some(process) => Box::new(Label::new(format!(
            "{:>6}  {:<16.16}  {:>5.1}%  {:>8.1} MB",
            process.pid, process.name, process.cpu, process.memory,
        ))),
        None => Box::new(Label::new(format!("row {index}"))),
    }
}
