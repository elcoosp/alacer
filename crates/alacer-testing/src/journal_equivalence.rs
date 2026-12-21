//! The journal-equivalence fuzz rig (M171, ADR-0183): a bounded mutation
//! script over the retained scene journal, with the damaged partial
//! repaint pinned to a full render of the same scene after every step.
//!
//! The journal is append-only per node layer: a layer is committed,
//! replaced, or dropped by node id, and a snapshot materializes the live
//! layers in paint order. This rig keeps a pool of [`MAX_LAYERS`] node
//! ids, one optional primitive list per slot, and the paint order, then
//! applies decoded ops to them through the public [`SceneJournal`] seam
//! (add / remove / restyle / transform / re-clip / reorder, plus one
//! combined transform-and-opacity op).
//!
//! After every op the rig snapshots the journal and names the damage as
//! the union of the touched layer's *old* and *new* primitive extents
//! ([`primitives_extent`] inflates each primitive by its AA margin and
//! stroke half-width): a moved layer erases where it was and paints where
//! it is, a removed layer erases its last pixels, a reordered layer
//! damages its own extent (the only pixels its z-change can touch). The
//! damage is merged by the real [`DamageBuilder`], so the cover-ratio
//! escape hatch fires exactly as it does in production.
//!
//! [`drive_software`] then proves the Q8 contract end-to-end on the
//! software present path: the persistent framebuffer holds the previous
//! step's rendering, the damaged regions are repainted onto it, and the
//! result must be pixel-equal to a full render of the same snapshot. The
//! input is bounded by construction: at most [`MAX_OPS`] ops, at most
//! [`MAX_LAYERS`] live layers, at most [`MAX_PRIMITIVES_PER_LAYER`]
//! primitives per commit, and every coordinate clamped into a finite
//! range around the viewport.

use crate::fuzz_scene::{FUZZ_VIEWPORT, FuzzGlyphs, Lcg};
use alacer_core::arena::NodeId;
use alacer_core::color::Color;
use alacer_core::damage::{Damage, DamageBuilder};
use alacer_core::geom::{Point, Rect, Size, snap_region_to_pixels};
use alacer_core::num::f32_to_u32;
use alacer_core::passes::SceneJournal;
use alacer_core::scene::{Glyph, Primitive, Quad, SceneSnapshot, primitives_extent};
use alacer_render::{SceneJournalImpl, SoftwareRenderer};

/// The viewport every decoded program is rendered into, in points.
pub const VIEWPORT: Size = FUZZ_VIEWPORT;

/// The most mutation ops one input decodes to (the decoder's op bound).
pub const MAX_OPS: usize = 24;

/// The layer-slot pool: node ids allocated up front, at most this many
/// layers live at once.
pub const MAX_LAYERS: usize = 6;

/// The most primitives one layer commit carries.
pub const MAX_PRIMITIVES_PER_LAYER: usize = 3;

/// The bytes one op consumes: kind, slot, and four parameter bytes.
const BYTES_PER_OP: usize = 6;

/// The number of op kinds the kind byte selects from.
const OP_KINDS: usize = 8;

/// The horizontal clamp for every decoded coordinate.
const MIN_X: f32 = -16.0;

/// The vertical clamp for every decoded coordinate.
const MIN_Y: f32 = -16.0;

/// One journal step: the scene before an op, the scene after it, and the
/// damage the op's layer change named.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// The journal snapshot before the op (paint order).
    pub before: SceneSnapshot,
    /// The journal snapshot after the op (paint order).
    pub after: SceneSnapshot,
    /// The damage the op caused: the touched layer's old and new extents,
    /// merged by the real [`DamageBuilder`].
    pub damage: Damage,
}

/// What one program's software run exercised, for the exit suite's
/// sensitivity checks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RepaintStats {
    /// Ops applied (one repaint each).
    pub steps: usize,
    /// Steps whose damage was non-empty.
    pub damaged_steps: usize,
    /// Steps repainted through the region path (damage not the full
    /// fallback).
    pub partial_steps: usize,
    /// Steps whose framebuffer before the repaint differed from the full
    /// render of the new scene — the oracle's proof that it can see a
    /// missed repaint at all.
    pub stale_steps: usize,
}

/// One damage region snapped outward to whole pixels: the half-open
/// rectangle `[x0, x1) × [y0, y1)` the software scissor and the wgpu
/// scissor both cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRegion {
    /// Left edge, inclusive.
    pub x0: u32,
    /// Top edge, inclusive.
    pub y0: u32,
    /// Right edge, exclusive.
    pub x1: u32,
    /// Bottom edge, exclusive.
    pub y1: u32,
}

impl PixelRegion {
    /// Whether pixel `(x, y)` lies inside the region.
    #[must_use]
    pub const fn contains(&self, x: u32, y: u32) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }
}

/// The viewport in whole pixels.
#[must_use]
pub fn viewport_px() -> (u32, u32) {
    (f32_to_u32(VIEWPORT.width), f32_to_u32(VIEWPORT.height))
}

/// `damage`'s regions snapped outward to whole pixels, exactly as both
/// present paths snap them before scissoring.
#[must_use]
pub fn snapped_regions(damage: &Damage) -> Vec<PixelRegion> {
    let (width, height) = viewport_px();
    damage
        .regions(VIEWPORT)
        .iter()
        .filter_map(|region| snap_region_to_pixels(region, width, height))
        .map(|snapped| PixelRegion {
            x0: f32_to_u32(snapped.origin.x),
            y0: f32_to_u32(snapped.origin.y),
            x1: f32_to_u32(snapped.max_x()),
            y1: f32_to_u32(snapped.max_y()),
        })
        .collect()
}

/// Decodes `data` into bounded ops and applies them to a retained journal,
/// yielding one [`Step`] per op.
///
/// Each complete `BYTES_PER_OP`-byte chunk is one op; a trailing partial
/// chunk is ignored, and the op count is capped at [`MAX_OPS`], so longer
/// inputs never grow the work past the bound.
#[must_use]
pub fn steps(data: &[u8]) -> Vec<Step> {
    let mut state = State::new();
    let mut steps = Vec::new();
    for chunk in data.as_chunks::<BYTES_PER_OP>().0.iter().take(MAX_OPS) {
        let mut rng = Lcg::new(seed_of(chunk));
        let kind = usize::from(chunk[0]) % OP_KINDS;
        let slot = usize::from(chunk[1]) % MAX_LAYERS;
        let before = state.snapshot();
        let mut damage = DamageBuilder::new();
        state.apply(kind, slot, &mut rng, &mut damage);
        let after = state.snapshot();
        steps.push(Step {
            before,
            after,
            damage: damage.finish(VIEWPORT),
        });
    }
    steps
}

/// Runs one input through the software present path (the real
/// [`SoftwareRenderer`] partial repaint over a persistent framebuffer) and
/// demands pixel equality with a full render after every step.
///
/// # Errors
///
/// A human-readable divergence report when a damaged partial repaint does
/// not equal the full render of the same scene, naming the step, the
/// differing pixel ratio, and the damage regions.
pub fn drive_software(data: &[u8]) -> Result<RepaintStats, String> {
    let steps = steps(data);
    let (width, height) = viewport_px();
    let background = alacer_core::theme::Palette::CANON.surface;
    let mut renderer = SoftwareRenderer::new();
    let mut glyphs = FuzzGlyphs::new();
    let empty = SceneSnapshot {
        primitives: Vec::new(),
    };
    let mut frame = renderer
        .render(&empty, width, height, background, &mut glyphs)
        .ok_or_else(|| "the viewport pixmap allocates".to_owned())?;
    let mut stats = RepaintStats {
        steps: steps.len(),
        ..RepaintStats::default()
    };
    for (index, step) in steps.iter().enumerate() {
        let full = renderer
            .render(&step.after, width, height, background, &mut glyphs)
            .ok_or_else(|| format!("step {index}: the full render allocates"))?;
        if frame.data() != full.data() {
            stats.stale_steps += 1;
        }
        if !step.damage.is_empty() {
            stats.damaged_steps += 1;
        }
        if !step.damage.is_full() {
            stats.partial_steps += 1;
        }
        renderer
            .render_partial(
                &step.after,
                &mut frame,
                &step.damage,
                background,
                &mut glyphs,
            )
            .ok_or_else(|| format!("step {index}: the partial repaint runs"))?;
        if frame.data() != full.data() {
            let (exact, worst, first) = differing_pixels(&frame, &full);
            let ratio = crate::pixel_diff_ratio(&frame, &full);
            let first = first.map_or_else(
                || "none".to_owned(),
                |diff| {
                    format!(
                        "({}, {}): partial {:?} vs full {:?}",
                        diff.x, diff.y, diff.partial, diff.full
                    )
                },
            );
            return Err(format!(
                "step {index}: the damaged partial repaint diverged from the full render \
                 ({ratio:.4} of pixels differ past the tolerance; {exact} pixels differ at all, \
                 worst channel delta {worst}, first {first}; damage regions {:?})",
                step.damage.regions(VIEWPORT)
            ));
        }
    }
    Ok(stats)
}

/// The first differing pixel of two frames: position, and both RGBA values.
#[derive(Debug)]
struct FirstDiff {
    x: usize,
    y: usize,
    partial: [u8; 4],
    full: [u8; 4],
}

/// The exact byte differences between two same-sized frames: how many
/// pixels differ in any channel, the worst channel delta, and the first
/// differing pixel.
fn differing_pixels(
    partial: &crate::Pixmap,
    full: &crate::Pixmap,
) -> (usize, u8, Option<FirstDiff>) {
    let mut exact = 0_usize;
    let mut worst = 0_u8;
    let mut first = None;
    if partial.width() != full.width() || partial.height() != full.height() {
        return (0, 0, None);
    }
    let width = usize::try_from(partial.width()).unwrap_or(1).max(1);
    for (index, (a, b)) in partial
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(full.data().as_chunks::<4>().0)
        .enumerate()
    {
        if a == b {
            continue;
        }
        exact += 1;
        for (x, y) in a.iter().zip(b) {
            worst = worst.max(x.abs_diff(*y));
        }
        first.get_or_insert(FirstDiff {
            x: index % width,
            y: index / width,
            partial: *a,
            full: *b,
        });
    }
    (exact, worst, first)
}

/// The retained journal state one decoded program mutates.
struct State {
    journal: SceneJournalImpl,
    layers: Vec<Option<Vec<Primitive>>>,
    order: Vec<usize>,
    nodes: Vec<NodeId>,
}

impl State {
    fn new() -> Self {
        Self {
            journal: SceneJournalImpl::new(),
            layers: vec![None; MAX_LAYERS],
            order: Vec::new(),
            nodes: (0..MAX_LAYERS).map(|_| NodeId::allocate()).collect(),
        }
    }

    fn snapshot(&self) -> SceneSnapshot {
        let order: Vec<NodeId> = self.order.iter().map(|slot| self.nodes[*slot]).collect();
        self.journal.snapshot(&order)
    }

    fn commit(&mut self, slot: usize, primitives: Vec<Primitive>) {
        self.journal
            .commit_layer(self.nodes[slot], primitives.clone());
        self.layers[slot] = Some(primitives);
    }

    fn apply(&mut self, kind: usize, slot: usize, rng: &mut Lcg, damage: &mut DamageBuilder) {
        match kind {
            // Add (or replace in place).
            0 => self.add(slot, rng, damage),
            // Remove.
            1 => self.remove(slot, damage),
            // Restyle.
            2 => self.rebuild(slot, damage, |old| {
                old.iter()
                    .map(|primitive| restyled(primitive, rng))
                    .collect()
            }),
            // Transform.
            3 => {
                let dx = rng.next_f32_in(-12.0, 12.0);
                let dy = rng.next_f32_in(-12.0, 12.0);
                self.rebuild(slot, damage, |old| {
                    old.iter()
                        .map(|primitive| translated(primitive, dx, dy))
                        .collect()
                });
            }
            // Opacity.
            4 => {
                let alpha = alpha_of(rng);
                self.rebuild(slot, damage, |old| {
                    old.iter()
                        .map(|primitive| with_alpha(primitive, alpha))
                        .collect()
                });
            }
            // Clip.
            5 => {
                let region = Rect::new(
                    Point::new(
                        rng.next_f32_in(0.0, VIEWPORT.width * 0.5),
                        rng.next_f32_in(0.0, VIEWPORT.height * 0.5),
                    ),
                    Size::new(
                        rng.next_f32_in(8.0, VIEWPORT.width * 0.5),
                        rng.next_f32_in(8.0, VIEWPORT.height * 0.5),
                    ),
                );
                self.rebuild(slot, damage, |old| {
                    old.iter()
                        .map(|primitive| reclipped(primitive, region))
                        .collect()
                });
            }
            // Reorder.
            6 => self.reorder(slot, rng, damage),
            // Transform and opacity together: geometry and alpha in one op.
            _ => {
                let dx = rng.next_f32_in(-12.0, 12.0);
                let dy = rng.next_f32_in(-12.0, 12.0);
                let alpha = alpha_of(rng);
                self.rebuild(slot, damage, |old| {
                    old.iter()
                        .map(|primitive| with_alpha(&translated(primitive, dx, dy), alpha))
                        .collect()
                });
            }
        }
    }

    /// Adds a fresh layer to `slot`, inserting the slot into the paint order
    /// when it was empty; the old and the new extents are damage.
    fn add(&mut self, slot: usize, rng: &mut Lcg, damage: &mut DamageBuilder) {
        let old = self.layers[slot].clone();
        if old.is_none() && self.order.len() < MAX_LAYERS {
            let position = rng.next_usize_in(0, self.order.len());
            self.order.insert(position, slot);
        }
        let primitives = build_primitives(rng);
        add_extent(damage, old.as_deref());
        add_extent(damage, Some(&primitives));
        self.commit(slot, primitives);
    }

    /// Drops `slot`'s layer from the journal and the paint order; its last
    /// extent is damage.
    fn remove(&mut self, slot: usize, damage: &mut DamageBuilder) {
        let Some(old) = self.layers[slot].take() else {
            return;
        };
        self.order.retain(|live| *live != slot);
        self.journal.drop_layer(self.nodes[slot]);
        add_extent(damage, Some(&old));
    }

    /// Replaces `slot`'s layer with `make`'s primitives, damaging both the
    /// old and the new extents.
    fn rebuild(
        &mut self,
        slot: usize,
        damage: &mut DamageBuilder,
        make: impl FnOnce(&[Primitive]) -> Vec<Primitive>,
    ) {
        let Some(old) = self.layers[slot].clone() else {
            return;
        };
        let primitives = make(&old);
        add_extent(damage, Some(&old));
        add_extent(damage, Some(&primitives));
        self.commit(slot, primitives);
    }

    /// Moves `slot` in the paint order; the moved layer's extent is damage
    /// (its z-change can only touch its own pixels).
    fn reorder(&mut self, slot: usize, rng: &mut Lcg, damage: &mut DamageBuilder) {
        if self.order.len() < 2 {
            return;
        }
        let Some(from) = self.order.iter().position(|live| *live == slot) else {
            return;
        };
        let to = rng.next_usize_in(0, self.order.len() - 1);
        self.order.remove(from);
        self.order.insert(to, slot);
        add_extent(damage, self.layers[slot].as_deref());
    }
}

/// A seed from one op's six bytes (FNV-1a), so every byte of the chunk
/// steers the op.
fn seed_of(chunk: &[u8]) -> u64 {
    chunk.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Adds a layer's damage extent, if it paints anything.
fn add_extent(damage: &mut DamageBuilder, primitives: Option<&[Primitive]>) {
    if let Some(extent) = primitives.and_then(primitives_extent) {
        damage.add(extent);
    }
}

/// A bounded alpha tier: opaque or one of three translucent tiers, so the
/// scissored redraw must reproduce blending, not only opaque overwrites.
fn alpha_of(rng: &mut Lcg) -> u8 {
    match rng.next_usize_in(0, 3) {
        0 => 255,
        1 => 168,
        2 => 96,
        _ => 40,
    }
}

/// One to [`MAX_PRIMITIVES_PER_LAYER`] primitives: mostly rounded or sharp
/// quads (bordered, clipped, translucent, sometimes bleeding past the
/// viewport), sometimes a glyph the deterministic [`FuzzGlyphs`] source
/// serves.
fn build_primitives(rng: &mut Lcg) -> Vec<Primitive> {
    let count = rng.next_usize_in(1, MAX_PRIMITIVES_PER_LAYER);
    (0..count).map(|_| build_primitive(rng)).collect()
}

/// One primitive from the generator's bounded draws.
fn build_primitive(rng: &mut Lcg) -> Primitive {
    let alpha = alpha_of(rng);
    let color = Color::new(rng.next_u8(), rng.next_u8(), rng.next_u8(), alpha);
    if rng.next_usize_in(0, 4) == 4 {
        return Primitive::Glyph(Glyph {
            position: Point::new(
                rng.next_f32_in(4.0, VIEWPORT.width - 4.0),
                rng.next_f32_in(12.0, VIEWPORT.height - 4.0),
            ),
            size: rng.next_f32_in(10.0, 22.0),
            color,
            font_id: 1,
            glyph_id: u32::try_from(rng.next_usize_in(1, 40)).unwrap_or(1),
            clip: None,
        });
    }
    let size = Size::new(rng.next_f32_in(6.0, 48.0), rng.next_f32_in(6.0, 36.0));
    let origin = Point::new(
        rng.next_f32_in(MIN_X, VIEWPORT.width - 4.0),
        rng.next_f32_in(MIN_Y, VIEWPORT.height - 4.0),
    );
    let corner_radius = if rng.chance(0.4) {
        rng.next_f32_in(0.0, size.width.min(size.height) * 0.5)
    } else {
        0.0
    };
    let border_width = if rng.chance(0.3) {
        rng.next_f32_in(0.5, 3.0)
    } else {
        0.0
    };
    let border_color = Color::new(rng.next_u8(), rng.next_u8(), rng.next_u8(), 255);
    let clip = if rng.chance(0.25) {
        Some(Rect::new(
            Point::new(
                rng.next_f32_in(0.0, VIEWPORT.width * 0.5),
                rng.next_f32_in(0.0, VIEWPORT.height * 0.5),
            ),
            Size::new(
                rng.next_f32_in(8.0, VIEWPORT.width * 0.6),
                rng.next_f32_in(8.0, VIEWPORT.height * 0.6),
            ),
        ))
    } else {
        None
    };
    Primitive::Quad(Quad {
        rect: Rect::new(origin, size),
        color,
        corner_radius,
        border_color,
        border_width,
        clip,
    })
}

/// The same primitive with a new fill (and a possibly new rounding).
fn restyled(primitive: &Primitive, rng: &mut Lcg) -> Primitive {
    let alpha = alpha_of(rng);
    let color = Color::new(rng.next_u8(), rng.next_u8(), rng.next_u8(), alpha);
    let mut out = primitive.clone();
    match &mut out {
        Primitive::Quad(quad) => {
            quad.color = color;
            quad.corner_radius = if rng.chance(0.5) {
                rng.next_f32_in(0.0, quad.rect.size.width.min(quad.rect.size.height) * 0.5)
            } else {
                0.0
            };
        }
        Primitive::Glyph(glyph) => glyph.color = color,
        Primitive::Image(_) => {}
    }
    out
}

/// Clamps a decoded x coordinate into the finite range around the viewport.
fn clamp_x(x: f32) -> f32 {
    x.clamp(MIN_X, VIEWPORT.width + 16.0)
}

/// Clamps a decoded y coordinate into the finite range around the viewport.
fn clamp_y(y: f32) -> f32 {
    y.clamp(MIN_Y, VIEWPORT.height + 16.0)
}

/// The same primitive translated by `(dx, dy)`, clamped finite.
fn translated(primitive: &Primitive, dx: f32, dy: f32) -> Primitive {
    let mut out = primitive.clone();
    match &mut out {
        Primitive::Quad(quad) => {
            quad.rect.origin.x = clamp_x(quad.rect.origin.x + dx);
            quad.rect.origin.y = clamp_y(quad.rect.origin.y + dy);
        }
        Primitive::Glyph(glyph) => {
            glyph.position.x = clamp_x(glyph.position.x + dx);
            glyph.position.y = clamp_y(glyph.position.y + dy);
        }
        Primitive::Image(image) => {
            image.dst.origin.x = clamp_x(image.dst.origin.x + dx);
            image.dst.origin.y = clamp_y(image.dst.origin.y + dy);
        }
    }
    out
}

/// The same primitive at `alpha` (fill and border).
fn with_alpha(primitive: &Primitive, alpha: u8) -> Primitive {
    let mut out = primitive.clone();
    match &mut out {
        Primitive::Quad(quad) => {
            quad.color.a = alpha;
            if quad.border_width > 0.0 {
                quad.border_color.a = alpha;
            }
        }
        Primitive::Glyph(glyph) => glyph.color.a = alpha,
        Primitive::Image(_) => {}
    }
    out
}

/// The same primitive with its clip rect toggled: `region` when unclipped,
/// no clip when already clipped.
fn reclipped(primitive: &Primitive, region: Rect) -> Primitive {
    let mut out = primitive.clone();
    match &mut out {
        Primitive::Quad(quad) => {
            quad.clip = if quad.clip.is_some() {
                None
            } else {
                Some(region)
            };
        }
        Primitive::Glyph(glyph) => {
            glyph.clip = if glyph.clip.is_some() {
                None
            } else {
                Some(region)
            };
        }
        Primitive::Image(image) => {
            image.clip = if image.clip.is_some() {
                None
            } else {
                Some(region)
            };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{MAX_OPS, State, drive_software, snapped_regions, steps, viewport_px};
    use crate::fuzz_scene::Lcg;
    use alacer_core::damage::DamageBuilder;
    use alacer_core::geom::rect_is_finite;
    use alacer_core::passes::SceneJournal;
    use alacer_core::scene::primitive_extent;

    #[test]
    fn the_op_count_is_bounded() {
        let huge = vec![0xA5_u8; 4_096];
        assert_eq!(steps(&huge).len(), MAX_OPS);
        assert_eq!(steps(&[]).len(), 0);
        assert_eq!(steps(&[1, 2, 3]).len(), 0, "a partial chunk is ignored");
    }

    #[test]
    fn the_journal_is_retained_across_steps() {
        let program: Vec<u8> = (0..12_u8).flat_map(|i| [0, 0, i, i, i, i]).collect();
        let steps = steps(&program);
        assert!(steps.len() > 1);
        for pair in steps.windows(2) {
            assert_eq!(pair[0].after, pair[1].before, "the journal carries state");
        }
    }

    #[test]
    fn every_primitive_extent_stays_finite() {
        let program: Vec<u8> = (0..6_u8 * 24).map(|i| i.wrapping_mul(37)).collect();
        for step in steps(&program) {
            for primitive in &step.after.primitives {
                assert!(rect_is_finite(primitive_extent(primitive)));
            }
        }
    }

    #[test]
    fn a_deterministic_program_is_partial_equal_full() {
        let program: Vec<u8> = (0..8_u8)
            .flat_map(|kind| [kind, 0, 11, 22, 33, 44])
            .collect();
        let stats = drive_software(&program).expect("partial equals full at every step");
        assert_eq!(stats.steps, 8);
        assert!(stats.stale_steps > 0, "the oracle saw a stale framebuffer");
        assert!(stats.partial_steps > 0, "the region path ran");
    }

    #[test]
    fn snapped_regions_are_whole_pixels_inside_the_viewport() {
        let (width, height) = viewport_px();
        let program: Vec<u8> = (0..4_u8)
            .flat_map(|kind| [kind, 0, 1, 1, 200, 200])
            .collect();
        for step in steps(&program) {
            for region in snapped_regions(&step.damage) {
                assert!(region.x1 <= width && region.y1 <= height);
                assert!(region.x0 < region.x1 && region.y0 < region.y1);
            }
        }
    }

    #[test]
    fn a_dropped_layer_removes_its_node_from_the_snapshot() {
        let mut state = State::new();
        let mut damage = DamageBuilder::new();
        let mut rng = Lcg::new(7);
        state.apply(0, 0, &mut rng, &mut damage);
        assert_ne!(state.snapshot().primitives.len(), 0);
        state.apply(1, 0, &mut rng, &mut damage);
        assert_eq!(state.snapshot().primitives.len(), 0);
        assert_eq!(state.journal.stats().live_layers, 0);
    }
}
