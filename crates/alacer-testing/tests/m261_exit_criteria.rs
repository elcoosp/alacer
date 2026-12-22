#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M261 exit criteria (ADR-0260): the allocation ledger extended to the
//! animation, i18n and multi-window warm frames.
//!
//! The M84 suite pins a static UI's idle tick and the interaction suites price
//! a keystroke. This suite prices the three paths the A7 warm-frame sentence
//! had never been measured on, each in its steady state:
//!
//! 1. **animation** - the M251 timeline advancing a running tween and spring,
//!    each report applied through the mutate seam. The timeline's report
//!    buffer and the apply are exactly zero (`Timeline::tick_into` reuses one
//!    frame); the pipeline's repaint of a genuinely changing value is the one
//!    inherent allocation class, bounded and fully freed within the frame.
//! 2. **i18n** - a mixed-script plural message formatted every frame into one
//!    reused buffer, over the paragraph the cold build laid out. Formatting
//!    and the settled tick are exactly zero; the ICU adapter's resolved rules
//!    and decimal text are reused, not rebuilt.
//! 3. **multi-window** - two windows over one flux, ticking in one loop. The
//!    steady-state loop is exactly zero; the warm-up pays the pipelines'
//!    one-time lazy initialization, never the measured window.
//!
//! Every beat runs the real pipeline (A4) and the tree's own answer is
//! asserted, so a priced path is proven to be real work, never a silent
//! no-op. One ledger at a time (dhat's own rule): the three tests take turns
//! on [`SERIAL`], because the counters are process-wide.

use std::sync::Arc;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use alacer_a11y::AccessKitSink;
use alacer_core::animation::{
    AnimatedProperty, AnimatedValue, Animation, Spring, Timeline, TimelineFrame,
};
use alacer_core::arena::NodeId;
use alacer_core::color::Color;
use alacer_core::flux::Flux;
use alacer_core::geom::{Point, Rect, Size};
use alacer_core::l10n::{Arguments, Locale, MessageCatalog};
use alacer_core::passes::PassPipeline;
use alacer_core::scene::{PaintCtx, Quad};
use alacer_core::style::{MeasureSpec, Size2, Style};
use alacer_core::time::ManualClock;
use alacer_core::widget::{LabelSource, Role, Widget};
use alacer_layout::LayoutHost;
use alacer_render::SceneJournalImpl;
use alacer_testing::TestHarness;
use alacer_testing::alloc::{Alloc, AllocationGuard};
use alacer_text::{ThreadLocalMeasurer, ThreadLocalTextSeam};
use alacer_widgets::{BoxedWidget as _, Column, Label};

// The ledger's hook (§A7): the framework never installs the allocator - the
// test binary does, at its own top level, exactly the M84 suite's shape.
#[global_allocator]
static LEDGER: Alloc = Alloc;

/// The viewport every beat runs at (the M84 suite's own shape, smaller).
const VIEWPORT: (f32, f32) = (480.0, 320.0);

/// One ledger at a time: dhat profiles the process, so the three tests take
/// turns instead of racing each other's counters.
static SERIAL: Mutex<()> = Mutex::new(());

/// Takes the process-wide ledger turn, recovering a poisoned lock (a failed
/// test still releases the next one).
fn serial() -> MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The chip the timeline animates: one color and one scalar offset, painted.
struct Chip {
    color: Color,
    offset: f32,
}

impl Widget for Chip {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Button
    }

    fn label(&self) -> LabelSource {
        LabelSource::text("animated chip")
    }

    fn style(&self) -> Style {
        Style {
            size: Size2 {
                width: Some(96.0),
                height: Some(48.0),
            },
            ..Style::default()
        }
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Fixed(Size::new(96.0, 48.0)))
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        ctx.push_quad(Quad::filled(
            Rect::new(Point::new(0.0, self.offset), ctx.size()),
            self.color,
        ));
    }
}

/// Applies one timeline frame through the mutate seam, requesting the mask
/// only for a write that landed.
fn apply(harness: &mut TestHarness, node: NodeId, frame: &TimelineFrame) {
    for report in &frame.reports {
        let mut guard = harness.pipeline_mut().arena_mut().mutate(node);
        let landed = {
            let widget = guard.widget_mut();
            let Some(chip) = widget.as_any_mut().downcast_mut::<Chip>() else {
                continue;
            };
            match report.value {
                AnimatedValue::Color(color) => {
                    let moved = chip.color != color;
                    chip.color = color;
                    moved
                }
                AnimatedValue::Scalar(offset) => {
                    let moved = (chip.offset - offset).abs() > f32::EPSILON;
                    chip.offset = offset;
                    moved
                }
            }
        };
        if landed {
            guard.request(report.mask);
        }
    }
}

/// Asserts a beat left the heap exactly where it found it.
fn assert_no_growth(
    before: alacer_testing::alloc::AllocStats,
    after: alacer_testing::alloc::AllocStats,
) {
    assert_eq!(
        (before.live_allocs, before.live_bytes),
        (after.live_allocs, after.live_bytes),
        "the warm beats retained heap: {before:?} became {after:?}"
    );
}

#[test]
fn an_animating_frame_reuses_its_buffers_and_balances_its_pipeline_churn() {
    let _turn = serial();

    // (1) The cold build: mount the chip and settle it laid out and painted.
    let mut harness = TestHarness::new(VIEWPORT.0, VIEWPORT.1);
    let root = harness.mount(Column::new().gap(8.0).padding(12.0).boxed());
    let chip = harness.add_child(
        root,
        Chip {
            color: Color::rgb(10, 20, 30),
            offset: 0.0,
        }
        .boxed(),
    );
    harness.settle();

    let clock = ManualClock::new();
    let mut timeline = Timeline::new();
    let _color = timeline.play(
        AnimatedProperty::Color,
        Animation::tween_color(
            Color::rgb(10, 20, 30),
            Color::rgb(200, 100, 50),
            Duration::from_secs(10),
        ),
    );
    let _offset = timeline.play(
        AnimatedProperty::Transform,
        Animation::spring(Spring::new(0.0, 24.0)),
    );
    let vsync = Duration::from_nanos(1_000_000_000 / 60);

    // (2) The warm-up: one reused frame grows its report vector to the widest
    // running set and the pipeline materializes its per-frame buffers. All of
    // it is one-time work, priced before the guard exists.
    let mut frame = TimelineFrame::default();
    for _ in 0..20 {
        clock.advance(vsync);
        timeline.tick_into(&clock, &mut frame);
        apply(&mut harness, chip, &frame);
        let _ = harness.tick();
    }

    // (3) The guard arms here: its counters measure from this instant. Two
    // unpriced frames first let the repaint's per-frame buffers reach their
    // widest set (the first repaint of a two-report frame still grew them);
    // the priced window below starts from that steady state.
    let guard = AllocationGuard::activate();
    for _ in 0..2 {
        clock.advance(vsync);
        timeline.tick_into(&clock, &mut frame);
        apply(&mut harness, chip, &frame);
        let _ = harness.tick();
    }
    let before = guard.stats();
    for beat in 0..10 {
        clock.advance(vsync);

        // The timeline advances into the one reused frame: after warm-up the
        // report buffer never grows, so the beat is exactly zero.
        let ((), timeline_delta) = guard.measure(|| timeline.tick_into(&clock, &mut frame));
        assert!(
            timeline_delta.is_clean(),
            "beat {beat}: the timeline allocated {timeline_delta:?} - tick_into \
             stopped reusing its frame"
        );
        assert!(
            !frame.is_idle(),
            "beat {beat}: the animation was not running - the beat is fake"
        );

        // The mutate seam applies the sampled value: no allocation.
        let ((), apply_delta) = guard.measure(|| apply(&mut harness, chip, &frame));
        assert!(
            apply_delta.is_clean(),
            "beat {beat}: applying the report allocated {apply_delta:?}"
        );

        // The inherent class: a genuinely changing value repaints, and the
        // real pipeline materializes the scene journal, the a11y delta and
        // the pass ledger for that frame. Measured: 14 blocks / 1,492 bytes,
        // every one freed inside the frame (the journal and delta are
        // transient; the scene is an Arc into the cached snapshot). The bound
        // is the measured ceiling with headroom: a regression that doubles
        // the churn trips it, and retained growth trips the net check below.
        let ((), pipeline_delta) = guard.measure(|| {
            let report = harness.tick();
            assert!(
                !report.is_idle(),
                "beat {beat}: the animating frame did no work"
            );
        });
        assert!(
            pipeline_delta.allocations <= 20,
            "beat {beat}: the animating repaint churned beyond its budget: {pipeline_delta:?}"
        );
        assert!(
            pipeline_delta.allocated_bytes <= 2_048,
            "beat {beat}: the animating repaint moved more heap than its named \
             classes hold: {pipeline_delta:?}"
        );
        assert!(
            pipeline_delta.is_balanced(),
            "beat {beat}: the animating repaint retained blocks: {pipeline_delta:?}"
        );
        assert_eq!(
            pipeline_delta.net_bytes(),
            0,
            "beat {beat}: the animating repaint grew the heap: {pipeline_delta:?}"
        );
    }

    // (4) The measured window retained nothing: the timeline's frame capacity
    // was warmed before the guard, and every pipeline block was freed.
    assert_no_growth(before, guard.stats());
}

#[test]
fn a_warm_i18n_frame_formats_and_settles_without_allocating() {
    let _turn = serial();

    // The harness is the assembly site: it installs the text, clipboard and
    // plural-rule seams before anything formats.
    let mut harness = TestHarness::new(VIEWPORT.0, VIEWPORT.1);

    // (1) The cold build: format the mixed-script plural message once (this
    // warms the ICU adapter's resolved rules and the text buffer), mount the
    // paragraph, and settle so the real text seam has shaped every script.
    let locale = Locale::parse("en").expect("en is a locale");
    let catalog = MessageCatalog::new().with(
        "items",
        locale.clone(),
        "{count, plural, one {# 項目} other {# éléments العربية 🎉}}",
    );
    let args = Arguments::new().number("count", 3.0);
    let mut rendered = String::new();
    let miss = catalog.format_into(&locale, "items", &args, &mut rendered);
    assert!(miss.is_none(), "the message resolves");
    assert_eq!(rendered, "3 éléments العربية 🎉");

    let root = harness.mount(Column::new().gap(8.0).padding(12.0).boxed());
    let _label = harness.add_child(root, Label::new(rendered.clone()).boxed());
    harness.settle();
    // Two more settled ticks: the pipeline's cached idle ledger is built on
    // the first consecutive idle tick, not the settle's last working one.
    let _ = harness.tick();
    let _ = harness.tick();

    // The layout is real: the mixed-script paragraph has width and the a11y
    // tree carries the formatted text (A4 - the priced path is the real one).
    let bounds = harness.query(Role::Label).named(&rendered).bounds();
    assert!(bounds.width() > 0.0, "the paragraph laid out: {bounds:?}");
    assert_eq!(
        harness.query(Role::Label).named(&rendered).first().label,
        rendered,
        "the a11y tree carries the formatted message"
    );

    // (2) The guard arms here, then the steady state is measured.
    let guard = AllocationGuard::activate();
    let before = guard.stats();
    for beat in 0..10 {
        // Formatting the same message into the reused buffer: the catalog
        // walks the fallback chain as borrowed slices, parses the selectors
        // lazily, writes the number without a temporary, and the ICU adapter
        // reuses its resolved rules and decimal text.
        let (miss, format_delta) =
            guard.measure(|| catalog.format_into(&locale, "items", &args, &mut rendered));
        assert!(miss.is_none(), "beat {beat}: the message still resolves");
        assert_eq!(rendered, "3 éléments العربية 🎉");
        assert!(
            format_delta.is_clean(),
            "beat {beat}: formatting allocated {format_delta:?} - a buffer or \
             cache stopped being reused"
        );

        // The settled paragraph's tick: the message did not change, so the
        // pipeline is idle and the warm frame is exactly zero.
        let (report, frame_delta) = guard.measure(|| harness.tick());
        assert!(report.is_idle(), "beat {beat}: the settled frame is idle");
        assert!(
            frame_delta.is_clean(),
            "beat {beat}: the warm i18n tick allocated {frame_delta:?}"
        );
    }
    assert_no_growth(before, guard.stats());
}

/// The facade's default pipeline stages, assembled here because
/// `alacer-testing` cannot depend on the facade (ADR-9).
fn test_pipeline(flux: Flux) -> PassPipeline {
    alacer_core::text_seam::install(std::rc::Rc::new(ThreadLocalTextSeam));
    alacer_core::l10n::install_plural_rules(std::rc::Rc::new(alacer_text::l10n::IcuPluralRules));
    PassPipeline::new(
        flux,
        Box::new(LayoutHost::new(Arc::new(ThreadLocalMeasurer))),
        Box::new(SceneJournalImpl::new()),
        Box::new(AccessKitSink::new()),
    )
}

#[test]
fn two_windows_ticking_in_one_loop_hold_a_zero_allocation_steady_state() {
    let _turn = serial();

    // (1) Two windows over one flux: each fork is its own pipeline (its own
    // arena, focus, a11y sink and mask queue) while the signals are shared.
    let flux = Flux::new();
    let mut left = test_pipeline(flux.fork());
    let mut right = test_pipeline(flux.fork());
    let left_root = left.mount_root(Column::new().gap(4.0).boxed());
    let _ = left.add_child(left_root, Label::new("left window").boxed());
    let right_root = right.mount_root(Column::new().gap(4.0).boxed());
    let _ = right.add_child(right_root, Label::new("right window").boxed());
    let viewport = Size::new(VIEWPORT.0, VIEWPORT.1);

    // (2) The warm-up: the two pipelines' one-time lazy initialization
    // (thread-locals, the cached pass ledger, the first glyph runs) is paid
    // before the guard exists. Measured: the last allocation lands within the
    // first ~90 ticks; 200 leaves a wide margin and costs no wall time.
    for _ in 0..200 {
        let _ = left.tick(viewport);
        let _ = right.tick(viewport);
    }

    // (3) The measured loop: both windows tick in one beat, exactly as a
    // winit loop drives them.
    let guard = AllocationGuard::activate();
    let before = guard.stats();
    for beat in 0..100 {
        let ((), delta) = guard.measure(|| {
            let left_report = left.tick(viewport).expect("left window ticks");
            let right_report = right.tick(viewport).expect("right window ticks");
            assert!(
                left_report.is_idle() && right_report.is_idle(),
                "beat {beat}: the settled windows are idle"
            );
        });
        assert!(
            delta.is_clean(),
            "beat {beat}: the two-window loop allocated {delta:?} in its steady state"
        );
    }
    assert_no_growth(before, guard.stats());
}
