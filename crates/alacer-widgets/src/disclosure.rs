//! The disclosure tier (M271, ADR-0239): a header that opens and closes a
//! content region, the accordion that herds a set of them, and the
//! reduced-motion policy their animation honors.
//!
//! "This heading opens a section" was a vocabulary hole: an app wiring a
//! details/summary, a FAQ, or a settings section reached for a button and a
//! bare [`crate::Column`] beside it, re-deriving the open state in its own
//! handler and never saying the state to the AT. [`Role::Disclosure`]
//! carries the "opens a region" word AccessKit's own
//! `DisclosureTriangle` role spells, and the expanded tier the tree
//! already carries ([`Widget::expanded`], M110) says whether the region is
//! open. [`Role::Accordion`] names the group a set of disclosures reads as.
//!
//! # The disclosure contract
//!
//! A [`Disclosure`] is the header control. It is focusable, named, and
//! announces `expanded` as the honest trio the tree has carried since
//! M110 (`Some(false)` closed, `Some(true)` open). Enter and Space toggle
//! it; Right opens it and Left closes it. A toggle that moves the state
//! requests `PAINT | A11Y` and fires the handler; a redundant ask is the
//! idle frame (M21). The content region is the app's to mount: the view
//! reads [`Disclosure::is_expanded`] (or the shared [`AccordionHandle`])
//! and mounts or unmounts the children, exactly the presence rule every
//! conditional tree rides (§6.2). A [`DisclosurePanel`] is the region
//! widget the content sits in; its accessible name is its header's text,
//! which is how the tree carries the labelling (the relation word is not in
//! the frozen extension contract, M188/ADR-0193).
//!
//! # The accordion contract
//!
//! An [`Accordion`] groups disclosures under one policy
//! ([`AccordionPolicy::Multi`] keeps several open, the default;
//! [`AccordionPolicy::Single`] closes the others when one opens). It is the
//! group's one tab stop: Up/Down move the active header without wrapping,
//! Home/End jump to the ends, Enter/Space toggle the active header, Right
//! opens it and Left closes it. The disclosures in the group register with
//! the shared [`AccordionHandle`] by index; their expanded word reads the
//! handle, so the group's policy is one state, never a second copy per
//! member.
//!
//! # The tabs roving rule
//!
//! A [`crate::TabList`] holding a [`crate::TabStripHandle`] is one tab
//! stop: Left/Right move the active page without wrapping, Home/End jump to
//! the ends, and the active page becomes the selection (automatic
//! activation). The tabs read the handle's selection, so the strip owns one
//! selection instead of each page guessing. This is the composite-widget
//! shape ARIA spells with `aria-activedescendant`; the frozen tree has no
//! such node word (M188, ADR-0193), so the handle is the active-descendant
//! fact and the strip holds the focus.
//!
//! # The reduced-motion policy
//!
//! The optional expand/collapse motion is the M251 [`Timeline`] (ADR-0206).
//! [`Disclosure::tick_with_reduced_motion`] passes the OS fact the paint
//! pass resolved ([`PaintCtx::reduced_motion`]): when it is on, the motion
//! completes at once, no intermediate frame is counted, and the animation
//! is zero frames long. The same policy governs the tab indicator's
//! optional motion ([`crate::Tab::tick_indicator_with_reduced_motion`]).
//!
//! [`PaintCtx::reduced_motion`]: alacer_core::scene::PaintCtx::reduced_motion

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use alacer_core::animation::{AnimatedProperty, AnimatedValue, Animation, Timeline};
use alacer_core::events::{EventCtx, Key, KeyEvent, KeyState, PointerEvent};
use alacer_core::geom::Point;
use alacer_core::scene::PaintCtx;
use alacer_core::style::{MeasureSpec, Style, TextSpec};
use alacer_core::time::TimeSeam;
use alacer_core::widget::{A11yAction, A11yActions, EventResponse, LabelSource, Role, Widget};

/// The default expand/collapse duration: short enough to read as a
/// disclosure, long enough to be a motion.
pub const DEFAULT_DISCLOSURE_DURATION: Duration = Duration::from_millis(160);

/// How an [`Accordion`] treats a set of open disclosures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AccordionPolicy {
    /// Several disclosures may stand open at once (the default).
    #[default]
    Multi,
    /// Opening one closes every other: the classic accordion.
    Single,
}

impl AccordionPolicy {
    /// The policy's `snake_case` word.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Multi => "multi",
            Self::Single => "single",
        }
    }
}

/// The shared state of an [`Accordion`] and the [`Disclosure`]s it herds.
#[derive(Debug)]
struct AccordionState {
    policy: AccordionPolicy,
    /// One slot per registered disclosure: `Some(open)` once it registers.
    entries: Vec<Option<bool>>,
    /// The header the group's arrows stand on.
    active: usize,
}

impl AccordionState {
    fn new(policy: AccordionPolicy) -> Self {
        Self {
            policy,
            entries: Vec::new(),
            active: 0,
        }
    }

    fn register(&mut self, index: usize, open: bool) {
        if self.entries.len() <= index {
            self.entries.resize(index + 1, None);
        }
        if self.entries[index].is_none() {
            self.entries[index] = Some(open);
        }
    }

    fn count(&self) -> usize {
        self.entries.iter().filter(|entry| entry.is_some()).count()
    }

    fn is_expanded(&self, index: usize) -> bool {
        self.entries.get(index).copied().flatten().unwrap_or(false)
    }

    /// Writes one member's state under the policy. Answers whether the
    /// visible state moved.
    fn set_expanded(&mut self, index: usize, open: bool) -> bool {
        if self.entries.get(index).copied().flatten().is_none() {
            return false;
        }
        if self.is_expanded(index) == open {
            return false;
        }
        if open && self.policy == AccordionPolicy::Single {
            for (other, entry) in self.entries.iter_mut().enumerate() {
                if other != index && entry.is_some() {
                    *entry = Some(false);
                }
            }
        }
        self.entries[index] = Some(open);
        true
    }

    fn move_active(&mut self, delta: isize) -> bool {
        let count = self.entries.len();
        if count == 0 {
            return false;
        }
        let next = self.active.saturating_add_signed(delta).min(count - 1);
        if next == self.active {
            return false;
        }
        self.active = next;
        true
    }
}

/// The shared handle an [`Accordion`] and its [`Disclosure`]s register
/// with (the [`crate::SplitHandle`] precedent): one policy, one expanded
/// state per member, one active header.
#[derive(Debug, Clone)]
pub struct AccordionHandle(Arc<Mutex<AccordionState>>);

impl AccordionHandle {
    /// A handle under `policy` with no members yet.
    #[must_use]
    pub fn new(policy: AccordionPolicy) -> Self {
        Self(Arc::new(Mutex::new(AccordionState::new(policy))))
    }

    fn lock(&self) -> MutexGuard<'_, AccordionState> {
        match self.0.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// The group's policy.
    #[must_use]
    pub fn policy(&self) -> AccordionPolicy {
        self.lock().policy
    }

    /// Sets the policy in place; answers whether the word moved.
    #[must_use]
    pub fn set_policy(&self, policy: AccordionPolicy) -> bool {
        let mut state = self.lock();
        if state.policy == policy {
            return false;
        }
        state.policy = policy;
        true
    }

    /// Registers a disclosure at `index` with its initial state. The first
    /// registration is idempotent; a later one keeps the recorded state.
    pub fn register(&self, index: usize, open: bool) {
        self.lock().register(index, open);
    }

    /// How many disclosures are registered.
    #[must_use]
    pub fn count(&self) -> usize {
        self.lock().count()
    }

    /// The active header's index.
    #[must_use]
    pub fn active(&self) -> usize {
        self.lock().active
    }

    /// Moves the active header by `delta`, clamped to the ends (arrows do
    /// not wrap). Answers whether it moved.
    #[must_use]
    pub fn move_active(&self, delta: isize) -> bool {
        self.lock().move_active(delta)
    }

    /// Stands on `index`. Answers whether it moved.
    #[must_use]
    pub fn set_active(&self, index: usize) -> bool {
        let mut state = self.lock();
        if index >= state.entries.len() || index == state.active {
            return false;
        }
        state.active = index;
        true
    }

    /// Whether the member at `index` is open.
    #[must_use]
    pub fn is_expanded(&self, index: usize) -> bool {
        self.lock().is_expanded(index)
    }

    /// Writes the member at `index` under the policy. Answers whether the
    /// visible state moved.
    #[must_use]
    pub fn set_expanded(&self, index: usize, open: bool) -> bool {
        self.lock().set_expanded(index, open)
    }

    /// Flips the member at `index` under the policy.
    #[must_use]
    pub fn toggle(&self, index: usize) -> bool {
        let open = !self.is_expanded(index);
        self.set_expanded(index, open)
    }
}

impl Default for AccordionHandle {
    fn default() -> Self {
        Self::new(AccordionPolicy::Multi)
    }
}

/// The group a set of disclosures reads as (the accordion's container
/// half, M271): the named set the AT announces before it walks the
/// headers, and the one tab stop the arrows move inside.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::{Accordion, AccordionPolicy};
///
/// let group = Accordion::new("Shipping options").policy(AccordionPolicy::Single);
/// assert_eq!(group.role(), Role::Accordion);
/// assert_eq!(group.handle().policy(), AccordionPolicy::Single);
/// ```
///
/// # Accessibility
///
/// Role `accordion`; the accessible name is the group's name. Each member
/// disclosure carries its own expanded word. It advertises no actions.
///
/// # Keyboard
///
/// Focusable as the group's one tab stop: Up/Down move the active header,
/// Home/End jump to the ends, Enter/Space toggle it, Right opens and Left
/// closes it.
pub struct Accordion {
    name: String,
    description: Option<String>,
    handle: AccordionHandle,
    focused: bool,
    style: Style,
}

impl Accordion {
    /// A group named `name`.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: None,
            handle: AccordionHandle::default(),
            focused: false,
            style: Style::column(),
        }
    }

    /// Sets the open policy.
    #[must_use]
    pub fn policy(self, policy: AccordionPolicy) -> Self {
        let _ = self.handle.set_policy(policy);
        self
    }

    /// The shared handle the member disclosures register with.
    #[must_use]
    pub fn handle(&self) -> AccordionHandle {
        self.handle.clone()
    }

    /// The description (M95): help text beside the name.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Gap between the disclosures.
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

    /// Shared-borrow layout style access for view reconciliation.
    #[must_use]
    pub const fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }

    /// Replaces the accessible name in place.
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// The policy write (view reconciliation): answers whether it moved.
    pub fn set_policy(&mut self, policy: AccordionPolicy) -> bool {
        self.handle.set_policy(policy)
    }

    /// The description write (M95, view reconciliation): answers whether
    /// the text moved.
    pub fn set_description(&mut self, description: Option<String>) -> bool {
        if self.description == description {
            return false;
        }
        self.description = description;
        true
    }

    /// Builds the boxed widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }

    /// The invalidation a key answer costs: the active header moved, a
    /// member opened or closed, or nothing at all (the idle frame).
    fn key_answer(&mut self, key: Key) -> Option<alacer_core::Change> {
        use alacer_core::Change;
        let moved = match key {
            Key::ArrowUp => self.handle.move_active(-1),
            Key::ArrowDown => self.handle.move_active(1),
            Key::Home => self.handle.set_active(0),
            Key::End => {
                let last = self.handle.count().saturating_sub(1);
                self.handle.set_active(last)
            }
            Key::Enter | Key::Space => {
                let active = self.handle.active();
                self.handle.toggle(active)
            }
            Key::ArrowRight => {
                let active = self.handle.active();
                self.handle.set_expanded(active, true)
            }
            Key::ArrowLeft => {
                let active = self.handle.active();
                self.handle.set_expanded(active, false)
            }
            _ => false,
        };
        moved.then_some(Change::PAINT.union(Change::A11Y).union(Change::LAYOUT))
    }
}

impl Widget for Accordion {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Accordion
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    fn style(&self) -> Style {
        self.style.clone()
    }

    fn size_of_set(&self) -> Option<usize> {
        let count = self.handle.count();
        (count > 0).then_some(count)
    }

    fn focusable(&self) -> bool {
        true
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        if self.focused {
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
            PointerEvent::Down { .. } => {
                ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::FOCUS));
                EventResponse::Handled
            }
            PointerEvent::Up { .. }
            | PointerEvent::Move { .. }
            | PointerEvent::Wheel { .. }
            | PointerEvent::Leave => EventResponse::Ignored,
        }
    }

    fn on_key_event(&mut self, ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        if event.state != KeyState::Pressed {
            return EventResponse::Ignored;
        }
        if let Some(mask) = self.key_answer(event.key) {
            ctx.request(mask);
            return EventResponse::Handled;
        }
        EventResponse::Ignored
    }
}

/// A header control that opens and closes a content region (M271): the
/// expanded word the tree announces, the keyboard that toggles it, and the
/// optional motion the M251 timeline drives.
///
/// # Examples
///
/// ```rust
/// use alacer_core::events::{EventCtx, Key, KeyEvent};
/// use alacer_core::widget::{EventResponse, Role, Widget};
/// use alacer_widgets::Disclosure;
///
/// let mut section = Disclosure::new("Shipping");
/// assert_eq!(section.role(), Role::Disclosure);
/// assert_eq!(Widget::expanded(&section), Some(false));
/// let mut ctx = EventCtx::new();
/// assert!(section
///     .on_key_event(&mut ctx, &KeyEvent::pressed(Key::Enter))
///     == EventResponse::Handled);
/// assert!(section.is_expanded());
/// ```
///
/// # Accessibility
///
/// Role `disclosure`; the accessible name is the header's text, with an
/// optional description. It exposes the expanded word and advertises the
/// default press action, which toggles it.
///
/// # Keyboard
///
/// Enter and Space toggle the region; Right opens it and Left closes it.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the disclosure holds independent one-bit facts the doors answer - enabled, focused, animated, and the local expanded state; a bundle or state machine would trade every direct read for nothing (the PaintCtx precedent)"
)]
pub struct Disclosure {
    name: String,
    description: Option<String>,
    expanded: bool,
    enabled: bool,
    focused: bool,
    on_toggle: Option<Box<dyn FnMut(bool)>>,
    accordion: Option<(AccordionHandle, usize)>,
    animated: bool,
    duration: Duration,
    progress: f32,
    timeline: Timeline,
    animation: Option<alacer_core::animation::AnimationId>,
    animation_frames: u32,
    style: Style,
}

impl Disclosure {
    /// A collapsed disclosure whose header reads `name`.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: None,
            expanded: false,
            enabled: true,
            focused: false,
            on_toggle: None,
            accordion: None,
            animated: false,
            duration: DEFAULT_DISCLOSURE_DURATION,
            progress: 0.0,
            timeline: Timeline::new(),
            animation: None,
            animation_frames: 0,
            style: Style::default(),
        }
    }

    /// Initial open state (ignored once the disclosure joins an accordion,
    /// whose handle owns the state).
    #[must_use]
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self.progress = if expanded { 1.0 } else { 0.0 };
        self
    }

    /// Availability (M22): an unavailable disclosure paints muted and
    /// refuses every door honestly.
    #[must_use]
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The help text beside the name (M95).
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The toggle handler: invoked with the new state when a door moved it.
    #[must_use]
    pub fn on_toggle(mut self, handler: impl FnMut(bool) + 'static) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }

    /// Joins the disclosure to `handle` at `index` (the accordion's member
    /// wiring). The handle owns the expanded state from then on.
    #[must_use]
    pub fn in_accordion(mut self, handle: AccordionHandle, index: usize) -> Self {
        handle.register(index, self.expanded);
        self.accordion = Some((handle, index));
        self
    }

    /// Enables the timeline-driven expand/collapse motion.
    #[must_use]
    pub fn animated(mut self, animated: bool) -> Self {
        self.animated = animated;
        self
    }

    /// The motion's duration (the M251 tween).
    #[must_use]
    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }

    /// Layout styles.
    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Shared-borrow layout style access for view reconciliation.
    #[must_use]
    pub const fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }

    /// Whether the region is open (test introspection).
    #[must_use]
    pub fn is_expanded(&self) -> bool {
        match &self.accordion {
            Some((handle, index)) => handle.is_expanded(*index),
            None => self.expanded,
        }
    }

    /// The animation's progress, `0.0` closed to `1.0` open (the sampled
    /// timeline value; a disclosure with no motion answers its state).
    #[must_use]
    pub fn progress(&self) -> f32 {
        if self.animated {
            self.progress
        } else if self.is_expanded() {
            1.0
        } else {
            0.0
        }
    }

    /// How many intermediate animation frames have been painted. Reduced
    /// motion keeps this at zero: the motion completes without a frame.
    #[must_use]
    pub const fn animation_frames(&self) -> u32 {
        self.animation_frames
    }

    /// Whether the animation is still running.
    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.animation.is_some()
    }

    /// The one expand/collapse write. Answers whether the state moved (the
    /// M21 idle-frame property); a move requests the masks at the caller.
    pub fn set_expanded(&mut self, expanded: bool) -> bool {
        if self.is_expanded() == expanded {
            return false;
        }
        match &self.accordion {
            Some((handle, index)) => {
                let _ = handle.set_expanded(*index, expanded);
            }
            None => self.expanded = expanded,
        }
        self.start_motion();
        if let Some(handler) = &mut self.on_toggle {
            handler(expanded);
        }
        true
    }

    /// Flips the state; answers whether it moved.
    pub fn toggle(&mut self) -> bool {
        self.set_expanded(!self.is_expanded())
    }

    /// Starts the M251 tween from the current progress to the state's end.
    fn start_motion(&mut self) {
        if !self.animated {
            self.progress = if self.is_expanded() { 1.0 } else { 0.0 };
            return;
        }
        let target = if self.is_expanded() { 1.0 } else { 0.0 };
        self.timeline.clear();
        self.animation = Some(
            self.timeline.play(
                AnimatedProperty::Geometry,
                Animation::tween_f32(self.progress, target, self.duration)
                    .with_easing(alacer_core::animation::Easing::EaseOutCubic),
            ),
        );
    }

    /// Advances the motion one frame from `clock`; answers the invalidation
    /// the frame requests (empty when idle).
    pub fn tick(&mut self, clock: &dyn TimeSeam) -> alacer_core::Change {
        let Some(id) = self.animation else {
            return alacer_core::Change::empty();
        };
        let frame = self.timeline.tick(clock);
        let mut changed = alacer_core::Change::empty();
        for report in &frame.reports {
            if report.id == id
                && let AnimatedValue::Scalar(value) = report.value
            {
                self.progress = value;
                changed |= report.mask;
            }
        }
        if !frame.is_idle() {
            self.animation_frames = self.animation_frames.saturating_add(1);
        }
        if self.timeline.is_idle() {
            self.progress = if self.is_expanded() { 1.0 } else { 0.0 };
            self.animation = None;
        }
        changed
    }

    /// The fact-aware frame door (ADR-0206's policy): with reduced motion
    /// on, the motion completes at once - the end value, one mask, and no
    /// intermediate frame counted (`animation_frames` stays put).
    pub fn tick_with_reduced_motion(
        &mut self,
        clock: &dyn TimeSeam,
        reduced_motion: bool,
    ) -> alacer_core::Change {
        if reduced_motion {
            let target = if self.is_expanded() { 1.0 } else { 0.0 };
            let changed = self.animation.is_some()
                && self.progress.total_cmp(&target) != std::cmp::Ordering::Equal;
            self.progress = target;
            self.timeline.clear();
            self.animation = None;
            return if changed {
                alacer_core::Change::LAYOUT.union(alacer_core::Change::PAINT)
            } else {
                alacer_core::Change::empty()
            };
        }
        self.tick(clock)
    }

    /// Replaces the accessible name in place (view reconciliation).
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// The description write (M95, view reconciliation): answers whether
    /// the text moved, so an idle write queues no mask.
    pub fn set_description(&mut self, description: Option<String>) -> bool {
        if self.description == description {
            return false;
        }
        self.description = description;
        true
    }

    /// Replaces the toggle handler in place (view reconciliation).
    pub fn set_on_toggle(&mut self, handler: Option<Box<dyn FnMut(bool)>>) {
        self.on_toggle = handler;
    }

    /// The availability write: answers whether the flag moved.
    pub fn set_enabled(&mut self, enabled: bool) -> bool {
        if self.enabled == enabled {
            return false;
        }
        self.enabled = enabled;
        true
    }

    /// The intrinsic header size: the text plus the caret's gutter.
    fn intrinsic(&self) -> alacer_core::geom::Size {
        let text = alacer_core::text_seam::with_seam(|seam| {
            seam.measure(
                &TextSpec {
                    text: self.name.clone(),
                    font_id: 0,
                    font_size: crate::theme::Typography::CANON.body,
                },
                None,
            )
        });
        alacer_core::geom::Size::new(
            text.width + 24.0,
            text.height.max(20.0) + crate::theme::Spacing::COMFORTABLE.xs,
        )
    }

    /// Paints the header's text and caret.
    fn paint_header(&self, ctx: &mut PaintCtx<'_>) {
        let size = ctx.size();
        let palette = ctx.palette();
        let ink = if self.enabled {
            palette.text
        } else {
            palette.text_muted
        };
        if self.focused && self.enabled {
            crate::paint_focus_ring(
                ctx,
                (size.width, size.height),
                crate::theme::Radius::CANON.sm,
                palette.accent,
            );
        }

        // The caret: a chevron whose vertical arm grows with the motion's
        // progress, so the closed/open reads without a glyph dependency.
        let progress = self.progress().clamp(0.0, 1.0);
        let cx = 5.0;
        let cy = size.height * 0.5;
        let arm = 3.0 + progress * 2.0;
        for (offset, horizontal) in [(0.0_f32, 0.0_f32), (1.0, 1.0)] {
            ctx.push_quad(alacer_core::scene::Quad::filled(
                alacer_core::geom::Rect::new(
                    Point::new(cx + offset, cy - arm + horizontal * arm),
                    alacer_core::geom::Size::new(1.5, arm),
                ),
                palette.accent,
            ));
        }

        alacer_core::text_seam::with_seam(|seam| {
            let layout = seam.layout_glyphs(&self.name, crate::theme::Typography::CANON.body, None);
            let origin = Point::new(16.0, (size.height - layout.height).max(0.0) * 0.5);
            for glyph in &layout.glyphs {
                ctx.push_glyph(alacer_core::scene::Glyph {
                    position: Point::new(origin.x + glyph.x, origin.y + glyph.y),
                    size: glyph.size,
                    color: ink,
                    font_id: glyph.font_id,
                    glyph_id: glyph.glyph_id,
                    clip: None,
                });
            }
        });
    }
}

impl Widget for Disclosure {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Disclosure
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    fn style(&self) -> Style {
        Style {
            padding: crate::theme::Spacing::COMFORTABLE.xs,
            ..self.style.clone()
        }
    }

    fn expanded(&self) -> Option<bool> {
        Some(self.is_expanded())
    }

    fn enabled(&self) -> bool {
        self.enabled
    }

    fn focusable(&self) -> bool {
        self.enabled && self.accordion.is_none()
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    fn paint(&self, ctx: &mut PaintCtx<'_>) {
        self.paint_header(ctx);
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Fixed(self.intrinsic()))
    }

    fn a11y_actions(&self) -> A11yActions {
        if self.enabled {
            A11yActions::DEFAULT_PRESS
        } else {
            A11yActions::empty()
        }
    }

    fn on_a11y_action(&mut self, action: A11yAction) -> bool {
        if !self.enabled || action != A11yAction::DefaultPress {
            return false;
        }
        let _ = self.toggle();
        true
    }

    fn on_pointer_event(&mut self, ctx: &mut EventCtx, event: &PointerEvent) -> EventResponse {
        match event {
            PointerEvent::Down { .. } => {
                if !self.enabled {
                    return EventResponse::Handled;
                }
                ctx.request(alacer_core::Change::PAINT.union(alacer_core::Change::FOCUS));
                EventResponse::Handled
            }
            PointerEvent::Up { .. } => {
                if self.set_expanded(!self.is_expanded()) {
                    ctx.request(
                        alacer_core::Change::PAINT
                            .union(alacer_core::Change::A11Y)
                            .union(alacer_core::Change::LAYOUT),
                    );
                }
                EventResponse::Handled
            }
            PointerEvent::Move { .. } | PointerEvent::Wheel { .. } | PointerEvent::Leave => {
                EventResponse::Ignored
            }
        }
    }

    fn on_key_event(&mut self, ctx: &mut EventCtx, event: &KeyEvent) -> EventResponse {
        if event.state != KeyState::Pressed || !self.enabled {
            return EventResponse::Ignored;
        }
        let moved = match event.key {
            Key::Enter | Key::Space => self.toggle(),
            Key::ArrowRight => self.set_expanded(true),
            Key::ArrowLeft => self.set_expanded(false),
            _ => false,
        };
        if moved {
            ctx.request(
                alacer_core::Change::PAINT
                    .union(alacer_core::Change::A11Y)
                    .union(alacer_core::Change::LAYOUT),
            );
            EventResponse::Handled
        } else if matches!(event.key, Key::Enter | Key::Space) {
            // The redundant ask is consumed and moves nothing (M21).
            EventResponse::Handled
        } else {
            EventResponse::Ignored
        }
    }
}

/// The content region a [`Disclosure`] opens (M271): a named region the
/// header labels. The name is the header's text - the tree has no
/// labelled-by relation word in the frozen extension contract (M188,
/// ADR-0193), so the region carries the header's name and the AT reads the
/// pairing from it.
///
/// # Examples
///
/// ```rust
/// use alacer_core::widget::{Role, Widget};
/// use alacer_widgets::DisclosurePanel;
///
/// let region = DisclosurePanel::new("Shipping");
/// assert_eq!(region.role(), Role::Region);
/// assert_eq!(region.label().resolve(), "Shipping");
/// ```
///
/// # Accessibility
///
/// Role `region`; the accessible name is the header's text, with an
/// optional description. It exposes no value, states or actions.
///
/// # Keyboard
///
/// None: the header holds the focus; the region is the content's layout.
pub struct DisclosurePanel {
    name: String,
    description: Option<String>,
    style: Style,
}

impl DisclosurePanel {
    /// A region labelled `name` (the header's text).
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: None,
            style: Style::column(),
        }
    }

    /// The help text beside the name (M95).
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Gap between the content's children.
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

    /// Shared-borrow layout style access for view reconciliation.
    #[must_use]
    pub const fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }

    /// Replaces the region's accessible name in place.
    pub fn set_name(&mut self, name: impl Into<String>) {
        self.name = name.into();
    }

    /// The description write (M95, view reconciliation): answers whether
    /// the text moved.
    pub fn set_description(&mut self, description: Option<String>) -> bool {
        if self.description == description {
            return false;
        }
        self.description = description;
        true
    }

    /// Builds the boxed widget.
    #[must_use]
    pub fn boxed(self) -> Box<dyn Widget> {
        Box::new(self)
    }
}

impl Widget for DisclosurePanel {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Region
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.name.clone())
    }

    fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    fn style(&self) -> Style {
        self.style.clone()
    }

    fn on_pointer_event(&mut self, _ctx: &mut EventCtx, _event: &PointerEvent) -> EventResponse {
        EventResponse::Ignored
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Accordion, AccordionHandle, AccordionPolicy, Disclosure, DisclosurePanel};
    use alacer_core::events::{EventCtx, Key, KeyEvent};
    use alacer_core::time::ManualClock;
    use alacer_core::widget::{A11yAction, EventResponse, Role, Widget};

    #[test]
    fn disclosure_toggles_and_announces_expanded() {
        let mut section = Disclosure::new("Shipping").on_toggle(|_| {});
        assert_eq!(section.role(), Role::Disclosure);
        assert_eq!(Widget::expanded(&section), Some(false));
        let mut ctx = EventCtx::new();
        assert!(section.toggle());
        assert_eq!(Widget::expanded(&section), Some(true));
        assert!(section.toggle(), "the second write closes it again");
        assert_eq!(Widget::expanded(&section), Some(false));
        let _ = &mut ctx;
        assert!(section.on_a11y_action(A11yAction::DefaultPress));
        assert!(section.is_expanded());
    }

    #[test]
    fn keys_toggle_and_arrows_open_and_close() {
        let mut section = Disclosure::new("Advanced");
        let mut ctx = EventCtx::new();
        assert_eq!(
            section.on_key_event(&mut ctx, &KeyEvent::pressed(Key::Enter)),
            EventResponse::Handled
        );
        assert!(section.is_expanded());
        assert_eq!(
            section.on_key_event(&mut ctx, &KeyEvent::pressed(Key::ArrowLeft)),
            EventResponse::Handled
        );
        assert!(!section.is_expanded());
        assert_eq!(
            section.on_key_event(&mut ctx, &KeyEvent::pressed(Key::ArrowRight)),
            EventResponse::Handled
        );
        assert!(section.is_expanded());
    }

    #[test]
    fn a_standalone_disclosure_holds_focus_but_a_group_member_does_not() {
        let standalone = Disclosure::new("Alone");
        assert!(standalone.focusable());
        let handle = AccordionHandle::new(AccordionPolicy::Multi);
        let member = Disclosure::new("Member").in_accordion(handle, 0);
        assert!(!member.focusable(), "the group is the one tab stop");
    }

    #[test]
    fn single_open_closes_the_others() {
        let handle = AccordionHandle::new(AccordionPolicy::Single);
        let first = Disclosure::new("One").in_accordion(handle.clone(), 0);
        let second = Disclosure::new("Two").in_accordion(handle.clone(), 1);
        assert!(!first.is_expanded());
        assert!(handle.set_expanded(0, true));
        assert!(first.is_expanded());
        assert!(handle.set_expanded(1, true));
        assert!(!first.is_expanded(), "single-open closed the first");
        assert!(second.is_expanded());
    }

    #[test]
    fn accordion_arrows_move_the_active_header_and_toggle_it() {
        let mut group = Accordion::new("Settings").policy(AccordionPolicy::Single);
        let handle = group.handle();
        let _ = Disclosure::new("One").in_accordion(handle.clone(), 0);
        let _ = Disclosure::new("Two").in_accordion(handle.clone(), 1);
        let mut ctx = EventCtx::new();
        assert_eq!(handle.active(), 0);
        assert_eq!(
            group.on_key_event(&mut ctx, &KeyEvent::pressed(Key::ArrowDown)),
            EventResponse::Handled
        );
        assert_eq!(handle.active(), 1, "the active header moved");
        assert_eq!(
            group.on_key_event(&mut ctx, &KeyEvent::pressed(Key::Enter)),
            EventResponse::Handled
        );
        assert!(handle.is_expanded(1));
        let _ = group.on_key_event(&mut ctx, &KeyEvent::pressed(Key::Home));
        assert_eq!(handle.active(), 0);
        let _ = group.on_key_event(&mut ctx, &KeyEvent::pressed(Key::End));
        assert_eq!(handle.active(), 1);
        assert_eq!(
            group.on_key_event(&mut ctx, &KeyEvent::pressed(Key::ArrowDown)),
            EventResponse::Ignored,
            "arrows clamp at the end, they do not wrap"
        );
    }

    #[test]
    fn reduced_motion_completes_without_a_frame() {
        let clock = ManualClock::new();
        let mut section = Disclosure::new("Motion").animated(true);
        assert!(section.set_expanded(true));
        assert!(section.is_animating());
        let changed = section.tick_with_reduced_motion(&clock, true);
        assert!(changed.contains(alacer_core::Change::LAYOUT));
        assert!(!section.is_animating());
        assert_eq!(section.animation_frames(), 0, "zero frames under the fact");
        assert_eq!(section.progress(), 1.0);
    }

    #[test]
    fn the_motion_advances_under_a_clock() {
        let clock = ManualClock::new();
        let mut section = Disclosure::new("Motion")
            .animated(true)
            .duration(Duration::from_millis(100));
        assert!(section.set_expanded(true));
        let _ = section.tick(&clock); // baseline
        clock.advance(Duration::from_millis(50));
        let changed = section.tick(&clock);
        assert!(changed.contains(alacer_core::Change::LAYOUT));
        assert!(section.animation_frames() > 0);
        assert!(section.progress() > 0.0 && section.progress() < 1.0);
    }

    #[test]
    fn the_panel_carries_the_headers_name() {
        let panel = DisclosurePanel::new("Shipping");
        assert_eq!(panel.role(), Role::Region);
        assert_eq!(panel.label().resolve(), "Shipping");
        assert!(panel.role().requires_name());
    }
}
