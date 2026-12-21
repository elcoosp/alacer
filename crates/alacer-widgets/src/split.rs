//! The split-pane tier (M268, ADR-0234): two panes sharing an extent, the
//! divider between them draggable and keyboard-resizable.
//!
//! "Two panes side by side, one resizable" was a vocabulary hole: an app
//! wiring an editor-and-preview, a sidebar and its content, or a mail list
//! beside its reader reached for a [`crate::Row`] with hand-tuned widths and
//! a [`crate::Panel`] as the divider (a panel is a painted surface, not a
//! control: it holds no focus and answers no drag), then re-derived both
//! widths in its own event handler (the framework's layout is not the app's
//! to rewrite, A1). [`Role::Splitter`](alacer_core::widget::Role::Splitter)
//! carries the divider word AccessKit's own `Splitter` role spells, and the
//! three widgets here carry the behaviour: the container that owns the
//! shared ratio ([`SplitPane`]), the two panes that read it
//! ([`SplitPaneChild`]), and the focusable divider that moves it
//! ([`Splitter`]).
//!
//! # The layout rule
//!
//! The split is proportional, and the proportions are flex weights: the
//! first pane grows by `r / (1 - r)` and the second by `1`, both with a
//! zero base size, so the first pane resolves to exactly `r` of the
//! available extent. A ratio change rewrites only the first pane's weight;
//! the second pane's weight is constant, so Taffy redistributes the extent
//! for both and the split stays proportional across a window resize with no
//! second write.
//!
//! The divider is a child of the first pane at its trailing edge, which is
//! what makes a drag reach the layout at all: a widget's mask propagates to
//! its **ancestors**, so the splitter's `LAYOUT` request dirties the first
//! pane, whose [`Widget::style`] reads the new weight; the second pane
//! re-lays out because its remaining space moved. The panes keep their own
//! roles and labels, and the app mounts its content under them exactly as
//! under any container.
//!
//! # The keyboard map
//!
//! While the divider is focused: Left/Right step a horizontal split,
//! Up/Down a vertical one, Home/End jump to the clamped extremes, and Shift
//! multiplies the step by [`Splitter::LARGE_STEP_FACTOR`].

use std::cmp::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};

use alacer_core::color::Color;
use alacer_core::cursor::CursorStyle;
use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState, MouseButton, PointerEvent};
use alacer_core::geom::Point;
use alacer_core::scene::PaintCtx;
use alacer_core::style::{MainAxisAlignment, Size2, Style};
use alacer_core::widget::{
    A11yAction, A11yActions, EventResponse, LabelSource, Role, ScrollOrientation, ValueRange,
    Widget,
};

/// The splitter's default thickness on the main axis, in pixels.
const DEFAULT_THICKNESS: f32 = 6.0;
/// The default ratio step (two percent of the extent).
const DEFAULT_STEP: f32 = 0.02;
/// The largest grow weight the proportional rule hands Taffy: a ratio of
/// exactly one would divide by zero, and one part in a million is the
/// second pane's remaining sliver, below a device pixel on any window.
const MAX_GROW: f32 = 1_000_000.0;

/// The one float equality the widget owns: [`f32::total_cmp`] ordering —
/// `f32::eq` is a lint trap the whole workspace refuses (the slider's
/// discipline, at the split tier).
fn same(a: f32, b: f32) -> bool {
    a.total_cmp(&b) == Ordering::Equal
}

/// The ratio clamped into its domain; a non-finite ask is no ratio at all
/// and lands on the half.
fn sanitized_ratio(ratio: f32) -> f32 {
    if ratio.is_finite() {
        ratio.clamp(0.0, 1.0)
    } else {
        0.5
    }
}

/// The first pane's grow weight for `ratio`: `r / (1 - r)`, capped so a
/// fully-open split stays finite. The second pane's weight is `1`, so the
/// pair resolves to exactly `r`.
fn grow_weight(ratio: f32) -> f32 {
    if ratio <= 0.0 {
        0.0
    } else {
        (ratio / (1.0 - ratio)).min(MAX_GROW)
    }
}

/// Sets one axis (the main axis) of a size pair, leaving the cross axis
/// untouched.
fn set_main(size: &mut Size2, horizontal: bool, value: f32) {
    if horizontal {
        size.width = Some(value);
    } else {
        size.height = Some(value);
    }
}

/// Which axis the split runs along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    /// The panes sit side by side; the divider is a vertical strip.
    #[default]
    Horizontal,
    /// The panes stack; the divider is a horizontal strip.
    Vertical,
}

impl Orientation {
    /// Whether the split runs along the x axis.
    #[must_use]
    pub const fn is_horizontal(self) -> bool {
        matches!(self, Self::Horizontal)
    }

    /// The orientation's `snake_case` word (the wire vocabulary's tag).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
        }
    }
}

/// The shared state between a [`SplitPane`], its [`SplitPaneChild`] panes
/// and its [`Splitter`] (the [`crate::ListHandle`] precedent, M50): the
/// ratio, the per-pane range, the divider's thickness and step, and the
/// last extent the container laid out at.
#[derive(Debug)]
struct SplitState {
    orientation: Orientation,
    /// The requested ratio: the first pane's share of the extent.
    ratio: f32,
    min_first: f32,
    max_first: Option<f32>,
    min_second: f32,
    max_second: Option<f32>,
    thickness: f32,
    step: f32,
    /// The container's last laid-out main extent, recorded at paint time.
    /// `None` until the first paint: the clamps that need pixels are the
    /// honest absence before it, and the ratio's own domain holds.
    extent: Option<f32>,
}

impl SplitState {
    fn new(orientation: Orientation) -> Self {
        Self {
            orientation,
            ratio: 0.5,
            min_first: 0.0,
            max_first: None,
            min_second: 0.0,
            max_second: None,
            thickness: DEFAULT_THICKNESS,
            step: DEFAULT_STEP,
            extent: None,
        }
    }

    /// The ratio's clamped domain, given the extent the container last laid
    /// out at. Without an extent only the ratio's own domain holds.
    ///
    /// The first pane's floor is `max(min_first, thickness)`: the divider is
    /// inside it, so a pane narrower than the divider would hide the grab
    /// that reopens it.
    fn limits(&self) -> (f32, f32) {
        let Some(extent) = self.extent.filter(|e| e.is_finite() && *e > 0.0) else {
            return (0.0, 1.0);
        };
        let mut lo = (self.min_first.max(self.thickness) / extent).clamp(0.0, 1.0);
        let mut hi = (1.0 - self.min_second / extent).clamp(0.0, 1.0);
        if let Some(max) = self.max_first {
            hi = hi.min((max / extent).max(lo));
        }
        if let Some(max) = self.max_second {
            lo = lo.max((1.0 - max / extent).min(hi));
        }
        if hi < lo {
            hi = lo;
        }
        (lo, hi)
    }

    /// The ratio the layout actually resolves: the request clamped by the
    /// panes' walls (the re-normalization).
    fn effective_ratio(&self) -> f32 {
        let (lo, hi) = self.limits();
        self.ratio.clamp(lo, hi)
    }
}

/// The handle a [`SplitPane`] shares with its panes and divider (the
/// [`crate::ListHandle`] precedent, M50): clone it into each node so the
/// ratio, the tree and the keyboard can never disagree.
#[derive(Debug, Clone)]
pub struct SplitHandle(Arc<Mutex<SplitState>>);

impl SplitHandle {
    fn new(orientation: Orientation) -> Self {
        Self(Arc::new(Mutex::new(SplitState::new(orientation))))
    }

    /// Locks the shared state; a poisoned lock recovers the inner state
    /// rather than propagating the poison (a widget panicked mid-write,
    /// the state is still the last honest write).
    fn lock(&self) -> MutexGuard<'_, SplitState> {
        match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Which axis the split runs along.
    #[must_use]
    pub fn orientation(&self) -> Orientation {
        self.lock().orientation
    }

    /// The requested ratio (the first pane's share), un-clamped.
    #[must_use]
    pub fn ratio(&self) -> f32 {
        self.lock().ratio
    }

    /// The ratio the layout resolves: the request clamped by the panes'
    /// walls. This is the number the a11y tree announces as a percentage.
    #[must_use]
    pub fn effective_ratio(&self) -> f32 {
        self.lock().effective_ratio()
    }

    /// Sets the ratio, re-normalized into the clamped domain when the
    /// extent is known. Answers whether the ratio moved: a write that lands
    /// where it already is queues no masks (the idle-frame property, M21).
    #[must_use]
    pub fn set_ratio(&self, ratio: f32) -> bool {
        if !ratio.is_finite() {
            return false;
        }
        let mut state = self.lock();
        let (lo, hi) = state.limits();
        let next = ratio.clamp(lo, hi);
        if same(next, state.ratio) {
            return false;
        }
        state.ratio = next;
        true
    }

    /// The container's last laid-out main extent, if it painted.
    #[must_use]
    pub fn extent(&self) -> Option<f32> {
        self.lock().extent
    }

    /// Records the container's laid-out main extent (paint time). Answers
    /// whether it moved.
    #[must_use]
    pub fn set_extent(&self, extent: f32) -> bool {
        if !extent.is_finite() || extent <= 0.0 {
            return false;
        }
        let mut state = self.lock();
        if state.extent.is_some_and(|e| same(e, extent)) {
            return false;
        }
        state.extent = Some(extent);
        true
    }

    /// The divider's thickness on the main axis.
    #[must_use]
    pub fn thickness(&self) -> f32 {
        self.lock().thickness
    }

    /// The keyboard and a11y step, as a fraction of the extent.
    #[must_use]
    pub fn step(&self) -> f32 {
        self.lock().step
    }
}

/// The split container (M268, ADR-0234): it owns the shared [`SplitHandle`]
/// and lays its two [`SplitPaneChild`] panes along the split axis.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::{Orientation, SplitPane};
///
/// let split = SplitPane::new(Orientation::Horizontal).ratio(0.3).first_min(80.0);
/// assert_eq!(split.role(), Role::Container);
/// assert_eq!(split.handle().orientation(), Orientation::Horizontal);
/// assert!((split.handle().ratio() - 0.3).abs() < 1e-6);
/// ```
///
/// # Accessibility
///
/// Role `container`; the accessible name aggregates its children
/// (`LabelSource::FromChildren`). It is not focusable: the divider
/// ([`Splitter`]) holds the focus and the value. It advertises nothing.
///
/// # Keyboard
///
/// None: it is not focusable.
pub struct SplitPane {
    handle: SplitHandle,
    orientation: Orientation,
    style: Style,
}

impl SplitPane {
    /// A split along `orientation`, half open, with a six-pixel divider.
    #[must_use]
    pub fn new(orientation: Orientation) -> Self {
        let style = if orientation.is_horizontal() {
            Style::row()
        } else {
            Style::column()
        };
        Self {
            handle: SplitHandle::new(orientation),
            orientation,
            style,
        }
    }

    /// A left/right split.
    #[must_use]
    pub fn horizontal() -> Self {
        Self::new(Orientation::Horizontal)
    }

    /// A top/bottom split.
    #[must_use]
    pub fn vertical() -> Self {
        Self::new(Orientation::Vertical)
    }

    /// The initial ratio (the first pane's share), clamped into `0..=1`.
    #[must_use]
    pub fn ratio(self, ratio: f32) -> Self {
        {
            let mut state = self.handle.lock();
            state.ratio = sanitized_ratio(ratio);
        }
        self
    }

    /// The first pane's minimum extent on the main axis, in pixels.
    #[must_use]
    pub fn first_min(self, min: f32) -> Self {
        self.handle.lock().min_first = min.max(0.0);
        self
    }

    /// The first pane's maximum extent on the main axis, in pixels.
    #[must_use]
    pub fn first_max(self, max: f32) -> Self {
        self.handle.lock().max_first = Some(max.max(0.0));
        self
    }

    /// The second pane's minimum extent on the main axis, in pixels.
    #[must_use]
    pub fn second_min(self, min: f32) -> Self {
        self.handle.lock().min_second = min.max(0.0);
        self
    }

    /// The second pane's maximum extent on the main axis, in pixels.
    #[must_use]
    pub fn second_max(self, max: f32) -> Self {
        self.handle.lock().max_second = Some(max.max(0.0));
        self
    }

    /// The divider's thickness on the main axis, in pixels.
    ///
    /// # Panics
    ///
    /// Panics when `thickness` is not finite and positive: a zero-width grab
    /// is no grab at all.
    #[must_use]
    pub fn thickness(self, thickness: f32) -> Self {
        assert!(
            thickness.is_finite() && thickness > 0.0,
            "the splitter's thickness must be finite and positive, got {thickness}"
        );
        self.handle.lock().thickness = thickness;
        self
    }

    /// The ratio step one arrow key (or one a11y step) moves.
    ///
    /// # Panics
    ///
    /// Panics when `step` is not finite and positive.
    #[must_use]
    pub fn step(self, step: f32) -> Self {
        assert!(
            step.is_finite() && step > 0.0,
            "the splitter's step must be finite and positive, got {step}"
        );
        self.handle.lock().step = step;
        self
    }

    /// The shared handle: clone it into the panes and the divider.
    #[must_use]
    pub fn handle(&self) -> SplitHandle {
        self.handle.clone()
    }

    /// The orientation.
    #[must_use]
    pub const fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// Builds the boxed widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for SplitPane {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Container
    }

    fn label(&self) -> LabelSource {
        LabelSource::FromChildren
    }

    fn style(&self) -> Style {
        self.style.clone()
    }

    /// Records the container's main extent for the drag's clamps: the one
    /// fact the panes and the divider cannot read from their own frames.
    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        let size = ctx.size();
        let extent = if self.orientation.is_horizontal() {
            size.width
        } else {
            size.height
        };
        let _ = self.handle.set_extent(extent);
    }

    fn on_pointer_event(&mut self, _ctx: &mut EventCtx, _event: &PointerEvent) -> EventResponse {
        EventResponse::Ignored
    }
}

/// One of the two panes a [`SplitPane`] lays out (M268, ADR-0234): a plain
/// container that reads the shared ratio for its flex weight and range.
/// The app mounts its content under it; the content keeps its own role and
/// label.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::{SplitPane, SplitPaneChild};
///
/// let split = SplitPane::horizontal().ratio(0.25);
/// let first = SplitPaneChild::first(split.handle());
/// assert_eq!(first.role(), Role::Container);
/// assert!(first.style().grow > 0.0);
/// ```
///
/// # Accessibility
///
/// Role `container`; the accessible name aggregates its children
/// (`LabelSource::FromChildren`). It is not focusable and advertises
/// nothing; the divider beside it carries the split's value.
///
/// # Keyboard
///
/// None: it is not focusable.
pub struct SplitPaneChild {
    handle: SplitHandle,
    first: bool,
}

impl SplitPaneChild {
    /// The first (left/top) pane.
    #[must_use]
    pub fn first(handle: SplitHandle) -> Self {
        Self {
            handle,
            first: true,
        }
    }

    /// The second (right/bottom) pane.
    #[must_use]
    pub fn second(handle: SplitHandle) -> Self {
        Self {
            handle,
            first: false,
        }
    }

    /// Builds the boxed widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for SplitPaneChild {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Container
    }

    fn label(&self) -> LabelSource {
        LabelSource::FromChildren
    }

    fn style(&self) -> Style {
        let state = self.handle.lock();
        let horizontal = state.orientation.is_horizontal();
        let mut style = if self.first {
            // The first pane lays its content out along the split axis so
            // the divider rides its trailing edge.
            if horizontal {
                Style::row()
            } else {
                Style::column()
            }
        } else if horizontal {
            // The second pane stacks its content across the split.
            Style::column()
        } else {
            Style::row()
        };
        style.shrink = 0.0;
        set_main(&mut style.size, horizontal, 0.0);
        if self.first {
            // The divider packs to the trailing edge whatever the
            // content's width.
            style.justify = MainAxisAlignment::End;
            style.grow = grow_weight(state.effective_ratio());
            set_main(
                &mut style.min_size,
                horizontal,
                state.min_first.max(state.thickness),
            );
            if let Some(max) = state.max_first {
                set_main(&mut style.max_size, horizontal, max);
            }
        } else {
            style.grow = 1.0;
            set_main(&mut style.min_size, horizontal, state.min_second);
            if let Some(max) = state.max_second {
                set_main(&mut style.max_size, horizontal, max);
            }
        }
        style
    }

    fn on_pointer_event(&mut self, _ctx: &mut EventCtx, _event: &PointerEvent) -> EventResponse {
        EventResponse::Ignored
    }
}

/// The divider between a split's two panes (M268, ADR-0234): the focusable
/// control that drags and steps the shared ratio. It is mounted as the
/// first pane's last child, so its masks reach the pane whose weight reads
/// the ratio (a widget's request propagates to its ancestors).
///
/// # Examples
///
/// ```rust
/// use alacer_core::events::{EventCtx, Key, KeyEvent};
/// use alacer_core::widget::{EventResponse, Role, Widget};
/// use alacer_widgets::{SplitPane, Splitter};
///
/// let split = SplitPane::horizontal().ratio(0.5);
/// let mut divider = Splitter::new(split.handle());
/// let mut ctx = EventCtx::new();
/// let right = KeyEvent::pressed(Key::ArrowRight);
/// assert_eq!(divider.on_key_event(&mut ctx, &right), EventResponse::Handled);
/// assert!(split.handle().ratio() > 0.5);
/// assert_eq!(divider.role(), Role::Splitter);
/// ```
///
/// # Accessibility
///
/// Role `splitter`; the accessible name is the divider's name. The value is
/// the ratio as a percentage, the numeric value the same percentage, the
/// range `0..=100` with the step, and the orientation property names the
/// divider's own axis. It advertises `increment` and `decrement`, answered
/// by `on_a11y_action`.
///
/// # Keyboard
///
/// While focused, on key press: Left/Right step a horizontal split, Up/Down
/// a vertical one, Home jumps to the minimum and End to the maximum; Shift
/// multiplies the step by [`Splitter::LARGE_STEP_FACTOR`].
pub struct Splitter {
    handle: SplitHandle,
    name: String,
    focused: bool,
    dragging: bool,
    /// The ratio the drag found when the press armed it.
    drag_start_ratio: f32,
    /// The pointer's main-axis coordinate when the press armed it.
    drag_start_main: Option<f32>,
}

impl Splitter {
    /// The keyboard's large step multiplier while Shift is held.
    pub const LARGE_STEP_FACTOR: f32 = 10.0;

    /// A divider labeled `splitter` over the shared handle.
    #[must_use]
    pub fn new(handle: SplitHandle) -> Self {
        Self {
            handle,
            name: "splitter".to_string(),
            focused: false,
            dragging: false,
            drag_start_ratio: 0.5,
            drag_start_main: None,
        }
    }

    /// Replaces the accessible name.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Builds the boxed widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }

    /// The pointer's coordinate on the split's axis.
    fn main_axis(orientation: Orientation, point: Point) -> f32 {
        if orientation.is_horizontal() {
            point.x
        } else {
            point.y
        }
    }

    /// Moves the ratio by `delta`, requesting the masks only when it moved.
    /// Answers `true` whenever the ask was answerable (a step held at a wall
    /// is an answered request, not a refusal).
    fn nudge(&mut self, delta: f32, ctx: Option<&mut EventCtx>) -> bool {
        let changed = self.handle.set_ratio(self.handle.ratio() + delta);
        if changed && let Some(ctx) = ctx {
            ctx.request(
                alacer_core::Change::LAYOUT
                    .union(alacer_core::Change::PAINT)
                    .union(alacer_core::Change::A11Y),
            );
        }
        true
    }
}

impl Widget for Splitter {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Splitter
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn style(&self) -> Style {
        let state = self.handle.lock();
        let horizontal = state.orientation.is_horizontal();
        let mut style = if horizontal {
            Style::row()
        } else {
            Style::column()
        };
        style.shrink = 0.0;
        set_main(&mut style.size, horizontal, state.thickness);
        style
    }

    /// The value tier: the ratio as a percentage, the range `0..=100` with
    /// the step, and the number beside the spoken word.
    fn value(&self) -> Option<String> {
        Some(format!("{:.0}%", self.handle.effective_ratio() * 100.0))
    }

    fn value_range(&self) -> Option<ValueRange> {
        Some(ValueRange::new(0.0, 100.0).with_step(f64::from(self.handle.step() * 100.0)))
    }

    fn numeric_value(&self) -> Option<f64> {
        Some(f64::from(self.handle.effective_ratio() * 100.0))
    }

    /// The orientation property names the divider's own axis: a left/right
    /// split's divider is the vertical strip, a stacked split's the
    /// horizontal one.
    fn scroll_orientation(&self) -> Option<ScrollOrientation> {
        Some(if self.handle.orientation().is_horizontal() {
            ScrollOrientation::Vertical
        } else {
            ScrollOrientation::Horizontal
        })
    }

    fn a11y_actions(&self) -> A11yActions {
        A11yActions::INCREMENT | A11yActions::DECREMENT
    }

    fn on_a11y_action(&mut self, action: A11yAction) -> bool {
        let step = self.handle.step();
        match action {
            A11yAction::Increment => self.nudge(step, None),
            A11yAction::Decrement => self.nudge(-step, None),
            _ => false,
        }
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        let size = ctx.size();
        let palette = ctx.palette();
        let fill = if self.dragging {
            palette.accent
        } else {
            palette.border
        };
        crate::paint_background(
            ctx,
            (size.width, size.height),
            fill,
            2.0,
            (Color::TRANSPARENT, 0.0),
        );
        if self.focused {
            crate::paint_focus_ring(ctx, (size.width, size.height), 2.0, palette.accent);
        }
    }

    fn on_pointer_event(&mut self, ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        match event {
            PointerEvent::Down {
                position,
                button: MouseButton::Left,
                ..
            } => {
                self.dragging = true;
                self.drag_start_ratio = self.handle.effective_ratio();
                self.drag_start_main = Some(Self::main_axis(self.handle.orientation(), *position));
                ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::FOCUS));
                EventResponse::Handled
            }
            PointerEvent::Move { position } => {
                if !self.dragging {
                    return EventResponse::Ignored;
                }
                let Some(start) = self.drag_start_main else {
                    return EventResponse::Ignored;
                };
                let Some(extent) = self.handle.extent() else {
                    return EventResponse::Ignored;
                };
                let delta = Self::main_axis(self.handle.orientation(), *position) - start;
                let ratio = self.drag_start_ratio + delta / extent;
                if self.handle.set_ratio(ratio) {
                    ctx.request(
                        alacer_core::Change::LAYOUT
                            .union(alacer_core::Change::PAINT)
                            .union(alacer_core::Change::A11Y),
                    );
                }
                EventResponse::Handled
            }
            PointerEvent::Up { .. } => {
                let was = self.dragging;
                self.dragging = false;
                if was {
                    EventResponse::Handled
                } else {
                    EventResponse::Ignored
                }
            }
            PointerEvent::Leave => {
                self.dragging = false;
                EventResponse::Ignored
            }
            PointerEvent::Down { .. } | PointerEvent::Wheel { .. } => EventResponse::Ignored,
        }
    }

    fn on_key_event(&mut self, ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        if event.state != KeyState::Pressed {
            return EventResponse::Ignored;
        }
        let orientation = self.handle.orientation();
        let horizontal = orientation.is_horizontal();
        let factor = if event.modifiers.shift {
            Self::LARGE_STEP_FACTOR
        } else {
            1.0
        };
        let step = self.handle.step() * factor;
        match event.key {
            Key::ArrowLeft if horizontal => {
                self.nudge(-step, Some(ctx));
                EventResponse::Handled
            }
            Key::ArrowRight if horizontal => {
                self.nudge(step, Some(ctx));
                EventResponse::Handled
            }
            Key::ArrowUp if !horizontal => {
                self.nudge(-step, Some(ctx));
                EventResponse::Handled
            }
            Key::ArrowDown if !horizontal => {
                self.nudge(step, Some(ctx));
                EventResponse::Handled
            }
            Key::Home => {
                let ratio = self.handle.ratio();
                self.nudge(-ratio, Some(ctx));
                EventResponse::Handled
            }
            Key::End => {
                let ratio = self.handle.ratio();
                self.nudge(1.0 - ratio, Some(ctx));
                EventResponse::Handled
            }
            _ => EventResponse::Ignored,
        }
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    fn focusable(&self) -> bool {
        true
    }

    fn cursor_style(&self) -> CursorStyle {
        if self.handle.orientation().is_horizontal() {
            CursorStyle::ColResize
        } else {
            CursorStyle::RowResize
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Orientation, SplitPane, SplitPaneChild, Splitter, grow_weight};
    use alacer_core::events::{EventCtx, Key, KeyEvent, MouseButton, PointerEvent};
    use alacer_core::geom::Point;
    use alacer_core::widget::{A11yAction, A11yActions, EventResponse, Role, Widget};

    #[test]
    fn the_handle_carries_the_split_words() {
        let split = SplitPane::new(Orientation::Horizontal)
            .ratio(0.3)
            .first_min(40.0)
            .second_min(60.0)
            .thickness(8.0)
            .step(0.05);
        let handle = split.handle();
        assert_eq!(handle.orientation(), Orientation::Horizontal);
        assert!((handle.ratio() - 0.3).abs() < 1e-6);
        assert!((handle.thickness() - 8.0).abs() < 1e-6);
        assert!((handle.step() - 0.05).abs() < 1e-6);
        assert_eq!(handle.extent(), None, "no paint, no pixels");
    }

    #[test]
    fn the_grow_weight_is_the_proportional_rule() {
        assert!(grow_weight(0.0).abs() < 1e-6);
        assert!((grow_weight(0.5) - 1.0).abs() < 1e-6);
        assert!((grow_weight(0.75) - 3.0).abs() < 1e-6);
        assert!(
            grow_weight(1.0).is_finite(),
            "a fully-open split stays finite"
        );
    }

    #[test]
    fn the_panes_read_the_ratio_as_weights() {
        let split = SplitPane::horizontal().ratio(0.25);
        let first = SplitPaneChild::first(split.handle());
        let second = SplitPaneChild::second(split.handle());
        let first_style = first.style();
        let second_style = second.style();
        assert!((first_style.grow - 1.0 / 3.0).abs() < 1e-6);
        assert!((second_style.grow - 1.0).abs() < 1e-6);
        assert_eq!(first_style.size.width, Some(0.0), "a zero base size");
        assert_eq!(second.role(), Role::Container);
    }

    #[test]
    fn the_extent_renormalizes_the_ratio() {
        let split = SplitPane::horizontal()
            .ratio(0.1)
            .first_min(100.0)
            .second_min(50.0);
        let handle = split.handle();
        assert!(handle.set_extent(400.0));
        // The first pane's floor is 100/400, the second's wall 1-50/400.
        assert!((handle.effective_ratio() - 0.25).abs() < 1e-6);
        assert!(handle.set_ratio(0.2), "the ask moves the stored request");
        assert!(
            (handle.ratio() - 0.25).abs() < 1e-6,
            "the wall re-normalizes the landing"
        );
        assert!(!handle.set_ratio(0.2), "the second write lands where it is");
    }

    #[test]
    fn the_divider_steps_and_jumps() {
        let split = SplitPane::horizontal().ratio(0.5).step(0.1);
        let mut divider = Splitter::new(split.handle());
        let mut ctx = EventCtx::new();
        assert_eq!(
            divider.on_key_event(&mut ctx, &KeyEvent::pressed(Key::ArrowRight)),
            EventResponse::Handled
        );
        assert!((split.handle().ratio() - 0.6).abs() < 1e-6);
        let shifted = KeyEvent {
            key: Key::ArrowRight,
            modifiers: alacer_core::events::Modifiers {
                shift: true,
                ..alacer_core::events::Modifiers::default()
            },
            ..KeyEvent::pressed(Key::ArrowRight)
        };
        assert_eq!(
            divider.on_key_event(&mut ctx, &shifted),
            EventResponse::Handled
        );
        assert!((split.handle().ratio() - 1.0).abs() < 1e-6);
        assert_eq!(
            divider.on_key_event(&mut ctx, &KeyEvent::pressed(Key::Home)),
            EventResponse::Handled
        );
        assert!(split.handle().ratio() < 1e-6);
        assert_eq!(
            divider.on_key_event(&mut ctx, &KeyEvent::pressed(Key::End)),
            EventResponse::Handled
        );
        assert!((split.handle().ratio() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_orientation_flips_the_axis() {
        let split = SplitPane::vertical().ratio(0.5);
        let mut divider = Splitter::new(split.handle());
        let mut ctx = EventCtx::new();
        assert_eq!(
            divider.on_key_event(&mut ctx, &KeyEvent::pressed(Key::ArrowRight)),
            EventResponse::Ignored,
            "a stacked split has no left/right step"
        );
        assert_eq!(
            divider.on_key_event(&mut ctx, &KeyEvent::pressed(Key::ArrowDown)),
            EventResponse::Handled
        );
        assert!(split.handle().ratio() > 0.5);
    }

    #[test]
    fn the_divider_drags_against_the_extent() {
        let split = SplitPane::horizontal().ratio(0.5);
        assert!(split.handle().set_extent(400.0));
        let mut divider = Splitter::new(split.handle());
        let mut ctx = EventCtx::new();
        let down = PointerEvent::Down {
            position: Point::new(200.0, 10.0),
            button: MouseButton::Left,
            click_count: 1,
        };
        assert_eq!(
            divider.on_pointer_event(&mut ctx, &down),
            EventResponse::Handled
        );
        let moved = PointerEvent::Move {
            position: Point::new(280.0, 10.0),
        };
        assert_eq!(
            divider.on_pointer_event(&mut ctx, &moved),
            EventResponse::Handled
        );
        assert!((split.handle().ratio() - 0.7).abs() < 1e-6);
        let up = PointerEvent::Up {
            position: Point::new(280.0, 10.0),
            button: MouseButton::Left,
        };
        assert_eq!(
            divider.on_pointer_event(&mut ctx, &up),
            EventResponse::Handled
        );
        assert_eq!(
            divider.on_pointer_event(&mut ctx, &moved),
            EventResponse::Ignored,
            "a move without a press is the hover"
        );
    }

    #[test]
    fn the_divider_says_its_value_and_actions() {
        let split = SplitPane::horizontal().ratio(0.4).step(0.05);
        let mut divider = Splitter::new(split.handle()).name("Resize panes");
        assert_eq!(divider.role(), Role::Splitter);
        assert_eq!(divider.label().resolve(), "Resize panes");
        assert_eq!(Widget::value(&divider), Some("40%".to_string()));
        assert_eq!(divider.numeric_value(), Some(40.0));
        let range = divider.value_range().expect("a bounded ratio");
        assert!((range.min - 0.0).abs() < 1e-6);
        assert!((range.max - 100.0).abs() < 1e-6);
        assert_eq!(
            divider.a11y_actions(),
            A11yActions::INCREMENT | A11yActions::DECREMENT
        );
        assert!(divider.on_a11y_action(A11yAction::Increment));
        assert!((split.handle().ratio() - 0.45).abs() < 1e-6);
        assert!(divider.on_a11y_action(A11yAction::Decrement));
        assert!((split.handle().ratio() - 0.4).abs() < 1e-6);
        assert!(!divider.on_a11y_action(A11yAction::DefaultPress));
        assert!(divider.focusable());
    }
}
