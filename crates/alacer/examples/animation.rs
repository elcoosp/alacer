//! The animation timeline driven from the consumer side (M251, ADR-0206):
//! a click starts a color tween and an offset spring, the timeline advances
//! them from the time seam, and each frame applies exactly the mask the
//! animation asked for through the mutate seam.
//!
//! The beat the example shows: an animation is not a paint hack. It is a
//! value plus an invalidation, sampled from a deterministic clock:
//!
//! - the clock is [`ManualClock`], so the frames are exact and the
//!   frames-to-settle count is the same in every CI run;
//! - [`Timeline::tick`] reads the clock once and answers the union of the
//!   running animations' masks - `PAINT` for the color and the compose
//!   offset, `LAYOUT` for a geometry animation;
//! - the app applies the sampled value through [`WidgetMut`] and requests
//!   the report's mask, so a frame pays only for what moved;
//! - a finished animation reports nothing (the idle contract), and the
//!   loop ends when the timeline is idle.
//!
//! The last beat is the reduced-motion policy: with the OS fact on, the
//! timeline jumps to the end value on the next tick and requests its mask
//! once - no intermediate frame is painted.
//!
//! Run with `cargo run -p alacer --example animation`. The example is
//! headless - the real pass pipeline with the software raster, no window
//! (A4) - and its assertions run on every CI test pass.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use alacer_core::Change;
use alacer_core::animation::{
    AnimatedProperty, AnimatedValue, Animation, Easing, Spring, Timeline, TimelineFrame,
};
use alacer_core::arena::NodeId;
use alacer_core::color::Color;
use alacer_core::events::{EventCtx, PointerEvent};
use alacer_core::geom::{Point, Rect, Size, Vector};
use alacer_core::scene::{PaintCtx, Quad};
use alacer_core::style::{MeasureSpec, Size2, Style};
use alacer_core::time::ManualClock;
use alacer_core::widget::{EventResponse, LabelSource, Role, Widget};
use alacer_testing::TestHarness;
use alacer_widgets::{BoxedWidget as _, Column};

/// The OS's reduced-motion fact in this demo: a plain flag. A real app reads
/// it from [`alacer_core::settings::SettingSeam::reduced_motion`] (or, in a
/// widget, from `PaintCtx::reduced_motion`).
struct SimulatedOs {
    reduced_motion: bool,
}

impl SimulatedOs {
    /// The reduced-motion fact, read the way the setting seam answers it.
    fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }
}

/// The clickable chip: the color and the offset the timeline moves.
struct Chip {
    color: Color,
    offset: Vector,
    clicked: Rc<Cell<bool>>,
}

impl Chip {
    fn new(clicked: Rc<Cell<bool>>) -> Self {
        Self {
            color: Color::rgb(37, 99, 235),
            offset: Vector::new(0.0, 0.0),
            clicked,
        }
    }

    /// The color write: reports whether it moved (the idle-frame rule).
    fn set_color(&mut self, color: Color) -> bool {
        if self.color == color {
            return false;
        }
        self.color = color;
        true
    }

    /// The offset write: reports whether it moved.
    fn set_offset(&mut self, offset: Vector) -> bool {
        if self.offset == offset {
            return false;
        }
        self.offset = offset;
        true
    }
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
            Rect::new(Point::new(self.offset.x, self.offset.y), ctx.size()),
            self.color,
        ));
    }

    fn on_pointer_event(&mut self, _ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        match event {
            PointerEvent::Down { .. } => EventResponse::Handled,
            PointerEvent::Up { .. } => {
                self.clicked.set(true);
                EventResponse::Handled
            }
            _ => EventResponse::Ignored,
        }
    }
}

/// Applies one timeline frame to the chip through the mutate seam: the
/// value write's own mask is requested only when the write landed.
fn apply(harness: &mut TestHarness, node: NodeId, frame: &TimelineFrame) {
    for report in &frame.reports {
        let mut guard = harness.pipeline_mut().arena_mut().mutate(node);
        let landed = {
            let widget = guard.widget_mut();
            let Some(chip) = widget.as_any_mut().downcast_mut::<Chip>() else {
                // Only the chip's reports are applied; another node's
                // report is not this example's business.
                continue;
            };
            match report.value {
                AnimatedValue::Color(color) => chip.set_color(color),
                AnimatedValue::Scalar(offset) => chip.set_offset(Vector::new(0.0, offset)),
            }
        };
        if landed {
            guard.request(report.mask);
        }
    }
}

fn main() {
    let mut harness = TestHarness::new(320.0, 160.0);
    let root = harness.mount(Column::new().gap(8.0).padding(16.0).boxed());
    let clicked = Rc::new(Cell::new(false));
    let chip = harness.add_child(root, Chip::new(Rc::clone(&clicked)).boxed());
    harness.settle();

    // The user's click: the widget records it, the app starts the motion.
    harness.click(Point::new(40.0, 40.0));
    assert!(clicked.get(), "the click reached the chip");

    let clock = ManualClock::new();
    let mut timeline = Timeline::new();
    // The OS fact: motion allowed in this phase.
    timeline.set_reduced_motion(
        SimulatedOs {
            reduced_motion: false,
        }
        .reduced_motion(),
    );
    let color = timeline.play(
        AnimatedProperty::Color,
        Animation::tween_color(
            Color::rgb(37, 99, 235),
            Color::rgb(220, 38, 38),
            Duration::from_millis(240),
        )
        .with_easing(Easing::EaseInOutCubic),
    );
    let offset = timeline.play(
        AnimatedProperty::Transform,
        Animation::spring(Spring::new(0.0, 24.0)),
    );

    // One vsync at 60 Hz: the frame clock the loop drives the seam with.
    let vsync = Duration::from_nanos(1_000_000_000 / 60);

    // The baseline read: the first tick advances nothing.
    let step = timeline.tick(&clock);
    apply(&mut harness, chip, &step);

    let mut frames = 0_usize;
    while !timeline.is_idle() {
        clock.advance(vsync);
        let step = timeline.tick(&clock);
        apply(&mut harness, chip, &step);
        harness.tick();
        frames += 1;
        assert!(frames < 600, "the animation settles");
    }

    println!("animation : {frames} frames to settle at 60 Hz");
    println!(
        "animation : color {:?}, offset {:?}",
        timeline.value(color).and_then(AnimatedValue::color),
        timeline.value(offset).and_then(AnimatedValue::scalar),
    );

    // The next frame is the idle contract: nothing running, nothing asked.
    clock.advance(vsync);
    assert!(
        timeline.tick(&clock).is_idle(),
        "a settled timeline is idle"
    );

    // Reduced motion: the OS fact on, the same motion (a geometry tween this
    // time) completes on the next tick - the end value, one `LAYOUT` ask,
    // then idle. No intermediate frame is ever painted.
    let mut calm = Timeline::new();
    calm.set_reduced_motion(
        SimulatedOs {
            reduced_motion: true,
        }
        .reduced_motion(),
    );
    let geometry = calm.play(
        AnimatedProperty::Geometry,
        Animation::tween_f32(0.0, 100.0, Duration::from_secs(5)),
    );
    let step = calm.tick(&clock);
    assert_eq!(step.changed, Change::LAYOUT, "geometry asks for layout");
    assert!(calm.is_idle(), "reduced motion completes at once");
    assert_eq!(
        calm.value(geometry),
        Some(AnimatedValue::Scalar(100.0)),
        "the end value, never the start"
    );
    println!("animation : reduced motion -> 0 frames, value 100.0");
}
