//! The tab tier (M127, ADR-0131): the page selector and the named
//! strip it reads as.
//!
//! "This selects a page" was a vocabulary hole: an app wiring a tab
//! strip reached for a row of buttons — the wrong shape (a button's
//! activation is a *press* with no after-state, a tab's activation
//! *selects the page*, and the AT's vocabulary names the difference:
//! AccessKit's `Tab` role is its own fact) — or for bare labels
//! wearing no selection fact at all. [`Role::Tab`] carries the
//! "selects a page" fact, the selection riding the selected word the
//! tree already carries ([`Widget::selected`], AccessKit's
//! `Selected`), and [`Role::TabList`] the named strip the set reads
//! as — the radio tier's own member-and-container shape (ADR-0128) at
//! the page tier.
//!
//! Three doors, one selection, one contract: a click, the Space key
//! while focused, and the AccessKit default action all *select* — the
//! selected page never deselects itself. A redundant ask (the second
//! click, the second Space, the AT's ask on the selected page) is
//! consumed and moves nothing: the widget's own doors request no masks
//! and fire no handler — the M21 idle-frame property, at the widget
//! seam, the radio's rule restated. The a11y door answers `true` for
//! every select ask on an available tab — the ask is the tab's own
//! tier — and the re-announcement it costs rides the dispatch funnel's
//! coarse `consumed` contract (the funnel requests `PAINT | A11Y` for
//! every consumed ask; a redundant select's delta is empty): the one
//! coarse corner, named here where the consumer can read it.
//! Exclusivity — the sibling that deselects when this page becomes the
//! selection — is the app's wiring: the [`Tab::on_select`] handler is
//! where the strip's writer clears the others (the framework never
//! rewrites widgets it does not own, A1). The one deselect door is the
//! programmatic write ([`Tab::set_selected`], view reconciliation) —
//! programmatic state, never a user door, the checkbox's own rule.
//!
//! The widget never writes a11y directly (A1: masks are the only
//! currency), and the keyboard's activation names itself (M70,
//! ADR-0076): the Space-select streams one `ActionRecord` with
//! `Keyboard` beside it — answered only when the selection moved, the
//! redundant ask streaming nothing (one fact per trail, the M39 rule
//! at the activation tier).

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use alacer_core::animation::{AnimatedProperty, AnimatedValue, Animation, Timeline};
use alacer_core::color::Color;
use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState, PointerEvent};
use alacer_core::geom::Point;
use alacer_core::scene::PaintCtx;
use alacer_core::style::{MeasureSpec, Style, TextSpec};
use alacer_core::time::TimeSeam;
use alacer_core::widget::{A11yAction, EventResponse, LabelSource, Role, Widget};

/// The default duration of the tab indicator's optional motion (M271).
pub const DEFAULT_INDICATOR_DURATION: Duration = Duration::from_millis(140);

/// The shared state of a [`TabList`] and its [`Tab`]s (M271): one active
/// page, one selection, and the names the strip walks. The strip is the
/// composite's one tab stop, so the active page is a handle fact - the
/// `aria-activedescendant` shape the frozen tree has no node word for
/// (M188, ADR-0193).
#[derive(Debug, Default)]
struct TabStripState {
    names: Vec<String>,
    active: usize,
    selected: Option<usize>,
}

/// The shared handle a [`TabList`] and its [`Tab`]s read (the
/// [`crate::SplitHandle`] precedent): the roving active page and the
/// selection it activates.
#[derive(Debug, Clone, Default)]
pub struct TabStripHandle(Arc<Mutex<TabStripState>>);

impl TabStripHandle {
    /// An empty strip handle.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, TabStripState> {
        match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Registers a tab at `index` with its name. Idempotent: a second
    /// registration keeps the recorded name and state.
    pub fn register(&self, index: usize, name: impl Into<String>) {
        let mut state = self.lock();
        if state.names.len() <= index {
            state.names.resize(index + 1, String::new());
        }
        if state.names[index].is_empty() {
            state.names[index] = name.into();
        }
    }

    /// How many pages the strip has registered.
    #[must_use]
    pub fn count(&self) -> usize {
        self.lock().names.len()
    }

    /// The active page's index (the header the arrows stand on).
    #[must_use]
    pub fn active(&self) -> usize {
        self.lock().active
    }

    /// The selected page's index, if any.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.lock().selected
    }

    /// Whether the page at `index` is the selection.
    #[must_use]
    pub fn is_selected(&self, index: usize) -> bool {
        self.lock().selected == Some(index)
    }

    /// The page's registered name, if it has one.
    #[must_use]
    pub fn name(&self, index: usize) -> Option<String> {
        self.lock()
            .names
            .get(index)
            .filter(|name| !name.is_empty())
            .cloned()
    }

    /// Selects `index` and makes it active. Answers whether the selection
    /// moved (an out-of-range index or the current page answers `false`).
    #[must_use]
    pub fn select(&self, index: usize) -> bool {
        let mut state = self.lock();
        if index >= state.names.len() || state.selected == Some(index) {
            return false;
        }
        state.selected = Some(index);
        state.active = index;
        true
    }

    /// Clears the selection (the programmatic deselect door). Answers
    /// whether it moved.
    #[must_use]
    pub fn clear_selection(&self) -> bool {
        let mut state = self.lock();
        if state.selected.is_none() {
            return false;
        }
        state.selected = None;
        true
    }

    /// Moves the active page by `delta`, clamped to the ends (arrows do
    /// not wrap). Answers whether it moved.
    #[must_use]
    pub fn move_active(&self, delta: isize) -> bool {
        let mut state = self.lock();
        if state.names.is_empty() {
            return false;
        }
        let next = state
            .active
            .saturating_add_signed(delta)
            .min(state.names.len() - 1);
        if next == state.active {
            return false;
        }
        state.active = next;
        true
    }

    /// Stands on `index`. Answers whether the active page moved.
    #[must_use]
    pub fn set_active(&self, index: usize) -> bool {
        let mut state = self.lock();
        if index >= state.names.len() || index == state.active {
            return false;
        }
        state.active = index;
        true
    }
}

/// A page selector with a mandatory name (ADR-5: an unnamed tab is a
/// bare mark) and the selection the a11y tree announces — the page the
/// strip's content shows, said by the tree.
///
/// # Examples
///
/// ```rust
/// use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState, Modifiers};
/// use alacer_core::widget::{EventResponse, Role, Widget};
/// use alacer_widgets::Tab;
///
/// let mut tab = Tab::new("General");
/// let mut ctx = EventCtx::new();
/// let space = KeyEvent {
///     key: Key::Space,
///     state: KeyState::Pressed,
///     modifiers: Modifiers::default(),
///     text: None,
/// };
/// assert_eq!(tab.on_key_event(&mut ctx, &space), EventResponse::Handled);
/// assert!(tab.is_selected());
/// assert_eq!(tab.role(), Role::Tab);
/// ```
///
/// # Accessibility
///
/// Role `tab`; the accessible name is the tab's name, with an optional
/// description. It exposes the selected state and advertises the default
/// press action, which selects it.
///
/// # Keyboard
///
/// Space selects the focused tab on key press; a redundant ask (already
/// selected) moves nothing.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the tab holds independent one-bit facts the doors answer - selected, enabled, focused, and the indicator's animation flag; a bundle or state machine would trade every direct read for nothing (the PaintCtx precedent)"
)]
pub struct Tab {
    name: String,
    /// The help text the a11y tree carries beside the name (M95,
    /// ADR-0099); `None` is the honest absence.
    description: Option<String>,
    selected: bool,
    enabled: bool,
    on_select: Option<Box<dyn FnMut(bool)>>,
    focused: bool,
    /// The app's accent override; `None` borrows the theme's accent
    /// role at paint time (ADR-0079).
    accent: Option<Color>,
    /// The app's text-color override; `None` borrows the theme's text
    /// role at paint time (ADR-0079).
    text_color: Option<Color>,
    font_size: f32,
    /// The strip this page belongs to, if any: the handle owns the
    /// selection and the roving active page (M271).
    strip: Option<(TabStripHandle, usize)>,
    /// Whether the selected underline animates (M271).
    indicator_animated: bool,
    /// The underline's motion duration.
    indicator_duration: Duration,
    /// The underline's sampled progress, `0.0` to `1.0`.
    indicator_progress: f32,
    /// The M251 timeline the underline rides.
    indicator_timeline: Timeline,
    /// The running underline animation's id.
    indicator_animation: Option<alacer_core::animation::AnimationId>,
    /// Intermediate underline frames painted (zero under reduced motion).
    indicator_frames: u32,
    style: Style,
}

impl Tab {
    /// A tab labeled `name`, initially unselected.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: None,
            selected: false,
            enabled: true,
            on_select: None,
            focused: false,
            accent: None,
            text_color: None,
            font_size: crate::theme::Typography::CANON.body,
            strip: None,
            indicator_animated: false,
            indicator_duration: DEFAULT_INDICATOR_DURATION,
            indicator_progress: 1.0,
            indicator_timeline: Timeline::new(),
            indicator_animation: None,
            indicator_frames: 0,
            style: Style::default(),
        }
    }

    /// Joins the page to a strip at `index` (M271): the handle owns the
    /// selection from then on and the strip, not the page, is the tab
    /// stop. An initially selected page becomes the handle's selection.
    #[must_use]
    pub fn in_strip(mut self, strip: TabStripHandle, index: usize) -> Self {
        strip.register(index, self.name.clone());
        if self.selected {
            let _ = strip.select(index);
        }
        self.strip = Some((strip, index));
        self
    }

    /// Enables the selected underline's motion (M271), driven by the M251
    /// timeline.
    #[must_use]
    pub fn animated_indicator(mut self, animated: bool) -> Self {
        self.indicator_animated = animated;
        if animated {
            self.indicator_progress = 0.0;
            self.start_indicator();
        }
        self
    }

    /// The underline motion's duration.
    #[must_use]
    pub fn indicator_duration(mut self, duration: Duration) -> Self {
        self.indicator_duration = duration;
        self
    }

    /// The underline's current progress, `0.0` to `1.0` (a tab with no
    /// motion answers `1.0`).
    #[must_use]
    pub fn indicator_progress(&self) -> f32 {
        if self.indicator_animated {
            self.indicator_progress
        } else {
            1.0
        }
    }

    /// Intermediate underline frames painted. Reduced motion keeps this at
    /// zero: the motion completes without a frame.
    #[must_use]
    pub const fn indicator_frames(&self) -> u32 {
        self.indicator_frames
    }

    /// Advances the underline motion one frame from `clock`.
    pub fn tick_indicator(&mut self, clock: &dyn TimeSeam) -> alacer_core::Change {
        let Some(id) = self.indicator_animation else {
            return alacer_core::Change::empty();
        };
        let frame = self.indicator_timeline.tick(clock);
        let mut changed = alacer_core::Change::empty();
        for report in &frame.reports {
            if report.id == id
                && let AnimatedValue::Scalar(value) = report.value
            {
                self.indicator_progress = value;
                changed |= report.mask;
            }
        }
        if !frame.is_idle() {
            self.indicator_frames = self.indicator_frames.saturating_add(1);
        }
        if self.indicator_timeline.is_idle() {
            self.indicator_progress = 1.0;
            self.indicator_animation = None;
        }
        changed
    }

    /// The fact-aware underline frame: with reduced motion on the motion
    /// completes at once and counts no frame.
    pub fn tick_indicator_with_reduced_motion(
        &mut self,
        clock: &dyn TimeSeam,
        reduced_motion: bool,
    ) -> alacer_core::Change {
        if reduced_motion {
            let changed = self.indicator_animation.is_some()
                && self.indicator_progress.total_cmp(&1.0) != std::cmp::Ordering::Equal;
            self.indicator_progress = 1.0;
            self.indicator_timeline.clear();
            self.indicator_animation = None;
            return if changed {
                alacer_core::Change::PAINT
            } else {
                alacer_core::Change::empty()
            };
        }
        self.tick_indicator(clock)
    }

    /// Starts the underline tween from the current progress to full.
    fn start_indicator(&mut self) {
        if !self.indicator_animated {
            self.indicator_progress = 1.0;
            return;
        }
        if !self.is_selected() {
            self.indicator_progress = 0.0;
            return;
        }
        self.indicator_timeline.clear();
        self.indicator_animation = Some(
            self.indicator_timeline.play(
                AnimatedProperty::Opacity,
                Animation::tween_f32(self.indicator_progress, 1.0, self.indicator_duration)
                    .with_easing(alacer_core::animation::Easing::EaseOutCubic),
            ),
        );
    }

    /// Initial availability (M22, ADR-0028). An unavailable tab paints
    /// muted, holds no focus, and refuses every select door honestly —
    /// the AT reads the refusal before it happens.
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Initial selection state: `true` mounts the tab as the strip's
    /// selection — the page the strip's content shows.
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        match &self.strip {
            Some((strip, index)) => {
                if selected {
                    let _ = strip.select(*index);
                }
            }
            None => self.selected = selected,
        }
        if selected {
            self.start_indicator();
        }
        self
    }

    /// Installs the selection handler; invoked with `true` after the
    /// tab *became* the selection (click, Space, a11y action). A
    /// redundant ask moves nothing and fires nothing — the idle-frame
    /// property at the handler seam too.
    #[must_use]
    pub fn on_select(mut self, handler: impl FnMut(bool) + 'static) -> Self {
        self.on_select = Some(Box::new(handler));
        self
    }

    /// The description (M95, ADR-0099): the help text beside the name.
    /// Without it the tab announces the honest absence.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Accent color of the underline and the focus ring. Without it
    /// the tab borrows the theme's accent role at paint time
    /// (ADR-0079).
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

    /// Current selection state (test introspection): the strip's answer
    /// when the page belongs to one, its own otherwise.
    #[must_use]
    pub fn is_selected(&self) -> bool {
        match &self.strip {
            Some((strip, index)) => strip.is_selected(*index),
            None => self.selected,
        }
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

    /// The one deselect door: sets the selection in place (view
    /// reconciliation). Fires no handler — programmatic state, never a
    /// user door. The *user's* doors select and never deselect; this
    /// write is how the app's wiring clears a tab when another becomes
    /// the selection.
    pub fn set_selected(&mut self, selected: bool) {
        match &self.strip {
            Some((strip, index)) => {
                if selected {
                    let _ = strip.select(*index);
                } else if strip.selected() == Some(*index) {
                    let _ = strip.clear_selection();
                }
            }
            None => self.selected = selected,
        }
        if selected {
            self.start_indicator();
        }
    }

    /// Replaces the accessible name in place (view reconciliation).
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// The one description write (M95, ADR-0099, view reconciliation):
    /// `None` clears to the honest absence. Report whether the text
    /// moved — the caller requests `A11Y` only when this answers
    /// `true`, so a write that lands where the text already is queues
    /// nothing (the M21 idle-frame property, at the description tier).
    pub fn set_description(&mut self, description: Option<String>) -> bool {
        if self.description == description {
            return false;
        }
        self.description = description;
        true
    }

    /// Replaces the selection handler in place (view reconciliation).
    /// `None` detaches it.
    pub fn set_on_select(&mut self, handler: Option<Box<dyn FnMut(bool)>>) {
        self.on_select = handler;
    }

    /// The one select path: a selected tab is already the selection —
    /// the ask is consumed and moves nothing (`false`, no masks, no
    /// handler: the M21 idle frame); an unselected tab becomes the
    /// selection (`true`, the caller requests the masks the move
    /// costs, the handler seeing the new state). The availability tier
    /// guards the funnel's single entry (M22, ADR-0028): an
    /// unavailable tab refuses, never munges (the M11 rule).
    fn select(&mut self, ctx: Option<&mut EventCtx>) -> bool {
        if !self.enabled || self.is_selected() {
            return false;
        }
        match &self.strip {
            Some((strip, index)) => {
                let _ = strip.select(*index);
            }
            None => self.selected = true,
        }
        self.start_indicator();
        if let Some(ctx) = ctx {
            ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::A11Y));
        }
        if let Some(handler) = &mut self.on_select {
            handler(true);
        }
        true
    }

    /// Intrinsic size: the page's word, the underline the selection
    /// paints beneath it — the strip's own discipline keeps the glyph
    /// math font-free.
    fn intrinsic(&self) -> alacer_core::geom::Size {
        let text = alacer_core::text_seam::with_seam(|seam| {
            seam.measure(
                &TextSpec {
                    text: self.name.clone(),
                    font_id: 0,
                    font_size: self.font_size,
                },
                None,
            )
        });
        alacer_core::geom::Size::new(text.width + 4.0, text.height.max(20.0) + 4.0)
    }
}

impl Widget for Tab {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Tab
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    /// The description tier (M95, ADR-0099): the help text beside the
    /// name, the honest absence when the tab has nothing to explain.
    fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    fn style(&self) -> Style {
        Style {
            padding: crate::theme::Spacing::COMFORTABLE.xs,
            ..self.style.clone()
        }
    }

    /// The selected word (M108, ADR-0112's contract at the page tier):
    /// the fact the tree carries — the page the strip's content shows,
    /// the word the AT announces as "selected".
    fn selected(&self) -> Option<bool> {
        Some(self.is_selected())
    }

    /// The availability tier (M22, ADR-0028): the flag the a11y tree
    /// carries — an unavailable tab reports itself before the AT tries
    /// the select it will refuse.
    fn enabled(&self) -> bool {
        self.enabled
    }

    /// A tab is a stop on its own; inside a strip the strip is the one tab
    /// stop and the roving active page rides the handle (M271).
    fn focusable(&self) -> bool {
        self.enabled && self.strip.is_none()
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        let size = ctx.size();
        // The borrowed roles resolve per paint pass (ADR-0079); the
        // look still tells the truth the tree carries (M22, ADR-0028):
        // an unavailable tab paints the muted text role, and the
        // selected tab paints the accent — the page the strip shows
        // reads as the page it is.
        let palette = ctx.palette();
        let selected = self.is_selected();
        let label_color = if self.enabled {
            if selected {
                self.accent.unwrap_or(palette.accent)
            } else {
                self.text_color.unwrap_or(palette.text)
            }
        } else {
            palette.text_muted
        };

        // The focus indicator (M284, WCAG 2.4.7): the keyboard walk's
        // landing paints an inset ring in the tab's accent, on the
        // surface the strip sits on (4.78:1) — the flag set_focused
        // records, now read by the paint.
        if self.focused && self.enabled {
            crate::paint_focus_ring(
                ctx,
                (size.width, size.height),
                crate::theme::Radius::CANON.sm,
                self.accent.unwrap_or(palette.accent),
            );
        }

        // The label, the page's own word.
        alacer_core::text_seam::with_seam(|seam| {
            let layout = seam.layout_glyphs(&self.name, self.font_size, None);
            let text_origin = Point::new(2.0, (size.height - layout.height).max(0.0) * 0.5);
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

            // The selected page's underline: the accent fact the
            // glyphs sit on — deterministic pixels with no glyph
            // dependency (the snapshot corpus stays font-free).
            if selected && self.enabled {
                let progress = self.indicator_progress().clamp(0.0, 1.0);
                let accent =
                    self.accent
                        .unwrap_or(palette.accent)
                        .with_alpha(alacer_core::num::f32_to_u8(
                            f32::from(self.accent.unwrap_or(palette.accent).a) * progress,
                        ));
                ctx.push_quad(alacer_core::scene::Quad::filled(
                    alacer_core::geom::Rect::new(
                        Point::new(0.0, size.height - 2.0),
                        alacer_core::geom::Size::new(layout.width.max(size.width) * progress, 2.0),
                    ),
                    accent,
                ));
            }
        });
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Fixed(self.intrinsic()))
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    /// The action tier (M156, ADR-0161): the select the door answers,
    /// said while the tab is available — the word is the door's own
    /// answer, so a closed door (the M22 availability tier) advertises
    /// none.
    fn a11y_actions(&self) -> alacer_core::widget::A11yActions {
        if self.enabled() {
            alacer_core::widget::A11yActions::DEFAULT_PRESS
        } else {
            alacer_core::widget::A11yActions::empty()
        }
    }

    fn on_a11y_action(&mut self, action: A11yAction) -> bool {
        // The availability tier (M22, ADR-0028): an unavailable tab
        // has no write door — the select is refused honestly, never
        // munged (the M11 rule).
        if !self.enabled {
            return false;
        }
        if action == A11yAction::DefaultPress {
            // The a11y path has no EventCtx; the dispatch funnel queues
            // `PAINT | A11Y` itself when the door consumes — the door
            // answers every select ask on an available tab (the ask is
            // the tab's own tier), the redundant one landing where the
            // selection already was: the one coarse corner the
            // funnel's `consumed` contract pays, named at the module
            // docs. The select itself is handler-first, exactly like
            // Button's press path.
            let _ = self.select(None);
            return true;
        }
        false
    }

    fn on_pointer_event(&mut self, ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        match event {
            PointerEvent::Down { .. } => {
                // The wall (M22, ADR-0028): a disabled tab consumes the
                // press but requests nothing — no focus, no repaint.
                if !self.enabled {
                    return EventResponse::Handled;
                }
                ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::FOCUS));
                EventResponse::Handled
            }
            PointerEvent::Up { .. } => {
                // A redundant ask is consumed and moves nothing — no
                // masks, no handler: the idle frame (the M21 property
                // at the widget's own doors).
                let _ = self.select(Some(ctx));
                EventResponse::Handled
            }
            PointerEvent::Move { .. } | PointerEvent::Wheel { .. } | PointerEvent::Leave => {
                EventResponse::Ignored
            }
        }
    }

    fn on_key_event(&mut self, ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        if event.state == alacer_core::events::KeyState::Pressed
            && event.key == alacer_core::events::Key::Space
        {
            // The keyboard activation names itself (M70, ADR-0076):
            // the select-on-press ride — the focused tab answering
            // Space like a click — streams one `ActionRecord` with
            // `Keyboard` beside it, *answered only when the selection
            // moved*: a redundant ask moves nothing and streams
            // nothing (one fact per trail, the M39 rule at the
            // activation tier; the route the funnel's own record does
            // not munge). The stamp rides the key route's guard (M45,
            // ADR-0051) — the focused control's id, never guessed at
            // the note site. One branch when nobody listens (the A7
            // idle contract).
            let moved = self.select(Some(ctx));
            if moved {
                alacer_core::action::note_action(alacer_core::ActionRecord {
                    ask: alacer_core::inspect::ActionAsk::Press,
                    target: None,
                    outcome: alacer_core::inspect::ActionOutcome::Delivered,
                    rider: alacer_core::inspect::ActionRider::Keyboard,
                });
            }
            return EventResponse::Handled;
        }
        EventResponse::Ignored
    }
}

/// The named strip a set of tabs reads as (the tab tier's container
/// half, M127, ADR-0131): the strip word the AT announces before it
/// walks the pages. Children ride the arena exactly as a
/// [`crate::Row`]'s do — the strip is the pages' layout (a horizontal
/// run, the shape a tab strip is), never a second channel to them.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::TabList;
///
/// let strip = TabList::new("Settings pages").gap(4.0);
/// assert_eq!(strip.role(), Role::TabList);
/// assert_eq!(strip.style().gap, 4.0);
/// ```
///
/// # Accessibility
///
/// Role `tab_list`; the accessible name is the strip's name. It exposes no
/// value, states or actions, and advertises nothing.
///
/// # Keyboard
///
/// None: it is not focusable (the tabs hold the focus).
pub struct TabList {
    name: String,
    /// The shared roving handle, when the strip is a composite (M271).
    strip: Option<TabStripHandle>,
    focused: bool,
    style: Style,
}

impl TabList {
    /// A tab strip labeled `name` — an unnamed strip reads as a bare
    /// box, the set the AT cannot name is a set it cannot walk (ADR-5).
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            strip: None,
            focused: false,
            style: Style::row(),
        }
    }

    /// Makes the strip a composite tab stop over `handle` (M271): the
    /// arrows rove the active page and activate it. Without a handle the
    /// strip is the plain layout it always was.
    #[must_use]
    pub fn strip(mut self, handle: TabStripHandle) -> Self {
        self.strip = Some(handle);
        self
    }

    /// The shared handle, if the strip is a composite.
    #[must_use]
    pub fn handle(&self) -> Option<TabStripHandle> {
        self.strip.clone()
    }

    /// Gap between the pages.
    #[must_use]
    pub fn gap(mut self, gap: f32) -> Self {
        self.style.gap = gap;
        self
    }

    /// Uniform padding.
    #[must_use]
    pub fn padding(mut self, padding: f32) -> Self {
        self.style.padding = padding;
        self
    }

    /// Grow factor.
    #[must_use]
    pub fn grow(mut self, grow: f32) -> Self {
        self.style.grow = grow;
        self
    }

    /// Fixed height.
    #[must_use]
    pub fn height(mut self, height: f32) -> Self {
        self.style.size.height = Some(height);
        self
    }

    /// Fixed width.
    #[must_use]
    pub fn width(mut self, width: f32) -> Self {
        self.style.size.width = Some(width);
        self
    }

    /// Shared-borrow layout style access for view reconciliation (§6.1):
    /// patches write styles in place instead of rebuilding the widget.
    #[must_use]
    pub const fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }

    /// Replaces the strip's accessible name in place (view
    /// reconciliation).
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// Builds the boxed widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for TabList {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::TabList
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn style(&self) -> Style {
        self.style.clone()
    }

    /// The composite's one tab stop: a strip with a roving handle holds the
    /// focus; the plain layout holds none.
    fn focusable(&self) -> bool {
        self.strip.is_some()
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        if self.focused && self.strip.is_some() {
            crate::paint_focus_ring(
                ctx,
                (ctx.size().width, ctx.size().height),
                crate::theme::Radius::CANON.sm,
                ctx.palette().accent,
            );
        }
    }

    fn on_pointer_event(&mut self, ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        match event {
            PointerEvent::Down { .. } if self.strip.is_some() => {
                ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::FOCUS));
                EventResponse::Handled
            }
            PointerEvent::Down { .. }
            | PointerEvent::Up { .. }
            | PointerEvent::Move { .. }
            | PointerEvent::Wheel { .. }
            | PointerEvent::Leave => EventResponse::Ignored,
        }
    }

    fn on_key_event(&mut self, ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        if event.state != KeyState::Pressed {
            return EventResponse::Ignored;
        }
        let Some(strip) = &self.strip else {
            return EventResponse::Ignored;
        };
        let moved = match event.key {
            Key::ArrowLeft => strip.move_active(-1),
            Key::ArrowRight => strip.move_active(1),
            Key::Home => strip.set_active(0),
            Key::End => {
                let last = strip.count().saturating_sub(1);
                strip.set_active(last)
            }
            Key::Enter | Key::Space => false,
            _ => return EventResponse::Ignored,
        };
        // Automatic activation: the active page becomes the selection (the
        // documented roving rule), even when Home/End landed where the
        // active index already was - the selection may still be elsewhere.
        let selected = strip.select(strip.active());
        if moved || selected {
            ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::A11Y));
        }
        EventResponse::Handled
    }
}

#[cfg(test)]
mod tests {
    use super::{Tab, TabList, TabStripHandle};
    use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState, Modifiers, PointerEvent};
    use alacer_core::geom::Point;
    use alacer_core::mask::Change;
    use alacer_core::time::ManualClock;
    use alacer_core::widget::{A11yAction, EventResponse, Role, Widget};
    use std::time::Duration;

    fn space() -> KeyEvent {
        KeyEvent {
            key: Key::Space,
            state: KeyState::Pressed,
            modifiers: Modifiers::default(),
            text: None,
        }
    }

    fn enter() -> KeyEvent {
        KeyEvent {
            key: Key::Enter,
            state: KeyState::Pressed,
            modifiers: Modifiers::default(),
            text: None,
        }
    }

    fn click(ctx: &mut EventCtx, tab: &mut Tab) {
        let down = PointerEvent::Down {
            position: Point::new(4.0, 4.0),
            button: alacer_core::events::MouseButton::Left,
            click_count: 1,
        };
        let up = PointerEvent::Up {
            position: Point::new(4.0, 4.0),
            button: alacer_core::events::MouseButton::Left,
        };
        assert_eq!(tab.on_pointer_event(ctx, &down), EventResponse::Handled);
        assert_eq!(tab.on_pointer_event(ctx, &up), EventResponse::Handled);
    }

    #[test]
    fn role_name_and_selection_state_satisfy_the_contract() {
        let tab = Tab::new("Inbox");
        assert_eq!(tab.role(), Role::Tab);
        assert_eq!(tab.label().resolve(), "Inbox");
        assert!(tab.focusable(), "tabs hold focus");
        assert!(tab.role().requires_name());
        assert_eq!(
            Widget::selected(&tab),
            Some(false),
            "an unselected page announces the fact, never the absence — the strip's own shape"
        );
        let strip = TabList::new("Mailboxes");
        assert_eq!(strip.role(), Role::TabList);
        assert_eq!(strip.label().resolve(), "Mailboxes");
        assert!(strip.role().requires_name());
        assert!(
            !strip.focusable(),
            "the strip is the pages' layout — the pages hold the focus, never the container"
        );
    }

    #[test]
    fn click_selects_and_requests_paint_plus_a11y() {
        let mut tab = Tab::new("Inbox");
        let mut ctx = EventCtx::new();
        click(&mut ctx, &mut tab);
        assert!(tab.is_selected(), "click selects");
        let masks = ctx.take();
        assert!(
            masks.contains(Change::PAINT) && masks.contains(Change::A11Y),
            "the selection repaints and re-announces, got {masks:?}"
        );
    }

    #[test]
    fn space_selects_and_enter_is_handed_on() {
        // The tab's keyboard verb is its own: Space selects (the radio
        // vocabulary's own verb at the selection tier), Enter is handed
        // on — not the tab's key.
        let mut tab = Tab::new("Inbox");
        let mut ctx = EventCtx::new();
        assert_eq!(tab.on_key_event(&mut ctx, &space()), EventResponse::Handled);
        assert!(tab.is_selected(), "Space selects");
        let masks = ctx.take();
        assert!(masks.contains(Change::A11Y), "the selection re-announces");

        let mut ctx = EventCtx::new();
        assert_eq!(
            tab.on_key_event(&mut ctx, &enter()),
            EventResponse::Ignored,
            "Enter is handed on — not the tab's key"
        );
    }

    #[test]
    fn a_redundant_ask_is_the_idle_frame() {
        // The second click on the selected page: consumed, moves
        // nothing, fires nothing — no masks from the select funnel, the
        // M21 idle frame. The press's own arm (the pointer door's
        // PAINT | FOCUS, every press's shape) rides beside it; the
        // re-announcement is what the idle frame never queues.
        let mut tab = Tab::new("Inbox")
            .selected(true)
            .on_select(|_| panic!("a redundant ask fires nothing"));
        let mut ctx = EventCtx::new();
        click(&mut ctx, &mut tab);
        assert!(tab.is_selected(), "the selection never moved");
        let masks = ctx.take();
        assert!(
            masks.contains(Change::PAINT) && masks.contains(Change::FOCUS),
            "the press arms the pointer door, got {masks:?}"
        );
        assert!(
            !masks.contains(Change::A11Y),
            "the idle frame re-announces nothing — the select's delta is empty"
        );

        // The AT's ask on the selected page: the door answers (the ask
        // is the tab's own tier), the funnel's coarse `consumed`
        // contract the one corner — the widget's own doors moved
        // nothing.
        assert!(tab.on_a11y_action(A11yAction::DefaultPress));
    }

    #[test]
    fn a_disabled_tab_refuses_every_select_door() {
        // M22, ADR-0028: the AT tier is refused, the pointer arms
        // nothing, Space writes nothing, and the write that moved the
        // flag is the only mask the tier costs.
        let mut tab = Tab::new("Archive")
            .enabled(false)
            .on_select(|_| panic!("an unavailable tab must not select"));
        let mut ctx = EventCtx::new();

        assert!(
            !tab.on_a11y_action(A11yAction::DefaultPress),
            "an unavailable tab has no write door"
        );
        assert_eq!(
            tab.on_pointer_event(
                &mut ctx,
                &PointerEvent::Down {
                    position: Point::new(4.0, 4.0),
                    button: alacer_core::events::MouseButton::Left,
                    click_count: 1,
                }
            ),
            EventResponse::Handled,
            "the wall consumes the press"
        );
        assert!(
            ctx.take().is_empty(),
            "a refused press queues no masks — an idle frame"
        );
        assert_eq!(
            tab.on_key_event(&mut ctx, &space()),
            EventResponse::Handled,
            "Space is the activation key, so the event is handled…"
        );
        assert!(
            ctx.take().is_empty(),
            "…but the refused select queues no masks"
        );
        assert!(!tab.focusable(), "an unavailable control holds no focus");

        // The write answers the move (the M21 idle-frame property).
        assert!(!tab.set_enabled(false), "already unavailable");
        assert!(tab.set_enabled(true), "the write moved");
        assert!(tab.is_enabled());
    }

    #[test]
    fn the_description_and_programmatic_writes_answer_the_contract() {
        // M95, ADR-0099: the honest absence by default, the help text
        // the builder mounts, and the one write whose moved answer is
        // the only mask the tier costs.
        let mut tab = Tab::new("Inbox").on_select(|_| panic!("no programmatic select"));
        assert_eq!(
            Widget::description(&tab),
            None,
            "an undescribed tab announces the absence"
        );
        tab = tab.description("The mail the inbox holds");
        assert_eq!(
            Widget::description(&tab),
            Some("The mail the inbox holds"),
            "the help text the tree carries beside the name"
        );
        assert!(
            !tab.set_description(Some("The mail the inbox holds".to_string())),
            "the idle write answers false — no masks"
        );
        assert!(tab.set_description(None), "clearing to the absence moved");

        // The one deselect door: programmatic state, never a user door.
        tab.set_selected(true);
        assert!(tab.is_selected());
        tab.set_selected(false);
        assert!(!tab.is_selected());
        tab.set_name("Junk");
        assert_eq!(tab.label().resolve(), "Junk");
    }

    fn left() -> KeyEvent {
        KeyEvent::pressed(Key::ArrowLeft)
    }

    fn right() -> KeyEvent {
        KeyEvent::pressed(Key::ArrowRight)
    }

    #[test]
    fn the_strip_roves_with_arrows_and_home_end() {
        let handle = TabStripHandle::new();
        let first = Tab::new("General").in_strip(handle.clone(), 0);
        let second = Tab::new("Editor").in_strip(handle.clone(), 1);
        let third = Tab::new("Terminal").in_strip(handle.clone(), 2);
        assert!(!first.focusable(), "the strip is the one tab stop");
        let mut strip = TabList::new("Pages").strip(handle.clone());
        assert!(strip.focusable(), "the composite holds the focus");

        let mut ctx = EventCtx::new();
        assert_eq!(
            strip.on_key_event(&mut ctx, &right()),
            EventResponse::Handled
        );
        assert_eq!(handle.active(), 1);
        assert_eq!(handle.selected(), Some(1), "automatic activation");
        assert!(second.is_selected());
        assert!(!first.is_selected());
        assert!(
            ctx.take().contains(Change::A11Y),
            "the selection re-announces"
        );

        let mut ctx = EventCtx::new();
        let _ = strip.on_key_event(&mut ctx, &KeyEvent::pressed(Key::End));
        assert_eq!(handle.active(), 2);
        assert!(third.is_selected());
        let mut ctx = EventCtx::new();
        let _ = strip.on_key_event(&mut ctx, &KeyEvent::pressed(Key::Home));
        assert_eq!(handle.active(), 0);
        assert!(first.is_selected());
        let mut ctx = EventCtx::new();
        let _ = strip.on_key_event(&mut ctx, &left());
        assert_eq!(handle.active(), 0, "arrows clamp, they do not wrap");
    }

    #[test]
    fn reduced_motion_completes_the_indicator_without_a_frame() {
        let clock = ManualClock::new();
        let mut tab = Tab::new("General")
            .animated_indicator(true)
            .indicator_duration(Duration::from_millis(100));
        tab.set_selected(true);
        assert!(tab.indicator_progress() < 1.0, "the motion started");
        let changed = tab.tick_indicator_with_reduced_motion(&clock, true);
        assert!(changed.contains(Change::PAINT));
        assert_eq!(tab.indicator_frames(), 0, "zero frames under the fact");
        assert_eq!(tab.indicator_progress(), 1.0);
    }

    #[test]
    fn the_indicator_advances_under_a_clock() {
        let clock = ManualClock::new();
        let mut tab = Tab::new("General")
            .animated_indicator(true)
            .indicator_duration(Duration::from_millis(100));
        tab.set_selected(true);
        let _ = tab.tick_indicator(&clock); // baseline
        clock.advance(Duration::from_millis(50));
        let changed = tab.tick_indicator(&clock);
        assert!(changed.contains(Change::PAINT));
        assert!(tab.indicator_frames() > 0);
        assert!(tab.indicator_progress() > 0.0 && tab.indicator_progress() < 1.0);
    }
}
