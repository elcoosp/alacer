//! The 100k-node stress workload (M255): one documented tree shape, the
//! budgets measured over it, and the host fingerprint every number carries.
//!
//! The shape is exact, not approximate: a root column holds
//! [`STRESS_SECTIONS`] fixed-size sections, each holding
//! [`STRESS_LEAVES_PER_SECTION`] label leaves, so the arena holds exactly
//! [`STRESS_NODES`] live nodes (100,000). The sections are fixed-size (the
//! W1 workhorse shape, architecture §8.2 item 4): leaf churn stays inside
//! its section, which is what makes an incremental relayout cheaper than a
//! full rebuild.
//!
//! The measurements are wall-clock medians over a small frame set, on
//! whatever host runs them:
//!
//! - **W1** — incremental relayout of a ~10% style churn against a full
//!   relayout of the same tree; the ratio is the milestone's budget.
//! - **arena** — building the tree, the pre-order walk, and draining a
//!   section's propagated masks.
//!
//! Absolute numbers are host-scoped: [`StressReport`] carries the host
//! identity and a fingerprint derived from it, and the milestone's ADR
//! records the numbers beside that host, never as the rig's.

use alacer_core::arena::{Arena, NodeId};
use alacer_core::events::{MouseButton, PointerEvent};
use alacer_core::geom::{Point, Size};
use alacer_core::mask::Change;
use alacer_core::passes::{DegradationStep, LayoutEngine};
use alacer_core::scene::{PaintCtx, Quad};
use alacer_core::style::{MeasureFn, MeasureSpec, Style, TextSpec};
use alacer_core::widget::{LabelSource, Role, Widget};
use alacer_inspect::CausalRecorder;
use alacer_layout::LayoutHost;
use alacer_widgets::Label;
use rustc_hash::FxHasher;
use std::hash::Hasher;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::TestHarness;

/// Sections (fixed-size columns) under the root.
pub const STRESS_SECTIONS: usize = 271;

/// Label leaves in each section.
pub const STRESS_LEAVES_PER_SECTION: usize = 368;

/// The exact live-node count: root + sections + leaves = 100,000.
pub const STRESS_NODES: usize = 1 + STRESS_SECTIONS + STRESS_SECTIONS * STRESS_LEAVES_PER_SECTION;

/// Frames the W1 medians are taken over.
pub const STRESS_FRAMES: usize = 8;

/// Sections churned per frame: 27 × 368 = 9,936 leaves, ~10% of the tree.
pub const STRESS_CHURN_SECTIONS: usize = 27;

/// The viewport the stress layout runs against.
pub const STRESS_VIEWPORT: Size = Size::new(800.0, 600.0);

/// Fixed-size stand-in measurer: the workload isolates the layout engine,
/// not the shaper (every leaf measures identically, so the cache hits).
struct FixedMeasure;

impl MeasureFn for FixedMeasure {
    fn measure(&self, _spec: &TextSpec, _max: Option<f32>) -> Size {
        Size::new(40.0, 18.0)
    }
}

/// The root column.
struct StressColumn;

impl Widget for StressColumn {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Container
    }

    fn label(&self) -> LabelSource {
        LabelSource::text("stress column")
    }

    fn style(&self) -> Style {
        Style::column()
    }
}

/// A fixed-size section: its box does not depend on its children, so leaf
/// churn inside it never invalidates the outer tree.
struct StressSection;

impl Widget for StressSection {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Container
    }

    fn label(&self) -> LabelSource {
        LabelSource::text("stress section")
    }

    fn style(&self) -> Style {
        Style {
            size: alacer_core::style::Size2 {
                width: Some(780.0),
                height: Some(580.0),
            },
            ..Style::column()
        }
    }
}

/// A label leaf whose style churns through a shared cell.
struct StressLeaf {
    cell: Arc<Mutex<Style>>,
}

impl Widget for StressLeaf {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Label
    }

    fn label(&self) -> LabelSource {
        LabelSource::text("stress leaf")
    }

    fn style(&self) -> Style {
        self.cell.lock().expect("style cell").clone()
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Text(TextSpec {
            text: "Item".to_string(),
            font_id: 0,
            font_size: 14.0,
        }))
    }
}

/// The built stress tree: arena, root, sections, leaves, and the leaves'
/// style cells.
pub struct StressTree {
    /// The arena holding the tree.
    pub arena: Arena,
    /// The root node.
    pub root: NodeId,
    /// The section nodes.
    pub sections: Vec<NodeId>,
    /// The leaf nodes, in section order.
    pub leaves: Vec<NodeId>,
    /// The leaves' churnable style cells, in section order.
    pub cells: Vec<Arc<Mutex<Style>>>,
}

/// Builds the exact 100k-node tree.
///
/// # Panics
///
/// Panics if a just-attached child cannot be read back from its section
/// (an arena invariant, not a runtime condition).
#[must_use]
pub fn build_tree() -> StressTree {
    let mut arena = Arena::new();
    let root = arena.set_root(Box::new(StressColumn));
    let mut sections = Vec::with_capacity(STRESS_SECTIONS);
    let mut leaves = Vec::with_capacity(STRESS_SECTIONS * STRESS_LEAVES_PER_SECTION);
    let mut cells = Vec::with_capacity(STRESS_SECTIONS * STRESS_LEAVES_PER_SECTION);
    for _ in 0..STRESS_SECTIONS {
        let section = arena.add_child(root, Box::new(StressSection));
        sections.push(section);
        for _ in 0..STRESS_LEAVES_PER_SECTION {
            let cell = Arc::new(Mutex::new(Style::default()));
            arena.add_child(
                section,
                Box::new(StressLeaf {
                    cell: Arc::clone(&cell),
                }),
            );
            let leaf = *arena.children(section).last().expect("attached");
            leaves.push(leaf);
            cells.push(cell);
        }
    }
    StressTree {
        arena,
        root,
        sections,
        leaves,
        cells,
    }
}

/// Mounts the exact 100k-node tree through the headless harness (the real
/// pipeline) and returns the root; the tree is not ticked here.
pub fn mount_tree(harness: &mut TestHarness) -> NodeId {
    let root = harness.mount(Box::new(StressColumn));
    for _ in 0..STRESS_SECTIONS {
        let section = harness.add_child(root, Box::new(StressSection));
        for _ in 0..STRESS_LEAVES_PER_SECTION {
            let cell = Arc::new(Mutex::new(Style::default()));
            let _ = harness.add_child(section, Box::new(StressLeaf { cell }));
        }
    }
    root
}

/// The host a measurement ran on: identity fields plus a 16-hex fingerprint
/// of them. The fingerprint is FxHash-64 over the joined fields (the stress
/// suite's own mint); the benchmark corpus's sha256 fingerprint lives in
/// `benchmarks/rig.json` and is a different mint over the same basis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostFingerprint {
    /// Operating system and release.
    pub os: String,
    /// Machine architecture.
    pub arch: String,
    /// CPU model string, or `unknown` where the platform has no reading.
    pub cpu_model: String,
    /// Logical CPU count.
    pub cpu_count: usize,
    /// The 16-hex fingerprint of `os|arch|cpu_model|cpu_count`.
    pub fingerprint: String,
}

impl HostFingerprint {
    /// Reads this host's identity.
    #[must_use]
    pub fn detect() -> Self {
        let os = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
        let arch = std::env::consts::ARCH.to_string();
        let cpu_model = cpu_model();
        let cpu_count = std::thread::available_parallelism().map_or(0, std::num::NonZeroUsize::get);
        let basis = format!("{os}|{arch}|{cpu_model}|{cpu_count}");
        let mut hasher = FxHasher::default();
        hasher.write(basis.as_bytes());
        let fingerprint = format!("{:016x}", hasher.finish());
        Self {
            os,
            arch,
            cpu_model,
            cpu_count,
            fingerprint,
        }
    }
}

/// The CPU model string: `/proc/cpuinfo` on Linux, `sysctl` on macOS, the
/// environment on Windows, `unknown` elsewhere. Never invented.
fn cpu_model() -> String {
    if cfg!(target_os = "linux") {
        if let Ok(text) = std::fs::read_to_string("/proc/cpuinfo") {
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("model name")
                    && let Some(value) = rest.split(':').nth(1)
                {
                    return value.trim().to_string();
                }
            }
        }
    } else if cfg!(target_os = "macos") {
        if let Ok(out) = std::process::Command::new("sysctl")
            .args(["-n", "machdep.cpu.brand_string"])
            .output()
        {
            let model = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !model.is_empty() {
                return model;
            }
        }
    } else if let Ok(model) = std::env::var("PROCESSOR_IDENTIFIER") {
        return model;
    }
    "unknown".to_string()
}

/// What one stress run measured, every number host-scoped.
#[derive(Debug)]
pub struct StressReport {
    /// Live nodes in the tree (the exact 100k).
    pub nodes: usize,
    /// The host that measured.
    pub host: HostFingerprint,
    /// Building the 100k tree.
    pub arena_build: Duration,
    /// The pre-order walk over 100k nodes.
    pub arena_walk: Duration,
    /// Draining one section's propagated masks.
    pub arena_masks: Duration,
    /// Median full relayout of the 100k tree.
    pub layout_full: Duration,
    /// Median incremental relayout of a ~10% churn.
    pub layout_incremental: Duration,
    /// `layout_full / layout_incremental` (W1 at 100k).
    pub w1_ratio: f64,
}

impl std::fmt::Display for StressReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "M255 stress @ {} nodes ({} {} / {} / {} cpus, fp {}): \
             arena build {:?}, walk {:?}, masks {:?}; \
             layout full {:?}, incremental {:?}, W1 {:.2}×",
            self.nodes,
            self.host.os,
            self.host.arch,
            self.host.cpu_model,
            self.host.cpu_count,
            self.host.fingerprint,
            self.arena_build,
            self.arena_walk,
            self.arena_masks,
            self.layout_full,
            self.layout_incremental,
            self.w1_ratio,
        )
    }
}

/// The median of a set of durations (sorts in place).
fn median(samples: &mut [Duration]) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

/// Marks the named sections' leaves style-churned and LAYOUT-dirty;
/// returns the dirty map the engine consumes.
fn churn(
    tree: &mut StressTree,
    sections: impl Iterator<Item = usize>,
    frame: usize,
) -> rustc_hash::FxHashMap<NodeId, Change> {
    let grow = alacer_core::num::usize_to_f32(frame % 4) / 2.0;
    let mut dirty = rustc_hash::FxHashMap::default();
    for section in sections {
        let start = section * STRESS_LEAVES_PER_SECTION;
        for idx in start..start + STRESS_LEAVES_PER_SECTION {
            *tree.cells[idx].lock().expect("style cell") = Style {
                grow,
                ..Style::default()
            };
            let leaf = tree.leaves[idx];
            let mut guard = tree.arena.mutate(leaf);
            guard.request(Change::LAYOUT);
            dirty.insert(leaf, Change::LAYOUT);
        }
    }
    dirty
}

/// Every node STRUCTURE-dirty: the full-relayout dirty map.
fn everything_dirty(tree: &StressTree) -> rustc_hash::FxHashMap<NodeId, Change> {
    tree.sections
        .iter()
        .chain(tree.leaves.iter())
        .map(|id| (*id, Change::STRUCTURE))
        .chain(std::iter::once((tree.root, Change::STRUCTURE)))
        .collect()
}

/// Runs the 100k stress workload: the arena operations, then the W1 pair.
///
/// This is the milestone's one heavy test (a few seconds in the debug test
/// profile, documented in ADR-0227). Every number is a wall-clock median on
/// this host and is reported with its fingerprint.
///
/// # Panics
///
/// Panics if the tree is not exactly 100k nodes, the walk misses one, or the
/// layout engine refuses a frame (all test invariants).
#[must_use]
pub fn run() -> StressReport {
    let host = HostFingerprint::detect();

    let began = Instant::now();
    let mut tree = build_tree();
    let arena_build = began.elapsed();
    assert_eq!(tree.arena.len(), STRESS_NODES, "the tree is exactly 100k");

    let began = Instant::now();
    let mut walked = 0_usize;
    tree.arena.for_each_pre_order(&mut |_, _| walked += 1);
    let arena_walk = began.elapsed();
    assert_eq!(walked, STRESS_NODES, "the walk visits exactly 100k nodes");

    // Masks: dirty one section and drain the propagated bits.
    for idx in 0..STRESS_LEAVES_PER_SECTION {
        let mut guard = tree.arena.mutate(tree.leaves[idx]);
        guard.request(Change::LAYOUT);
    }
    let began = Instant::now();
    let masks = tree.arena.take_masks(Change::ALL);
    let arena_masks = began.elapsed();
    assert!(!masks.is_empty(), "the drain answers the dirty path");

    // Incremental: one persistent engine, ~10% churn per frame.
    let mut incremental = LayoutHost::new(Arc::new(FixedMeasure));
    let initial = everything_dirty(&tree);
    incremental
        .sync_and_layout(&mut tree.arena, tree.root, &initial, STRESS_VIEWPORT)
        .expect("initial layout");
    let mut incremental_times = Vec::with_capacity(STRESS_FRAMES);
    for frame in 0..STRESS_FRAMES {
        let first = (frame * STRESS_CHURN_SECTIONS) % STRESS_SECTIONS;
        let dirty = churn(
            &mut tree,
            (0..STRESS_CHURN_SECTIONS).map(|offset| (first + offset) % STRESS_SECTIONS),
            frame,
        );
        let began = Instant::now();
        incremental
            .sync_and_layout(&mut tree.arena, tree.root, &dirty, STRESS_VIEWPORT)
            .expect("incremental frame");
        incremental_times.push(began.elapsed());
    }

    // Full: a fresh engine and every node dirty, per frame.
    let mut full_tree = build_tree();
    let all_dirty = everything_dirty(&full_tree);
    let mut full_times = Vec::with_capacity(STRESS_FRAMES);
    for _ in 0..STRESS_FRAMES {
        let mut host = LayoutHost::new(Arc::new(FixedMeasure));
        let began = Instant::now();
        host.sync_and_layout(
            &mut full_tree.arena,
            full_tree.root,
            &all_dirty,
            STRESS_VIEWPORT,
        )
        .expect("full relayout");
        full_times.push(began.elapsed());
    }

    let layout_full = median(&mut full_times);
    let layout_incremental = median(&mut incremental_times);
    let w1_ratio =
        layout_full.as_secs_f64() / layout_incremental.as_secs_f64().max(f64::MIN_POSITIVE);

    StressReport {
        nodes: STRESS_NODES,
        host,
        arena_build,
        arena_walk,
        arena_masks,
        layout_full,
        layout_incremental,
        w1_ratio,
    }
}

// ---------------------------------------------------------------------------
// The degradation ladder at 100k
// ---------------------------------------------------------------------------

/// The budget-blower: sleeps inside paint, then fills its box with one quad
/// (the paint extent stays real, so its damage rides the ladder like any
/// widget's).
struct SlowPaint {
    millis: u64,
}

impl Widget for SlowPaint {
    fn role(&self) -> Role {
        Role::Container
    }

    fn label(&self) -> LabelSource {
        LabelSource::text("slow paint")
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        std::thread::sleep(Duration::from_millis(self.millis));
        ctx.push_quad(Quad::filled(
            alacer_core::geom::Rect::new(Point::new(0.0, 0.0), ctx.size()),
            alacer_core::color::Color::new(0x40, 0x80, 0xC0, 0xFF),
        ));
    }

    fn style(&self) -> Style {
        Style {
            size: alacer_core::style::Size2 {
                width: Some(64.0),
                height: Some(64.0),
            },
            ..Style::default()
        }
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// Drives every ladder rung at 100k and returns the rungs the inspector's
/// frame journal recorded, in order: input (`DropInput`), paint
/// (`ForceFullPaint`), a11y (`SkipA11y`), then the clean recovery frame
/// (`None`).
///
/// The 100k sections are the milestone's exact shape (the slow widget and
/// label ride beside them). The budget is deliberately small (100 µs) so a
/// short storm and the deliberate 5 ms paint blow it deterministically on any
/// machine; the storm's remainder drains on the following frames, never a
/// lost event.
///
/// # Panics
///
/// Panics if the storm's remainder never drains, or if the frame journal is
/// empty when a rung is read (test invariants).
#[must_use]
pub fn ladder_rungs_at_100k() -> Vec<DegradationStep> {
    let _lock = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(320.0, 240.0);
    // The slow widget and label ride at the top of the root column, inside
    // the viewport, so the paint actually reaches them; the 100k sections
    // follow.
    let root = harness.mount(Box::new(StressColumn));
    let slow = harness.add_child(root, Box::new(SlowPaint { millis: 5 }) as Box<dyn Widget>);
    let label = harness.add_child(root, Box::new(Label::new("First")) as Box<dyn Widget>);
    for _ in 0..STRESS_SECTIONS {
        let section = harness.add_child(root, Box::new(StressSection));
        for _ in 0..STRESS_LEAVES_PER_SECTION {
            let cell = Arc::new(Mutex::new(Style::default()));
            let _ = harness.add_child(section, Box::new(StressLeaf { cell }));
        }
    }
    harness.settle();

    let recorder = CausalRecorder::new("m255-ladder");
    harness
        .pipeline_mut()
        .set_observer(Box::new(recorder.clone_handle()));
    harness
        .pipeline_mut()
        .set_frame_budget(Some(Duration::from_micros(100)));

    // The rung the journal's latest frame recorded.
    let journaled = |recorder: &CausalRecorder| -> DegradationStep {
        recorder
            .frames()
            .last()
            .expect("the journal holds the frame")
            .summary
            .degradation_step
    };

    let mut phases = Vec::new();

    // Rung 1: input. A short storm the frame cannot afford in its input
    // share; the remainder stays queued.
    for index in 0..128_u32 {
        let x = alacer_core::num::u32_to_f32(index % 200);
        harness.queue_pointer(PointerEvent::Down {
            position: Point::new(x, 10.0),
            button: MouseButton::Left,
            click_count: 1,
        });
        harness.queue_pointer(PointerEvent::Up {
            position: Point::new(x, 10.0),
            button: MouseButton::Left,
        });
    }
    harness.tick();
    phases.push(journaled(&recorder));
    let mut drained = 0;
    for _ in 0..50 {
        harness.tick();
        drained += 1;
        if harness.counters().events_routed >= 256 {
            break;
        }
    }
    assert!(
        harness.counters().events_routed >= 256,
        "the postponed remainder routed ({drained} frames)"
    );

    // The storm's frames armed a tiny budget; the rungs below are the
    // documented 2 ms test budget (the 100k a11y pass fits it, the 5 ms
    // deliberate paint does not).
    harness
        .pipeline_mut()
        .set_frame_budget(Some(Duration::from_millis(2)));
    // Settle the input phase's own paint/a11y residue before the next rung.
    for _ in 0..4 {
        if harness.tick().is_idle() {
            break;
        }
    }

    // Rung 3: paint. A partial frame whose paint blows the budget presents
    // one full frame instead of region bookkeeping.
    let mut guard = harness.pipeline_mut().arena_mut().mutate(slow);
    guard.request(Change::PAINT);
    drop(guard);
    harness.tick();
    phases.push(journaled(&recorder));

    // The a11y rung: a dirty label delta due on a frame already past the
    // halfway line defers its dirty updates one frame.
    let mut guard = harness.pipeline_mut().arena_mut().mutate(label);
    guard
        .widget_mut()
        .as_any_mut()
        .downcast_mut::<Label>()
        .expect("the label survives the lease")
        .set_text("Second");
    guard.request(Change::LAYOUT.union(Change::PAINT).union(Change::A11Y));
    drop(guard);
    let mut guard = harness.pipeline_mut().arena_mut().mutate(slow);
    guard.request(Change::PAINT);
    drop(guard);
    harness.tick();
    phases.push(journaled(&recorder));

    // The recovery frame: the deferred masks re-queued, the a11y delta lands,
    // no rung fires.
    harness.tick();
    phases.push(journaled(&recorder));

    phases
}
