//! The slider: the value tier's widget (M20, ADR-0026).
//!
//! Four ways to write one bounded scalar, one funnel: a drag sets the value
//! from the pointer's x inside the track, the arrow keys step it, Home/End
//! jump to the range's ends, and the AccessKit value tier answers
//! `SetValue` (parsed, then snapped like every other write), `Increment`,
//! and `Decrement`. Every write clamps to the range, snaps to the step,
//! and requests the same masks — `PAINT | A11Y` — so the thumb repaints
//! and the a11y tree re-announces the value. The widget never writes a11y
//! directly (A1: masks are the only currency), and a write that lands where
//! the value already is queues no masks — the idle-frame property the
//! storm budget leans on.
//!
//! Since M40 (ADR-0046) every value-tier write the AT asks streams one
//! [`alacer_core::ValueRecord`] at the exact place the answer resolves;
//! since M44 (ADR-0050) the record carries the ask beside the landing —
//! the finite scalar the door computed, before the clamp-and-snap moved
//! it; and since M45 (ADR-0051) the arrows' steps stream the same record
//! through the keyboard's own door, the dispatch funnel's key route
//! stamping the focused control — the drag stays off the *value* log
//! (the flood rule).
//!
//! Since M46 (ADR-0052) the drag tells its own story: the pointer's
//! write joins the causal log as one per-gesture
//! [`alacer_core::GestureRecord`] per phase — a `Started` the moment the
//! press arms the drag (the value it found), an `Ended` the moment the
//! release or the leave resolves it (the value it landed) — one hundred
//! moves inside one gesture streaming exactly two records, the flood
//! rule the kill criteria pre-registered holding by construction, and
//! the funnel's pointer route stamping the control (the M43/M45
//! discipline at the pointer tier).
//!
//! Since M47 (ADR-0053) the jumps tell theirs: the keyboard's Home/End
//! stream the bound's own named species (`jump_to_min`/`jump_to_max`)
//! through the same key route — never a munged `SetValue` (the M11
//! rule's own words), the bound the ask the record carries, the stamp
//! the M45 route already holds. And since M48 (ADR-0054, ADR-0053's
//! first kill rule) the drag names the wall a landing pinned: a drag
//! that slams an edge is the pointer's own bound jump, and its `Ended`
//! record carries the bound beside the landing — the gesture
//! vocabulary's own growth, the drag staying off the *value* log (the
//! flood rule). Since M49 (ADR-0055, ADR-0053's second kill rule) the
//! funnel's writes name their wall too: a delivered write the range
//! turned back at its edge — the clamp, the snap, the wall that held a
//! no-op against a past ask — carries the pinned bound beside the
//! species, the ask that wanted the wall exactly (the jumps) riding
//! the honest absence.

use std::cmp::Ordering;

use alacer_core::color::Color;
use alacer_core::events::{EventCtx, KeyEvent, PointerEvent};
use alacer_core::geom::{Point, Rect, Size};
use alacer_core::scene::PaintCtx;
use alacer_core::style::{MeasureSpec, Style, TextSpec};
use alacer_core::widget::{A11yAction, EventResponse, LabelSource, Role, Widget};

/// A bounded scalar control with a mandatory name (ADR-5: an unnamed
/// slider reads as a bare number). The value rides the M3 `value()`
/// contract — the a11y tree carries it, and the AT writes it back through
/// the value tier.
///
/// # Examples
///
/// ```rust
/// use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState, Modifiers};
/// use alacer_core::widget::{EventResponse, Role, Widget};
/// use alacer_widgets::Slider;
///
/// let mut slider = Slider::new("Volume", 0.0, 100.0).step(5.0).value(40.0);
/// let mut ctx = EventCtx::new();
/// let right = KeyEvent {
///     key: Key::ArrowRight,
///     state: KeyState::Pressed,
///     modifiers: Modifiers::default(),
///     text: None,
/// };
/// assert_eq!(slider.on_key_event(&mut ctx, &right), EventResponse::Handled);
/// assert!(slider.current_value() > 40.0);
/// assert_eq!(slider.role(), Role::Slider);
/// ```
///
/// # Accessibility
///
/// Role `slider`; the accessible name is the slider's name and `value()`
/// reports the current scalar. It exposes availability (and required or
/// invalid when declared) and advertises the value tier's three asks
/// (`increment`, `decrement`, `set_value`), answered by `on_a11y_action`.
///
/// # Keyboard
///
/// While focused, on key press: Left/Down decrement one step, Right/Up
/// increment one step, Home jumps to the minimum and End to the maximum.
#[expect(clippy::struct_excessive_bools, reason = "orthogonal flags")]
pub struct Slider {
    name: String,
    min: f32,
    max: f32,
    step: f32,
    value: f32,
    enabled: bool,
    /// The required tier's flag (M106, ADR-0110): the word the AT
    /// reads before it asks, the doors unchanged beside it.
    required: bool,
    /// The invalid tier's word (M107, ADR-0111): whether the value
    /// fails the form's contract, and of what kind — the rejection
    /// the AT reads while the user edits, the doors unchanged beside
    /// it. `None` the honest absence.
    invalid: Option<alacer_core::InvalidKind>,
    /// The role-description tier's word (M116, ADR-0120): the role the
    /// control is *read as* — the specialization a custom control
    /// speaks beside its generic role; `None` the honest absence.
    role_description: Option<String>,
    on_change: Option<Box<dyn FnMut(f32)>>,
    focused: bool,
    dragging: bool,
    /// The value the drag found when the press armed it (M46, ADR-0052):
    /// the `from` the gesture's `Ended` record carries beside its
    /// landing — each record self-contained, the story readable from one
    /// line. Meaningful only while `dragging`.
    drag_from: f32,
    /// The app's accent override; `None` borrows the theme's accent
    /// role at paint time (ADR-0079).
    accent: Option<Color>,
    /// The app's text-color override; `None` borrows the theme's text
    /// role at paint time (ADR-0079).
    text_color: Option<Color>,
    font_size: f32,
    style: Style,
}

impl Slider {
    /// The track's paint height.
    const TRACK_HEIGHT: f32 = 8.0;
    /// The thumb's side (the value's hit target inside the track).
    const THUMB: f32 = 16.0;
    /// The gap between the track and the name.
    const GAP: f32 = 6.0;
    /// The track's default width.
    const WIDTH: f32 = 180.0;

    /// A slider labeled `name`, spanning `min..=max`, starting at `min`.
    ///
    /// # Panics
    ///
    /// Panics when `min` or `max` is not finite, when `min >= max` (a
    /// degenerate range has no value to carry), or when `step` is not
    /// finite and positive — the invariants every write relies on.
    #[must_use]
    pub fn new(name: impl Into<String>, min: f32, max: f32) -> Self {
        assert!(
            min.is_finite() && max.is_finite() && min < max,
            "the slider's range must be finite with min < max, got {min}..={max}"
        );
        Self {
            name: name.into(),
            min,
            max,
            step: 1.0,
            value: min,
            enabled: true,
            required: false,
            invalid: None,
            role_description: None,
            on_change: None,
            focused: false,
            dragging: false,
            drag_from: min,
            accent: None,
            text_color: None,
            font_size: crate::theme::Typography::CANON.body,
            style: Style::default(),
        }
    }

    /// Initial availability (M22, ADR-0028). An unavailable slider paints
    /// muted, holds no focus, and refuses every write door honestly — the
    /// value the tree carries is the app's, and the AT reads the refusal
    /// before it happens.
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Mounts the slider required (M106, ADR-0110): the form
    /// contract's declared word — AccessKit's `Required` flag (ARIA's
    /// `aria-required`) says "this one must carry its value" to the AT
    /// before it asks. The word prices nothing but the word: the
    /// slider's doors answer exactly as they always did.
    #[must_use]
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// Mounts the slider invalid (M107, ADR-0111): the form's
    /// rejection declared — AccessKit's `Invalid` property (ARIA's
    /// `aria-invalid`) says "this one is not valid as given" to the AT
    /// while the user edits, the kind (`true` / `grammar` /
    /// `spelling`) riding beside the word. The word prices nothing but
    /// the word: the slider's doors answer exactly as they always did.
    #[must_use]
    pub fn invalid(mut self, invalid: alacer_core::InvalidKind) -> Self {
        self.invalid = Some(invalid);
        self
    }

    /// Mounts the slider's role-description word (M116, ADR-0120): the
    /// role the control is *read as* declared — AccessKit's
    /// `RoleDescription` property (ARIA's `aria-roledescription`) says
    /// "this one is a star rating" to the AT while it walks the form,
    /// the specialization beside the generic slider role. The word
    /// prices nothing but the word: the slider's doors answer exactly
    /// as they always did.
    #[must_use]
    pub fn role_description(mut self, role_description: impl Into<String>) -> Self {
        self.role_description = Some(role_description.into());
        self
    }

    /// The step every write snaps to (drag, arrows, AT acts alike).
    ///
    /// # Panics
    ///
    /// Panics when `step` is not finite and positive — the invariant the
    /// snap arithmetic relies on.
    #[must_use]
    pub fn step(mut self, step: f32) -> Self {
        assert!(
            step.is_finite() && step > 0.0,
            "the slider's step must be finite and positive, got {step}"
        );
        self.step = step;
        self
    }

    /// Initial value; clamped into the range and snapped to the step.
    #[must_use]
    pub fn value(mut self, value: f32) -> Self {
        self.value = Self::clamp_snap(value, self.min, self.max, self.step);
        self
    }

    /// Installs the change handler; invoked with the *new* value after
    /// every change (drag, arrows, a11y act) — never for a write that
    /// landed where the value already was.
    #[must_use]
    pub fn on_change(mut self, handler: impl FnMut(f32) + 'static) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }

    /// Accent color of the filled track and the thumb. Without it the
    /// slider borrows the theme's accent role at paint time (ADR-0079).
    #[must_use]
    pub fn accent(mut self, accent: Color) -> Self {
        self.accent = Some(accent);
        self
    }

    /// Text color of the label. Without it the label borrows the
    /// theme's text role at paint time (ADR-0079).
    #[must_use]
    pub fn text_color(mut self, color: Color) -> Self {
        self.text_color = Some(color);
        self
    }

    /// Layout styles.
    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Current value (test introspection).
    #[must_use]
    pub const fn current_value(&self) -> f32 {
        self.value
    }

    /// The availability the widget reports — the same flag the M22
    /// `enabled()` contract carries into the a11y tree (test
    /// introspection).
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// The one availability write: report whether the flag moved (the
    /// M21 idle-frame property, at the widget seam).
    pub fn set_enabled(&mut self, enabled: bool) -> bool {
        if self.enabled == enabled {
            return false;
        }
        self.enabled = enabled;
        true
    }

    /// Sets the value in place (view reconciliation): clamped and snapped
    /// like every write, fires no handler — programmatic state, not a
    /// user act. A non-finite request is ignored.
    pub fn set_value(&mut self, value: f32) {
        if value.is_finite() {
            self.value = Self::clamp_snap(value, self.min, self.max, self.step);
        }
    }

    /// Replaces the accessible name in place (view reconciliation).
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// The one float equality the widget owns: `total_cmp` ordering —
    /// `f32::eq` is a lint trap the whole workspace refuses.
    fn same_value(a: f32, b: f32) -> bool {
        a.total_cmp(&b) == Ordering::Equal
    }

    /// The one write funnel: clamp into the range, snap to the step,
    /// clamp again (the snap can land a hair past `max`). Every door —
    /// drag, keys, the AT — reaches the value through here.
    fn clamp_snap(value: f32, min: f32, max: f32, step: f32) -> f32 {
        let clamped = value.clamp(min, max);
        let steps = ((clamped - min) / step).round();
        (min + steps * step).clamp(min, max)
    }

    /// The value's position in `0.0..=1.0` along the track.
    fn ratio(&self) -> f32 {
        (self.value - self.min) / (self.max - self.min)
    }

    /// The value under a pointer x, given the widget-local track geometry:
    /// the thumb's center travels the track minus one thumb width.
    fn value_at(local_x: f32, width: f32, min: f32, max: f32) -> f32 {
        let travel = width - Self::THUMB;
        if travel <= 0.0 {
            return min;
        }
        let ratio = ((local_x - Self::THUMB * 0.5) / travel).clamp(0.0, 1.0);
        min + ratio * (max - min)
    }

    /// The one commit path: the funnel, then — when the value moved — the
    /// masks and the handler. The answer is `true` whenever the request
    /// was answerable (the write landed where the value already is is an
    /// answered request, not a refusal); `false` refuses a request the
    /// widget cannot carry (a non-finite value) — never munged.
    fn commit(&mut self, requested: f32, ctx: Option<&mut EventCtx>) -> bool {
        // The availability tier guards the funnel's single entry (M22,
        // ADR-0028): an unavailable slider answers nothing — every door
        // refuses at its own edge too, so the request never gets here.
        if !self.enabled {
            return false;
        }
        if !requested.is_finite() {
            return false;
        }
        let value = Self::clamp_snap(requested, self.min, self.max, self.step);
        if !Self::same_value(value, self.value) {
            self.value = value;
            if let Some(ctx) = ctx {
                ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::A11Y));
            }
            if let Some(handler) = &mut self.on_change {
                handler(value);
            }
        }
        true
    }

    /// The value under a window-space pointer x, resolved against the
    /// node's frame (the router hands it to every event visit).
    fn commit_at(&mut self, x: f32, bounds: Rect, ctx: &mut EventCtx) -> bool {
        self.commit(
            Self::value_at(x - bounds.min_x(), bounds.width(), self.min, self.max),
            Some(ctx),
        )
    }

    /// Steps by `direction` (the arrows' and the AT step tier's shared
    /// route).
    fn step_by(&mut self, direction: f32, ctx: Option<&mut EventCtx>) -> bool {
        self.commit(self.value + direction * self.step, ctx)
    }

    /// The arrows' door (M45, ADR-0051, ADR-0049's first kill rule): the
    /// keyboard's step rides the same shared route the AT tier rides,
    /// and the ride streams the same
    /// [`alacer_core::inspect::ValueRecord`] the AT tier streams — the
    /// step's own action species (`Increment`/`Decrement`), the landed
    /// value, the ask beside it (M44, ADR-0050). The dispatch funnel's
    /// key route holds the stamp while this door answers, so the record
    /// carries the focused control's id — the ride attributed like
    /// every other fact on the log. Home/End ride beside them (M47,
    /// ADR-0053): the jump's own named species through the bounds' door
    /// below, never a munged `SetValue` — the M11 rule's own words. The
    /// drag tells its own story beside the value log
    /// (M46, ADR-0052): the per-gesture records stream from the
    /// pointer's door, never from this one.
    fn step_note(&mut self, direction: f32, ctx: &mut EventCtx) -> bool {
        let ask = self.value + direction * self.step;
        let answered = self.step_by(direction, Some(ctx));
        if answered {
            alacer_core::value::note_write(alacer_core::ValueRecord {
                action: if direction > 0.0 {
                    alacer_core::ValueAction::Increment
                } else {
                    alacer_core::ValueAction::Decrement
                },
                outcome: alacer_core::ValueOutcome::Delivered,
                value: self.value,
                requested: ask.is_finite().then_some(ask),
                target: None,
                // The step's own wall (M49, ADR-0055): an ask the range
                // turned back at its edge names the bound it pinned —
                // the arrow held at the wall, on the log.
                pinned: self.pinned_bound(ask),
            });
        }
        answered
    }

    /// The bounds' door (M47, ADR-0053, ADR-0051's kill arm): the
    /// keyboard's Home/End ride the same shared route the step tier
    /// rides, and the ride streams the jump's own named species —
    /// `JumpToMin`/`JumpToMax`, the landing beside it, the ask beside
    /// the landing (the bound *is* the ask: the funnel's clamp-and-snap
    /// never moves it). Never a munged `SetValue` — the M11 rule's own
    /// words at the value tier. The dispatch funnel's key route holds
    /// the stamp while this door answers (M45), so the record carries
    /// the focused control's id — the jump attributed like every other
    /// fact on the log.
    fn jump_note(
        &mut self,
        bound: f32,
        action: alacer_core::ValueAction,
        ctx: &mut EventCtx,
    ) -> bool {
        let answered = self.commit(bound, Some(ctx));
        if answered {
            alacer_core::value::note_write(alacer_core::ValueRecord {
                action,
                outcome: alacer_core::ValueOutcome::Delivered,
                value: self.value,
                requested: bound.is_finite().then_some(bound),
                target: None,
                // The jump's ask wanted the wall exactly (M49, ADR-0055):
                // the funnel never moved it, so the pin rides the honest
                // absence — the species already names the bound it asked
                // for. The helper answers `None` for the ask == landing
                // case by its own arithmetic; carrying the computed
                // answer keeps the door honest by construction.
                pinned: self.pinned_bound(bound),
            });
        }
        answered
    }

    /// The bound the current value pins (M48, ADR-0054, ADR-0053's
    /// first kill rule): `Some(species)` when the value sits at the
    /// range's own edge — the wall a drag's landing can pin — `None`
    /// mid-range. The one float equality the widget owns
    /// ([`Self::same_value`]) answers every edge: the wall is a
    /// computed fact at the door that knows the range, never guessed
    /// from the landing by the trail's readers.
    fn landed_bound(&self) -> Option<alacer_core::RangeBound> {
        if Self::same_value(self.value, self.max) {
            Some(alacer_core::RangeBound::Max)
        } else if Self::same_value(self.value, self.min) {
            Some(alacer_core::RangeBound::Min)
        } else {
            None
        }
    }

    /// The bound the funnel pinned a delivered write at (M49, ADR-0055,
    /// ADR-0053's second kill rule): `Some(species)` when the *ask* was
    /// turned back at the range's own edge — the landing at the wall,
    /// the ask somewhere else (the clamp, the snap, the wall that held
    /// a no-op against a past ask) — `None` when the ask wanted the
    /// wall exactly (the M47 jumps: the species already names the bound
    /// it asked for) and on every landing mid-range. The value tier's
    /// counterpart to [`Self::landed_bound`]: the drag's landing names
    /// its wall on the gesture log (M48), the funnel's write names its
    /// wall here — the ask's own story, never a second action species.
    fn pinned_bound(&self, ask: f32) -> Option<alacer_core::RangeBound> {
        if Self::same_value(self.value, self.max) && !Self::same_value(ask, self.max) {
            Some(alacer_core::RangeBound::Max)
        } else if Self::same_value(self.value, self.min) && !Self::same_value(ask, self.min) {
            Some(alacer_core::RangeBound::Min)
        } else {
            None
        }
    }

    /// Intrinsic size: the thumb's row (the track rides inside it), the
    /// gap, and the name.
    fn intrinsic(name: &str, font_size: f32) -> Size {
        let text = alacer_core::text_seam::with_seam(|seam| {
            seam.measure(
                &TextSpec {
                    text: name.to_string(),
                    font_id: 0,
                    font_size,
                },
                None,
            )
        });
        Size::new(Self::WIDTH, Self::THUMB + Self::GAP + text.height)
    }
}

impl Widget for Slider {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Slider
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn style(&self) -> Style {
        Style {
            padding: crate::theme::Spacing::COMFORTABLE.sm,
            ..self.style.clone()
        }
    }

    /// The M3 value contract: the AT reads the bounded scalar, not just
    /// the name.
    fn value(&self) -> Option<String> {
        Some(self.value.to_string())
    }

    /// The range tier (M97, ADR-0101): the span every door — drag, arrows,
    /// the AT's own acts — funnels through is the span the tree announces.
    /// The step rides beside the walls: the snap arithmetic is a declared
    /// fact (the `Slider::new`/`step()` invariant), never a guessed
    /// default. The widening `f32` → `f64` is exact.
    fn value_range(&self) -> Option<alacer_core::ValueRange> {
        Some(
            alacer_core::ValueRange::new(f64::from(self.min), f64::from(self.max))
                .with_step(f64::from(self.step)),
        )
    }

    /// The numeric tier (M99, ADR-0103): the number behind the value's
    /// spoken word — the scalar the funnel holds, `aria-valuenow` beside
    /// the `aria-valuetext` the M3 contract already carried. The same
    /// widening `f32` → `f64` is exact.
    fn numeric_value(&self) -> Option<f64> {
        Some(f64::from(self.value))
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        let width = ctx.size().width;
        let ratio = self.ratio();
        let track_y = (Self::THUMB - Self::TRACK_HEIGHT) * 0.5;
        // The borrowed roles resolve per paint pass (ADR-0079); the
        // look still tells the truth the tree carries (M22, ADR-0028):
        // an unavailable slider paints the muted rail and the muted
        // label — the border and muted roles the disabled state borrows.
        let palette = ctx.palette();
        let accent = if self.enabled {
            self.accent.unwrap_or(palette.accent)
        } else {
            palette.border
        };
        let label_color = if self.enabled {
            self.text_color.unwrap_or(palette.text)
        } else {
            palette.text_muted
        };

        // The track: a rounded rail the full width.
        ctx.push_quad(alacer_core::scene::Quad {
            rect: Rect::new(
                Point::new(0.0, track_y),
                Size::new(width, Self::TRACK_HEIGHT),
            ),
            color: palette.border,
            corner_radius: Self::TRACK_HEIGHT * 0.5,
            border_color: palette.border,
            border_width: 0.0,
            clip: None,
        });

        // The fill: from the track's start to the thumb's center.
        let fill_width = (width - Self::THUMB).max(0.0) * ratio + Self::THUMB * 0.5;
        ctx.push_quad(alacer_core::scene::Quad {
            rect: Rect::new(
                Point::new(0.0, track_y),
                Size::new(fill_width, Self::TRACK_HEIGHT),
            ),
            color: accent,
            corner_radius: Self::TRACK_HEIGHT * 0.5,
            border_color: accent,
            border_width: 0.0,
            clip: None,
        });

        // The thumb: a centered knob riding the travel.
        let travel = (width - Self::THUMB).max(0.0);
        ctx.push_quad(alacer_core::scene::Quad {
            rect: Rect::new(
                Point::new(ratio * travel, 0.0),
                Size::new(Self::THUMB, Self::THUMB),
            ),
            color: accent,
            corner_radius: Self::THUMB * 0.5,
            border_color: if self.focused && self.enabled {
                palette.accent_pressed
            } else {
                palette.border
            },
            border_width: if self.focused { 2.0 } else { 1.5 },
            clip: None,
        });

        // The name, under the track.
        alacer_core::text_seam::with_seam(|seam| {
            let layout = seam.layout_glyphs(&self.name, self.font_size, None);
            let text_origin = Point::new(0.0, Self::THUMB + Self::GAP);
            for glyph in &layout.glyphs {
                ctx.push_glyph(alacer_core::scene::Glyph {
                    position: Point::new(text_origin.x + glyph.x, text_origin.y + glyph.y),
                    size: glyph.size,
                    color: label_color,
                    font_id: glyph.font_id,
                    glyph_id: glyph.glyph_id,
                    clip: None,
                });
            }
        });
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Fixed(Self::intrinsic(
            &self.name,
            self.font_size,
        )))
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    /// The availability tier (M22, ADR-0028): the flag the a11y tree
    /// carries — an unavailable slider reports itself before the AT tries
    /// the write it will refuse.
    fn enabled(&self) -> bool {
        self.enabled
    }

    /// The required tier (M106, ADR-0110): the word the tree says
    /// beside the form contract — "this one must carry its value", the
    /// AT reading it before it asks. The doors answer unchanged beside
    /// it.
    fn required(&self) -> bool {
        self.required
    }

    /// The invalid tier (M107, ADR-0111): the word the tree says
    /// beside the form's rejection — "this one is not valid as given",
    /// the kind beside it, the AT reading it while the user edits. The
    /// doors answer unchanged beside it.
    fn invalid(&self) -> Option<alacer_core::InvalidKind> {
        self.invalid
    }

    /// The role-description tier (M116, ADR-0120): the role the control
    /// is *read as*, the honest absence when the slider claims no
    /// specialization — a custom-control word, so every other role
    /// inherits the default.
    fn role_description(&self) -> Option<&str> {
        self.role_description.as_deref()
    }

    /// The action tier (M156, ADR-0161): the value tier's three asks —
    /// the write and the two steps — said while the slider is available.
    /// The word is the door's own answer, so a closed door (the M22
    /// availability tier) advertises none; the payload's merits stay the
    /// door's (a malformed value is still refused, still named).
    fn a11y_actions(&self) -> alacer_core::widget::A11yActions {
        if self.enabled() {
            alacer_core::widget::A11yActions::SET_VALUE
                | alacer_core::widget::A11yActions::INCREMENT
                | alacer_core::widget::A11yActions::DECREMENT
        } else {
            alacer_core::widget::A11yActions::empty()
        }
    }

    /// The value tier (M20, ADR-0026): `SetValue` parses then rides the
    /// one funnel, `Increment`/`Decrement` step by the step — the same
    /// masks as a drag. `DefaultPress` is not a value control's contract —
    /// refused, never munged into a write (the M11 rule). Since M40
    /// (ADR-0046) every value-tier action the AT asks streams one
    /// [`alacer_core::inspect::ValueRecord`] — the answer's own species
    /// where the `bool` collapsed four facts into one silence, the
    /// refusal streaming too (the clipboard trail's shape, ADR-0045).
    /// Since M44 (ADR-0050) every record carries the ask beside the
    /// landing: the finite scalar the door computed before the
    /// clamp-and-snap, `None` where no finite ask ever was (the
    /// unparsable payload, the closed door, the non-finite wall — the
    /// wire cannot carry an infinite ask honestly).
    fn on_a11y_action(&mut self, action: A11yAction) -> bool {
        // The record's action vocabulary is the AT's value tier: a
        // question outside it (a press, a scroll, a text edit) is not a
        // value fact — refused silently, never munged (the M11 rule),
        // exactly the scope the clipboard trail drew over its chords.
        let tier = match action {
            A11yAction::SetValue(_) => alacer_core::ValueAction::SetValue,
            A11yAction::Increment => alacer_core::ValueAction::Increment,
            A11yAction::Decrement => alacer_core::ValueAction::Decrement,
            A11yAction::DefaultPress
            | A11yAction::ScrollUp(_)
            | A11yAction::ScrollDown(_)
            | A11yAction::ScrollLeft(_)
            | A11yAction::ScrollRight(_)
            | A11yAction::ReplaceSelectedText(_)
            | A11yAction::SetTextSelection(_) => return false,
        };
        // The availability tier (M22, ADR-0028): an unavailable slider
        // has no write door — every action is refused honestly, never
        // munged, and the refusal streams (the tree keeps the value the
        // app wrote). The ask never entered arithmetic — the honest
        // absence rides it (M44, ADR-0050).
        if !self.enabled {
            alacer_core::value::note_write(alacer_core::ValueRecord {
                action: tier,
                outcome: alacer_core::ValueOutcome::Refused(alacer_core::ValueRefusal::Unavailable),
                value: self.value,
                requested: None,
                target: None,
                pinned: None,
            });
            return false;
        }
        // The ask (M44, ADR-0050): the finite scalar the door computed
        // before the clamp-and-snap — the parse for `SetValue`, the step
        // arithmetic for the step tier. The note sites below carry it;
        // the wall's ask is not a finite scalar (the field's own
        // contract), so its refusal rides the absence.
        let mut asked: Option<f32> = None;
        let answered = match action {
            A11yAction::SetValue(value) => {
                // The parse is an if/else, not a match: the refusal is a
                // fact the tier records, not a silent arm.
                if let Ok(parsed) = value.trim().parse::<f32>() {
                    asked = Some(parsed);
                    self.commit(parsed, None)
                } else {
                    alacer_core::value::note_write(alacer_core::ValueRecord {
                        action: tier,
                        outcome: alacer_core::ValueOutcome::Refused(
                            alacer_core::ValueRefusal::InvalidPayload,
                        ),
                        value: self.value,
                        requested: None,
                        target: None,
                        pinned: None,
                    });
                    return false;
                }
            }
            A11yAction::Increment | A11yAction::Decrement => {
                let direction = if action == A11yAction::Increment {
                    1.0
                } else {
                    -1.0
                };
                let ask = self.value + direction * self.step;
                asked = ask.is_finite().then_some(ask);
                self.commit(ask, None)
            }
            // The tier match above routed the rest; unreachable here.
            _ => false,
        };
        // The funnel's own wall: the payload parsed but the funnel
        // carries only finite scalars — "inf" parses fine, and the wall
        // is its own fact (a different species than the parse's). The
        // delivery carries the ask; the wall's ask was never a finite
        // scalar, so its refusal carries the honest absence.
        if answered {
            alacer_core::value::note_write(alacer_core::ValueRecord {
                action: tier,
                outcome: alacer_core::ValueOutcome::Delivered,
                value: self.value,
                requested: asked,
                target: None,
                // The ask's own wall (M49, ADR-0055): a delivered write
                // the range turned back at its edge — the clamp, the
                // snap, the wall that held a no-op — names the bound it
                // pinned; an ask the landing answers exactly rides the
                // honest absence.
                pinned: asked.and_then(|ask| self.pinned_bound(ask)),
            });
        } else {
            alacer_core::value::note_write(alacer_core::ValueRecord {
                action: tier,
                outcome: alacer_core::ValueOutcome::Refused(
                    alacer_core::ValueRefusal::NonFiniteValue,
                ),
                value: self.value,
                requested: None,
                target: None,
                pinned: None,
            });
        }
        answered
    }

    fn on_pointer_event(&mut self, ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        match event {
            PointerEvent::Down { position, .. } => {
                // The wall (M22, ADR-0028): a disabled slider consumes the
                // press but arms nothing — no focus, no write, no masks,
                // and since M46 (ADR-0052) no gesture fact either: a
                // gesture that never was streams nothing, the honest
                // absence the trail's own rule names.
                if !self.enabled {
                    return EventResponse::Handled;
                }
                // The gesture's beginning (M46, ADR-0052): the press arms
                // the drag and one `Started` record streams — the value
                // the drag found (the app's own, before the press's write
                // lands), the funnel's pointer route stamping the control
                // (the deepest hit that captured, the M43 discipline at
                // the pointer tier). The moves that follow note nothing:
                // the flood rule prices the gesture, never the moves.
                // Since M48 (ADR-0054) the beginning carries no bound —
                // the landing, and so the wall, is the gesture's answer,
                // never its beginning's fact.
                self.drag_from = self.value;
                alacer_core::gesture::note_gesture(alacer_core::GestureRecord {
                    phase: alacer_core::inspect::GesturePhase::Started,
                    from: self.drag_from,
                    to: None,
                    target: None,
                    bound: None,
                });
                self.dragging = true;
                ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::FOCUS));
                if let Some(bounds) = ctx.bounds() {
                    let _ = self.commit_at(position.x, bounds, ctx);
                }
                EventResponse::Handled
            }
            PointerEvent::Move { position } => {
                if !self.dragging {
                    return EventResponse::Ignored;
                }
                match ctx.bounds() {
                    Some(bounds) => {
                        let _ = self.commit_at(position.x, bounds, ctx);
                        EventResponse::Handled
                    }
                    None => EventResponse::Ignored,
                }
            }
            PointerEvent::Up { .. } => {
                // The gesture's answer (M46, ADR-0052): the release
                // resolves the drag and one `Ended` record streams — the
                // value it left the control holding, the beginning
                // remembered beside it (each record self-contained). A
                // release with no armed drag is not a gesture: it streams
                // nothing (the honest absence). Since M48 (ADR-0054,
                // ADR-0053's first kill rule) a landing at the range's
                // edge names the wall it pinned — the bound jump the
                // *pointer* asked for, on the drag's own record.
                if self.dragging {
                    alacer_core::gesture::note_gesture(alacer_core::GestureRecord {
                        phase: alacer_core::inspect::GesturePhase::Ended,
                        from: self.drag_from,
                        to: Some(self.value),
                        target: None,
                        bound: self.landed_bound(),
                    });
                }
                self.dragging = false;
                EventResponse::Handled
            }
            // The leave ends the drag honestly (the capture released): the
            // gesture's answer streams like a release's — the landing is
            // the last value the funnel committed — and the wheel is not a
            // value gesture (M46, ADR-0052). Since M48 (ADR-0054) the
            // leave's landing names the wall it pinned exactly the
            // release's answer does: one gesture vocabulary, both doors.
            PointerEvent::Leave => {
                if self.dragging {
                    alacer_core::gesture::note_gesture(alacer_core::GestureRecord {
                        phase: alacer_core::inspect::GesturePhase::Ended,
                        from: self.drag_from,
                        to: Some(self.value),
                        target: None,
                        bound: self.landed_bound(),
                    });
                }
                self.dragging = false;
                EventResponse::Ignored
            }
            PointerEvent::Wheel { .. } => EventResponse::Ignored,
        }
    }

    fn on_key_event(&mut self, ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        // The availability tier (M22, ADR-0028): the keyboard never
        // reaches an unavailable control — it holds no focus, and a
        // routed step key is ignored so the framework keeps it.
        if !self.enabled {
            return EventResponse::Ignored;
        }
        if event.state != alacer_core::events::KeyState::Pressed {
            return EventResponse::Ignored;
        }
        let response = match event.key {
            alacer_core::events::Key::ArrowLeft | alacer_core::events::Key::ArrowDown => {
                self.step_note(-1.0, ctx)
            }
            alacer_core::events::Key::ArrowRight | alacer_core::events::Key::ArrowUp => {
                self.step_note(1.0, ctx)
            }
            alacer_core::events::Key::Home => {
                self.jump_note(self.min, alacer_core::ValueAction::JumpToMin, ctx)
            }
            alacer_core::events::Key::End => {
                self.jump_note(self.max, alacer_core::ValueAction::JumpToMax, ctx)
            }
            _ => return EventResponse::Ignored,
        };
        if response {
            EventResponse::Handled
        } else {
            EventResponse::Ignored
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Slider;
    use alacer_core::events::{
        EventCtx, Key, KeyEvent, KeyState, Modifiers, MouseButton, PointerEvent,
    };
    use alacer_core::geom::{Point, Rect, Size};
    use alacer_core::mask::Change;
    use alacer_core::widget::{A11yAction, EventResponse, Role, Widget};

    /// The float equality the tests own (the widget's own rule).
    fn same(a: f32, b: f32) -> bool {
        a.total_cmp(&b) == std::cmp::Ordering::Equal
    }

    fn arrow(key: Key) -> KeyEvent {
        KeyEvent {
            key,
            state: KeyState::Pressed,
            modifiers: Modifiers::default(),
            text: None,
        }
    }

    /// The event context the pass-1 router builds: phase plus the node's
    /// resolved frame — the widget-local math needs the frame.
    fn ctx_at(bounds: Rect) -> EventCtx {
        EventCtx::with_phase_and_bounds(alacer_core::events::EventPhase::Bubble, Some(bounds))
    }

    fn move_to(x: f32) -> PointerEvent {
        PointerEvent::Move {
            position: Point::new(x, 8.0),
        }
    }

    #[test]
    fn role_name_and_value_satisfy_the_contract() {
        let slider = Slider::new("Volume", 0.0, 100.0);
        assert_eq!(slider.role(), Role::Slider);
        assert_eq!(slider.label().resolve(), "Volume");
        assert!(slider.focusable(), "sliders hold focus");
        assert!(slider.role().requires_name());
        assert_eq!(Widget::value(&slider), Some("0".to_string()));
        assert_eq!(slider.table_slot(), None);
    }

    #[test]
    fn the_role_description_word_rides_the_builder() {
        // M116, ADR-0120: the honest absence by default, the read-as
        // role the builder mounts — the custom-control word the tree
        // says beside the generic slider role, the doors unchanged
        // beside it (the word is a word, not a wall).
        let slider = Slider::new("Rating", 0.0, 5.0);
        assert_eq!(
            Widget::role_description(&slider),
            None,
            "a slider that claims no specialization is read as the generic role — never a guessed one"
        );
        let rating = slider.role_description("star rating");
        assert_eq!(
            Widget::role_description(&rating),
            Some("star rating"),
            "the read-as role the tree carries beside the generic one"
        );
        assert!(
            rating.focusable() && Widget::enabled(&rating),
            "the word walls nothing — the slider's doors answer as ever"
        );
    }

    #[test]
    fn drag_sets_the_value_from_the_pointer_x() {
        let mut slider = Slider::new("Volume", 0.0, 100.0);
        // The widget's frame at (100, 100), 180 wide: the track travel is
        // 164 px of thumb math inside it.
        let bounds = Rect::new(Point::new(100.0, 100.0), Size::new(180.0, 30.0));
        let down = PointerEvent::Down {
            position: Point::new(190.0, 108.0),
            button: MouseButton::Left,
            click_count: 1,
        };
        let mut ctx = ctx_at(bounds);
        assert_eq!(
            slider.on_pointer_event(&mut ctx, &down),
            EventResponse::Handled
        );
        // The press lands mid-track: 90 local x, minus half a thumb, over
        // 164 travel = exactly 0.5 → the step snaps nothing away from 50.
        assert!(
            same(slider.current_value(), 50.0),
            "mid-track press = 50, got {}",
            slider.current_value()
        );
        let masks = ctx.take();
        assert!(
            masks.contains(Change::PAINT) && masks.contains(Change::A11Y),
            "the drag repaints and re-announces, got {masks:?}"
        );

        // The drag past the right edge clamps at the max.
        let mut ctx = ctx_at(bounds);
        let move_far = move_to(400.0);
        assert_eq!(
            slider.on_pointer_event(&mut ctx, &move_far),
            EventResponse::Handled
        );
        assert!(same(slider.current_value(), 100.0), "the range is a wall");

        // The release ends the gesture; the next move is a hover.
        let up = PointerEvent::Up {
            position: Point::new(400.0, 108.0),
            button: MouseButton::Left,
        };
        let mut ctx = ctx_at(bounds);
        assert_eq!(
            slider.on_pointer_event(&mut ctx, &up),
            EventResponse::Handled
        );
        let mut ctx = ctx_at(bounds);
        let hover = move_to(120.0);
        assert_eq!(
            slider.on_pointer_event(&mut ctx, &hover),
            EventResponse::Ignored,
            "a move without a press is the hover, never a write"
        );
        assert!(same(slider.current_value(), 100.0));
    }

    #[test]
    fn a_no_op_drag_move_queues_no_masks() {
        let mut slider = Slider::new("Volume", 0.0, 100.0).value(50.0);
        let bounds = Rect::new(Point::new(100.0, 100.0), Size::new(180.0, 30.0));
        let mut ctx = ctx_at(bounds);
        // The exact x the current value already rides: half the travel
        // plus half a thumb.
        let x = 100.0 + 164.0 * 0.5 + 8.0;
        assert!(slider.commit_at(x, bounds, &mut ctx));
        assert_eq!(
            ctx.take(),
            Change::empty(),
            "a write that lands where the value is queues no masks"
        );
    }

    #[test]
    fn arrows_step_and_home_end_jump() {
        let mut slider = Slider::new("Volume", 0.0, 100.0).value(50.0);
        let mut ctx = EventCtx::new();
        assert_eq!(
            slider.on_key_event(&mut ctx, &arrow(Key::ArrowRight)),
            EventResponse::Handled
        );
        assert!(same(slider.current_value(), 51.0));
        assert!(ctx.take().contains(Change::A11Y));

        let mut ctx = EventCtx::new();
        let _ = slider.on_key_event(&mut ctx, &arrow(Key::ArrowLeft));
        let _ = slider.on_key_event(&mut ctx, &arrow(Key::ArrowDown));
        assert!(same(slider.current_value(), 49.0), "down mirrors left");

        let mut ctx = EventCtx::new();
        let _ = slider.on_key_event(&mut ctx, &arrow(Key::End));
        assert!(same(slider.current_value(), 100.0));
        let mut ctx = EventCtx::new();
        let _ = slider.on_key_event(&mut ctx, &arrow(Key::Home));
        assert!(same(slider.current_value(), 0.0));

        let mut ctx = EventCtx::new();
        assert_eq!(
            slider.on_key_event(&mut ctx, &arrow(Key::Enter)),
            EventResponse::Ignored,
            "a key with no value meaning is the hover's answer"
        );
    }

    #[test]
    fn the_at_value_tier_writes_and_refuses_honestly() {
        let seen = std::rc::Rc::new(std::cell::Cell::new(0.0_f32));
        let sink = std::rc::Rc::clone(&seen);
        let mut slider = Slider::new("Volume", 0.0, 100.0).on_change(move |v| sink.set(v));

        assert!(
            slider.on_a11y_action(A11yAction::SetValue("42".to_string())),
            "an in-range numeric SetValue is answered"
        );
        assert!(same(slider.current_value(), 42.0));
        assert!(same(seen.get(), 42.0), "the handler observed the write");
        assert_eq!(Widget::value(&slider), Some("42".to_string()));

        assert!(
            !slider.on_a11y_action(A11yAction::SetValue("loud".to_string())),
            "a non-numeric SetValue is refused, never munged into a step"
        );
        assert!(same(slider.current_value(), 42.0));
        assert!(
            !slider.on_a11y_action(A11yAction::SetValue("inf".to_string())),
            "a non-finite value is not a value the widget can carry"
        );

        assert!(slider.on_a11y_action(A11yAction::Increment));
        assert!(same(slider.current_value(), 43.0));
        assert!(slider.on_a11y_action(A11yAction::Decrement));
        assert!(same(slider.current_value(), 42.0));

        assert!(
            !slider.on_a11y_action(A11yAction::DefaultPress),
            "a value control has no press action — the M11 refusal rule"
        );
    }

    #[test]
    fn every_write_clamps_and_snaps_to_the_step() {
        let mut slider = Slider::new("Volume", 0.0, 10.0).step(2.5);
        assert!(slider.on_a11y_action(A11yAction::SetValue("3.1".to_string())));
        assert!(
            same(slider.current_value(), 2.5),
            "the AT's write snaps like a drag, got {}",
            slider.current_value()
        );
        assert!(slider.on_a11y_action(A11yAction::SetValue("99".to_string())));
        assert!(same(slider.current_value(), 10.0), "the range is a wall");
    }

    #[test]
    fn programmatic_set_value_fires_no_handler() {
        let mut slider = Slider::new("Volume", 0.0, 100.0).on_change(|_| panic!("no user act"));
        slider.set_value(30.0);
        assert!(same(slider.current_value(), 30.0));
        slider.set_value(f32::NAN);
        assert!(same(slider.current_value(), 30.0), "NaN is ignored");
    }

    #[test]
    fn a_degenerate_range_or_step_is_a_panic() {
        let result = std::panic::catch_unwind(|| Slider::new("Broken", 10.0, 0.0));
        assert!(result.is_err(), "min >= max has no value to carry");
        let result = std::panic::catch_unwind(|| Slider::new("Broken", 0.0, 10.0).step(0.0));
        assert!(result.is_err(), "a zero step divides by zero");
    }

    #[test]
    fn a_disabled_slider_refuses_every_write_door() {
        // M22, ADR-0028: the AT tier, the pointer, and the keys all refuse
        // honestly — the value the tree carries is the app's, and the
        // refusal queues nothing.
        let mut slider = Slider::new("Volume", 0.0, 100.0)
            .enabled(false)
            .on_change(|_| panic!("an unavailable slider must not write"));
        let mut ctx = EventCtx::new();

        for action in [
            A11yAction::SetValue("42".to_string()),
            A11yAction::Increment,
            A11yAction::Decrement,
            A11yAction::DefaultPress,
        ] {
            assert!(
                !slider.on_a11y_action(action),
                "an unavailable value control has no write door"
            );
        }

        let down = PointerEvent::Down {
            position: Point::new(50.0, 8.0),
            button: alacer_core::events::MouseButton::Left,
            click_count: 1,
        };
        assert_eq!(
            slider.on_pointer_event(&mut ctx, &down),
            EventResponse::Handled,
            "the wall consumes the gesture"
        );
        assert!(
            ctx.take().is_empty(),
            "a refused gesture queues no masks — an idle frame"
        );
        assert_eq!(
            slider.on_key_event(&mut ctx, &arrow(Key::ArrowRight)),
            EventResponse::Ignored,
            "the keyboard never reaches an unavailable control"
        );
        assert!(!slider.focusable(), "an unavailable control holds no focus");
        assert!(
            same(slider.current_value(), 0.0),
            "the refusals wrote nothing"
        );

        // The write answers the move (the M21 idle-frame property).
        assert!(!slider.set_enabled(false), "already unavailable");
        assert!(slider.set_enabled(true), "the write moved");
        assert!(slider.is_enabled());
    }
}
