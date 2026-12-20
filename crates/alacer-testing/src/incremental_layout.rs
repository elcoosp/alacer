//! The `incremental_layout` fuzz seed format and the dirty-propagation vs
//! full-rebuild oracle (M170, ADR-0182).
//!
//! The fuzz target in `fuzz/fuzz_targets/incremental_layout.rs` and the M170
//! exit-criteria suite share this module, so the bytes in
//! `fuzz/corpus/incremental_layout/` mean exactly one thing in both places: a
//! bounded program of layout mutations.
//!
//! A seed decodes into at most [`MAX_OPS`] operations over a tree of at most
//! [`MAX_NODES`] nodes:
//!
//! - insert a child (a random parent, position, style, intrinsic spec and
//!   text),
//! - remove a subtree,
//! - reorder a parent's children,
//! - restyle a node (direction, grow, shrink, size, padding, gap, alignment,
//!   display),
//! - rewrite a text leaf's string,
//! - resize the viewport.
//!
//! Each operation is applied to a mounted, persistent tree through the real
//! [`LayoutHost`] with only the touched nodes marked dirty. After **every**
//! step the same logical tree is rebuilt from scratch in a fresh arena and a
//! fresh engine, and the two absolute boxes must agree per node within
//! [`GEOMETRY_EPSILON`]. That is the roadmap row's oracle: incremental dirty
//! propagation must compute exactly what a full rebuild computes.
//!
//! The tree is bounded so one input stays a fast unit, and the decoder never
//! allocates from a length the input names: text comes from a fixed palette.

use alacer_core::arena::{Arena, NodeId};
use alacer_core::geom::Size;
use alacer_core::mask::Change;
use alacer_core::passes::LayoutEngine;
use alacer_core::style::{
    CrossAxisAlignment, Display, FlexDirection, MainAxisAlignment, MeasureFn, MeasureSpec, Style,
    TextSpec,
};
use alacer_core::widget::{LabelSource, Role, Widget};
use alacer_layout::LayoutHost;
use rustc_hash::FxHashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// The most nodes one seed may insert (the root is separate).
pub const MAX_NODES: usize = 24;

/// The most operations one seed may apply.
pub const MAX_OPS: usize = 64;

/// The geometry comparison's tolerance, in device pixels.
///
/// The incremental path may compute a subtree rooted at a different
/// arranger than the rebuild, so its floating-point accumulation order
/// differs. A hundredth of a pixel is far below any visible difference and
/// far above the rounding drift two orders of the same sums can produce; a
/// real dirty-propagation bug moves a box by whole pixels.
pub const GEOMETRY_EPSILON: f32 = 0.01;

/// The viewport the oracle lays out at unless a seed resizes it.
pub const FUZZ_VIEWPORT: Size = Size::new(320.0, 480.0);

/// The fixed text palette: the decoder never allocates from the input.
const TEXTS: [&str; 8] = [
    "a",
    "bb",
    "ccc",
    "dddd",
    "wide",
    "x y",
    "longer text",
    "w w w",
];

/// What one decoded operation is, without its operands (for evidence).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpKind {
    /// A child (and its subtree) was inserted.
    Insert,
    /// A subtree was removed.
    Remove,
    /// A parent's children were permuted.
    Reorder,
    /// A node's style changed.
    Restyle,
    /// A text leaf's string changed.
    Retext,
    /// The viewport changed.
    Resize,
}

/// What one driven seed proved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayoutEvidence {
    /// Operations applied (each one compared against a rebuild).
    pub ops: usize,
    /// Live nodes in the final tree.
    pub nodes: usize,
}

/// One decoded operation.
#[derive(Debug, Clone)]
enum Op {
    Insert {
        parent: u8,
        index: u8,
        style: Style,
        spec: Option<MeasureSpec>,
    },
    Remove {
        node: u8,
    },
    Reorder {
        parent: u8,
        rotation: u8,
    },
    Restyle {
        node: u8,
        field: u8,
        value: u8,
    },
    Retext {
        node: u8,
        text: u8,
    },
    Resize {
        width: u8,
        height: u8,
    },
}

impl Op {
    const fn kind(&self) -> OpKind {
        match self {
            Self::Insert { .. } => OpKind::Insert,
            Self::Remove { .. } => OpKind::Remove,
            Self::Reorder { .. } => OpKind::Reorder,
            Self::Restyle { .. } => OpKind::Restyle,
            Self::Retext { .. } => OpKind::Retext,
            Self::Resize { .. } => OpKind::Resize,
        }
    }
}

/// A byte cursor over one seed.
struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    const fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    fn take(&mut self) -> Option<u8> {
        let byte = *self.data.get(self.at)?;
        self.at += 1;
        Some(byte)
    }

    fn take_array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let slice = self.data.get(self.at..self.at.checked_add(N)?)?;
        let mut bytes = [0_u8; N];
        bytes.copy_from_slice(slice);
        self.at += N;
        Some(bytes)
    }
}

/// Decodes `data` into its bounded operation program.
fn decode(data: &[u8]) -> Vec<Op> {
    let mut cursor = Cursor::new(data);
    let mut ops = Vec::new();
    while ops.len() < MAX_OPS {
        let Some(tag) = cursor.take() else {
            break;
        };
        let Some(op) = decode_one(tag % 6, &mut cursor) else {
            break;
        };
        ops.push(op);
    }
    ops
}

/// Decodes one operation, or `None` when the seed ran out of bytes.
fn decode_one(tag: u8, cursor: &mut Cursor<'_>) -> Option<Op> {
    match tag {
        0 => {
            let parent = cursor.take()?;
            let index = cursor.take()?;
            let style_bytes = cursor.take_array::<4>()?;
            let direction = cursor.take()?;
            let kind = cursor.take()?;
            let text = cursor.take()?;
            let mut style = styled(Style::column(), style_bytes);
            style.flex_direction = if direction & 1 == 0 {
                FlexDirection::Column
            } else {
                FlexDirection::Row
            };
            style.grow = f32::from((direction >> 1) & 3) / 2.0;
            let spec = match kind % 3 {
                0 => None,
                1 => Some(MeasureSpec::Fixed(Size::new(
                    10.0 + f32::from(style_bytes[0] % 40),
                    8.0 + f32::from(style_bytes[1] % 30),
                ))),
                _ => Some(MeasureSpec::Text(TextSpec {
                    text: TEXTS[usize::from(text) % TEXTS.len()].to_string(),
                    font_id: 1,
                    font_size: 14.0,
                })),
            };
            Some(Op::Insert {
                parent,
                index,
                style,
                spec,
            })
        }
        1 => Some(Op::Remove {
            node: cursor.take()?,
        }),
        2 => Some(Op::Reorder {
            parent: cursor.take()?,
            rotation: cursor.take()?,
        }),
        3 => Some(Op::Restyle {
            node: cursor.take()?,
            field: cursor.take()?,
            value: cursor.take()?,
        }),
        4 => Some(Op::Retext {
            node: cursor.take()?,
            text: cursor.take()?,
        }),
        _ => Some(Op::Resize {
            width: cursor.take()?,
            height: cursor.take()?,
        }),
    }
}

/// Applies four style bytes to a base style.
fn styled(mut style: Style, bytes: [u8; 4]) -> Style {
    style.size.width = axis_size(bytes[0]);
    style.size.height = axis_size(bytes[1]);
    style.padding = f32::from(bytes[2] % 8);
    style.gap = f32::from(bytes[3] % 8);
    style
}

/// One optional axis extent: every fifth byte is `auto`, the rest a spread.
fn axis_size(byte: u8) -> Option<f32> {
    match byte % 5 {
        0 => None,
        bucket => Some(10.0 + f32::from(bucket) * 10.0),
    }
}

/// The kinds of the operations `data` decodes to, in order.
#[must_use]
pub fn decode_kinds(data: &[u8]) -> Vec<OpKind> {
    decode(data).iter().map(Op::kind).collect()
}

/// Decodes and drives one seed against the real layout engine.
///
/// Every step applies one mutation incrementally and compares the published
/// geometry with a full rebuild of the same tree. A short seed is not a
/// failure: it simply drives fewer steps.
///
/// # Errors
///
/// Returns the divergence's description when any incremental box differs
/// from its rebuild beyond [`GEOMETRY_EPSILON`], a node is missing bounds, or
/// the persistent engine's node count grows past its bounded tree.
pub fn drive_bytes(data: &[u8]) -> Result<LayoutEvidence, String> {
    let ops = decode(data);
    let mut driver = Driver::new();
    driver.compare(0)?;
    for (step, op) in ops.iter().enumerate() {
        driver.apply(op);
        driver.compare(step + 1)?;
    }
    Ok(LayoutEvidence {
        ops: ops.len(),
        nodes: driver.scene.live_indices().len(),
    })
}

/// One scene node: the logical tree both engines must agree on.
#[derive(Debug, Clone)]
struct SceneNode {
    alive: bool,
    parent: Option<usize>,
    children: Vec<usize>,
    style: Style,
    spec: Option<MeasureSpec>,
}

/// The logical tree a seed mutates.
struct Scene {
    nodes: Vec<SceneNode>,
}

impl Scene {
    fn new() -> Self {
        Self {
            nodes: vec![SceneNode {
                alive: true,
                parent: None,
                children: Vec::new(),
                style: Style::column(),
                spec: None,
            }],
        }
    }

    /// Every live node index, ascending (the selector vocabulary).
    fn live_indices(&self) -> Vec<usize> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.alive)
            .map(|(index, _)| index)
            .collect()
    }

    /// Inserts a node under `parent` at `index`.
    fn insert(&mut self, parent: usize, index: usize, style: Style, spec: Option<MeasureSpec>) {
        let id = self.nodes.len();
        self.nodes.push(SceneNode {
            alive: true,
            parent: Some(parent),
            children: Vec::new(),
            style,
            spec,
        });
        let children = &mut self.nodes[parent].children;
        let at = index.min(children.len());
        children.insert(at, id);
    }

    /// Removes `node`'s subtree, returning every removed index.
    fn remove(&mut self, node: usize) -> Vec<usize> {
        let mut removed = Vec::new();
        self.collect(node, &mut removed);
        if let Some(parent) = self.nodes[node].parent {
            self.nodes[parent].children.retain(|child| *child != node);
        }
        for index in &removed {
            self.nodes[*index].alive = false;
            self.nodes[*index].children.clear();
        }
        removed
    }

    fn collect(&self, node: usize, out: &mut Vec<usize>) {
        out.push(node);
        for child in &self.nodes[node].children {
            self.collect(*child, out);
        }
    }

    /// The live count.
    fn live_count(&self) -> usize {
        self.nodes.iter().filter(|node| node.alive).count()
    }
}

/// Picks one element of a vocabulary from a byte.
fn pick(len: usize, byte: u8) -> usize {
    if len == 0 { 0 } else { usize::from(byte) % len }
}

/// The shared style cell of one incremental node.
#[derive(Clone)]
struct Cell {
    style: Arc<Mutex<Style>>,
    spec: Arc<Mutex<Option<MeasureSpec>>>,
}

impl Cell {
    fn new(style: Style, spec: Option<MeasureSpec>) -> Self {
        Self {
            style: Arc::new(Mutex::new(style)),
            spec: Arc::new(Mutex::new(spec)),
        }
    }

    fn set_style(&self, style: Style) {
        *self.style.lock().unwrap_or_else(PoisonError::into_inner) = style;
    }

    fn set_spec(&self, spec: Option<MeasureSpec>) {
        *self.spec.lock().unwrap_or_else(PoisonError::into_inner) = spec;
    }
}

/// A node whose style and intrinsic spec may live in shared cells (the
/// incremental tree) or be plain values (a rebuild).
struct FuzzBox {
    style: Style,
    spec: Option<MeasureSpec>,
    cell: Option<Cell>,
}

impl FuzzBox {
    fn plain(style: Style, spec: Option<MeasureSpec>) -> Self {
        Self {
            style,
            spec,
            cell: None,
        }
    }

    fn shared(cell: Cell) -> Self {
        Self {
            style: Style::default(),
            spec: None,
            cell: Some(cell),
        }
    }
}

impl Widget for FuzzBox {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::Container
    }

    fn label(&self) -> LabelSource {
        LabelSource::text("fuzz")
    }

    fn style(&self) -> Style {
        match &self.cell {
            Some(cell) => cell
                .style
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            None => self.style.clone(),
        }
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        match &self.cell {
            Some(cell) => cell
                .spec
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            None => self.spec.clone(),
        }
    }
}

/// A deterministic text measurer: 6 px per character, 14 px tall, wrapped at
/// the available width.
struct FuzzMeasure;

impl MeasureFn for FuzzMeasure {
    fn measure(&self, spec: &TextSpec, max_width: Option<f32>) -> Size {
        let width = f32::from(u16::try_from(spec.text.chars().count()).unwrap_or(u16::MAX)) * 6.0;
        Size::new(max_width.map_or(width, |max| width.min(max)), 14.0)
    }
}

/// The two engines and the bookkeeping that keeps the incremental tree
/// aligned with the logical scene.
struct Driver {
    scene: Scene,
    inc: LayoutHost,
    inc_arena: Arena,
    inc_ids: Vec<Option<NodeId>>,
    cells: Vec<Option<Cell>>,
    viewport: Size,
}

impl Driver {
    fn new() -> Self {
        let scene = Scene::new();
        let cell = Cell::new(scene.nodes[0].style.clone(), None);
        let mut inc_arena = Arena::new();
        let root = inc_arena.set_root(Box::new(FuzzBox::shared(cell.clone())));
        let mut inc = LayoutHost::new(Arc::new(FuzzMeasure));
        let mut dirty = FxHashMap::default();
        dirty.insert(root, Change::STRUCTURE);
        let _ = inc.sync_and_layout(&mut inc_arena, root, &dirty, FUZZ_VIEWPORT);
        Self {
            scene,
            inc,
            inc_arena,
            inc_ids: vec![Some(root)],
            cells: vec![Some(cell)],
            viewport: FUZZ_VIEWPORT,
        }
    }

    /// Applies one decoded operation to the scene, then the incremental tree.
    fn apply(&mut self, op: &Op) {
        let mut dirty: FxHashMap<NodeId, Change> = FxHashMap::default();
        match op {
            Op::Insert {
                parent,
                index,
                style,
                spec,
            } => self.apply_insert(&mut dirty, *parent, *index, style, spec.as_ref()),
            Op::Remove { node } => self.apply_remove(&mut dirty, *node),
            Op::Reorder { parent, rotation } => self.apply_reorder(&mut dirty, *parent, *rotation),
            Op::Restyle { node, field, value } => {
                self.apply_restyle(&mut dirty, *node, *field, *value);
            }
            Op::Retext { node, text } => self.apply_retext(&mut dirty, *node, *text),
            Op::Resize { width, height } => {
                self.viewport = Size::new(120.0 + f32::from(*width), 120.0 + f32::from(*height));
                if let Some(root) = self.inc_ids[0] {
                    dirty.insert(root, Change::LAYOUT);
                }
            }
        }
        if let Some(root) = self.inc_ids[0] {
            let _ = self
                .inc
                .sync_and_layout(&mut self.inc_arena, root, &dirty, self.viewport);
        }
    }

    /// Inserts a child and realizes its requested position.
    fn apply_insert(
        &mut self,
        dirty: &mut FxHashMap<NodeId, Change>,
        parent_sel: u8,
        index_sel: u8,
        style: &Style,
        spec: Option<&MeasureSpec>,
    ) {
        // Any live node may arrange children: a node that also carries a
        // measure context ignores it once it has children (Taffy measures
        // leaves only), so the oracle never has to forbid the shape.
        let candidates = self.scene.live_indices();
        if candidates.len() > MAX_NODES {
            return; // the bounded tree: the root plus MAX_NODES inserted
        }
        let parent = candidates[pick(candidates.len(), parent_sel)];
        let at = pick(self.scene.nodes[parent].children.len() + 1, index_sel);
        let spec = spec.cloned();
        self.scene.insert(parent, at, style.clone(), spec.clone());
        let id = self.scene.nodes.len() - 1;
        let cell = Cell::new(style.clone(), spec.clone());
        let Some(parent_id) = self.inc_ids[parent] else {
            return;
        };
        let new_id = self
            .inc_arena
            .add_child(parent_id, Box::new(FuzzBox::shared(cell.clone())));
        self.inc_ids.push(Some(new_id));
        self.cells.push(Some(cell));
        // `add_child` appends; realize the requested position.
        let order = self.child_order(parent);
        let ids: Vec<NodeId> = order
            .iter()
            .filter_map(|child| self.inc_ids[*child])
            .collect();
        if order.last() != Some(&id) {
            self.inc_arena.reorder_children(parent_id, &ids);
        }
        dirty.insert(parent_id, Change::STRUCTURE);
        dirty.insert(new_id, Change::STRUCTURE);
    }

    /// Removes a non-root subtree from both trees.
    fn apply_remove(&mut self, dirty: &mut FxHashMap<NodeId, Change>, node_sel: u8) {
        let live = self.scene.live_indices();
        let victim = live[pick(live.len(), node_sel)];
        let Some(parent) = self.scene.nodes[victim].parent else {
            return;
        };
        let removed = self.scene.remove(victim);
        // `remove_subtree` drops the whole arena subtree; the descendants'
        // mappings are cleared with it, never removed a second time.
        if let Some(id) = self.inc_ids[victim].take() {
            self.inc_arena.remove_subtree(id);
        }
        for index in &removed {
            self.inc_ids[*index] = None;
            self.cells[*index] = None;
        }
        if let Some(parent_id) = self.inc_ids[parent] {
            dirty.insert(parent_id, Change::STRUCTURE);
        }
    }

    /// Rotates one parent's children in both trees.
    fn apply_reorder(
        &mut self,
        dirty: &mut FxHashMap<NodeId, Change>,
        parent_sel: u8,
        rotation: u8,
    ) {
        let parents: Vec<usize> = self
            .scene
            .live_indices()
            .into_iter()
            .filter(|index| self.scene.nodes[*index].children.len() > 1)
            .collect();
        if parents.is_empty() {
            return;
        }
        let parent = parents[pick(parents.len(), parent_sel)];
        let len = self.scene.nodes[parent].children.len();
        self.scene.nodes[parent]
            .children
            .rotate_left(pick(len, rotation));
        let Some(parent_id) = self.inc_ids[parent] else {
            return;
        };
        let ids: Vec<NodeId> = self.scene.nodes[parent]
            .children
            .iter()
            .filter_map(|child| self.inc_ids[*child])
            .collect();
        self.inc_arena.reorder_children(parent_id, &ids);
        dirty.insert(parent_id, Change::STRUCTURE);
    }

    /// Mutates one style field of one node.
    fn apply_restyle(
        &mut self,
        dirty: &mut FxHashMap<NodeId, Change>,
        node_sel: u8,
        field: u8,
        value: u8,
    ) {
        let live = self.scene.live_indices();
        let target = live[pick(live.len(), node_sel)];
        let style = &mut self.scene.nodes[target].style;
        restyle(style, field, value);
        let style = style.clone();
        if let Some(cell) = &self.cells[target] {
            cell.set_style(style);
        }
        if let Some(id) = self.inc_ids[target] {
            dirty.insert(id, Change::LAYOUT);
        }
    }

    /// Rewrites one node's text spec.
    fn apply_retext(&mut self, dirty: &mut FxHashMap<NodeId, Change>, node_sel: u8, text: u8) {
        let live = self.scene.live_indices();
        let target = live[pick(live.len(), node_sel)];
        let spec = MeasureSpec::Text(TextSpec {
            text: TEXTS[usize::from(text) % TEXTS.len()].to_string(),
            font_id: 1,
            font_size: 14.0,
        });
        self.scene.nodes[target].spec = Some(spec.clone());
        if let Some(cell) = &self.cells[target] {
            cell.set_spec(Some(spec));
        }
        if let Some(id) = self.inc_ids[target] {
            dirty.insert(id, Change::LAYOUT);
        }
    }

    /// The scene's children of `parent`, in order (all live).
    fn child_order(&self, parent: usize) -> Vec<usize> {
        self.scene.nodes[parent].children.clone()
    }

    /// Rebuilds the same logical tree in a fresh arena and engine, then
    /// compares every live node's absolute box with the incremental one.
    fn compare(&mut self, step: usize) -> Result<(), String> {
        let mut full_arena = Arena::new();
        let mut full_ids = vec![None; self.scene.nodes.len()];
        build(&mut full_arena, &self.scene, 0, None, &mut full_ids);

        let mut dirty: FxHashMap<NodeId, Change> = FxHashMap::default();
        for id in full_ids.iter().flatten() {
            dirty.insert(*id, Change::STRUCTURE);
        }
        let mut full = LayoutHost::new(Arc::new(FuzzMeasure));
        let Some(root) = full_ids[0] else {
            return Err(format!("step {step}: the rebuild has no root"));
        };
        full.sync_and_layout(&mut full_arena, root, &dirty, self.viewport)
            .map_err(|error| format!("step {step}: the rebuild failed: {error:?}"))?;

        for (index, node) in self.scene.nodes.iter().enumerate() {
            if !node.alive {
                continue;
            }
            let Some(inc_id) = self.inc_ids[index] else {
                return Err(format!("step {step}: node {index} has no incremental id"));
            };
            let inc_style = self.inc_arena.widget(inc_id).style();
            if inc_style != node.style {
                return Err(format!(
                    "step {step}: node {index} incremental style {inc_style:?} != scene {:?}",
                    node.style
                ));
            }
            let inc_spec = self.inc_arena.widget(inc_id).measure_spec();
            if inc_spec != node.spec {
                return Err(format!(
                    "step {step}: node {index} incremental spec {inc_spec:?} != scene {:?}",
                    node.spec
                ));
            }
            let mut inc_children = Vec::new();
            for child in self.inc_arena.children(inc_id) {
                let scene_child = self
                    .inc_ids
                    .iter()
                    .position(|slot| *slot == Some(*child))
                    .ok_or_else(|| format!("step {step}: a child of node {index} is unmapped"))?;
                inc_children.push(scene_child);
            }
            if inc_children != node.children {
                return Err(format!(
                    "step {step}: node {index} incremental children {inc_children:?} != scene {:?}",
                    node.children
                ));
            }
            let Some(full_id) = full_ids[index] else {
                return Err(format!("step {step}: node {index} has no rebuild id"));
            };
            let inc_box = self
                .inc_arena
                .bounds(inc_id)
                .ok_or_else(|| format!("step {step}: node {index} has no incremental bounds"))?;
            let full_box = full_arena
                .bounds(full_id)
                .ok_or_else(|| format!("step {step}: node {index} has no rebuild bounds"))?;
            if !close(inc_box.origin.x, full_box.origin.x)
                || !close(inc_box.origin.y, full_box.origin.y)
                || !close(inc_box.size.width, full_box.size.width)
                || !close(inc_box.size.height, full_box.size.height)
            {
                return Err(format!(
                    "step {step}: node {index} diverged: incremental {inc_box:?} vs rebuild {full_box:?} (epsilon {GEOMETRY_EPSILON})"
                ));
            }
        }

        // The persistent engine's tree is bounded by the scene: one taffy
        // node per live arena node plus the synthetic fill root. A leak here
        // is the unbounded-allocation failure the decoder is bounded to
        // prevent.
        let live = self.scene.live_count();
        if self.inc.taffy_node_count() > live + 1 {
            return Err(format!(
                "step {step}: the persistent tree grew to {} nodes for {live} live scene nodes",
                self.inc.taffy_node_count()
            ));
        }
        Ok(())
    }
}

/// Builds the scene subtree rooted at `index` into a fresh arena.
fn build(
    arena: &mut Arena,
    scene: &Scene,
    index: usize,
    parent: Option<NodeId>,
    ids: &mut [Option<NodeId>],
) {
    let node = &scene.nodes[index];
    let widget = Box::new(FuzzBox::plain(node.style.clone(), node.spec.clone()));
    let id = match parent {
        Some(parent) => arena.add_child(parent, widget),
        None => arena.set_root(widget),
    };
    ids[index] = Some(id);
    for child in &node.children {
        build(arena, scene, *child, Some(id), ids);
    }
}

/// Mutates one style field from `(field, value)` bytes.
fn restyle(style: &mut Style, field: u8, value: u8) {
    match field % 10 {
        0 => {
            style.flex_direction = if value & 1 == 0 {
                FlexDirection::Column
            } else {
                FlexDirection::Row
            };
        }
        1 => style.grow = f32::from(value % 4) / 2.0,
        2 => style.shrink = f32::from(value % 4) / 4.0,
        3 => style.size.width = axis_size(value),
        4 => style.size.height = axis_size(value),
        5 => style.padding = f32::from(value % 8),
        6 => style.gap = f32::from(value % 8),
        7 => {
            style.align = match value % 4 {
                0 => CrossAxisAlignment::Start,
                1 => CrossAxisAlignment::Center,
                2 => CrossAxisAlignment::End,
                _ => CrossAxisAlignment::Stretch,
            };
        }
        8 => {
            style.justify = match value % 3 {
                0 => MainAxisAlignment::Start,
                1 => MainAxisAlignment::Center,
                _ => MainAxisAlignment::End,
            };
        }
        _ => {
            style.display = if value & 1 == 0 {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
}

/// Two coordinates agree within [`GEOMETRY_EPSILON`].
fn close(left: f32, right: f32) -> bool {
    (left - right).abs() <= GEOMETRY_EPSILON
}
