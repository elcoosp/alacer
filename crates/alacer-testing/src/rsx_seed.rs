//! The `rsx_reconcile` fuzz seed format and the patch-vs-rebuild oracle
//! (M160, hardened by M174; ADR-0165, ADR-0184).
//!
//! The fuzz target in `fuzz/fuzz_targets/rsx_reconcile.rs` and the exit
//! criteria suites share this module so the bytes in
//! `fuzz/corpus/rsx_reconcile/` mean exactly one thing in both places: a
//! [`ChurnScript`] of keyed `rsx!` frames.
//!
//! A seed is a byte string beginning with [`SEED_MAGIC`]; the payload is
//! read as a bounded churn program:
//!
//! 1. an opening child list (`1..=6` children), each child a recursively
//!    decoded keyed element: a kind byte, a text byte, and up to
//!    [`MAX_CHILDREN`] keyed children of its own until [`MAX_DEPTH`] or
//!    [`MAX_NODES`] is reached;
//! 2. every following four-byte step is one operation on a sibling list
//!    reached by walking up to three keyed levels down: insert, remove,
//!    move, replace the element, rewrite the text, rotate, duplicate a key,
//!    or swap two elements;
//! 3. each step leaves a frame, capped at [`MAX_FRAMES`], and every list
//!    is capped at [`MAX_CHILDREN`] with every frame capped at
//!    [`MAX_NODES`].
//!
//! Keys are assigned densely as the tree decodes, so every sibling list is
//! unique by construction except when a step deliberately duplicates one:
//! that frame is the keyed contract's documented refusal, never a silent
//! drop. The nested decode makes keyed children inside keyed children (the
//! path `ViewRoot::diff_keyed` recurses through) the common case, not a
//! `row` special case.
//!
//! The corpus is generated from the blessed M1 scenario names: the
//! harness's blessed snapshots are pixels, not view trees, so a seed is
//! the scenario's name folded into bytes by [`corpus_seed`] rather than a
//! copy of the image. One seed per `m1_*.png` keeps the linkage checkable
//! (the M160 suite asserts it).
//!
//! The invariant [`ChurnScript::drive`] asserts on every accepted frame is
//! the §6.4 equivalence property: the incrementally patched tree's a11y
//! snapshot equals a fresh mount of the same view, the keyed sibling order
//! is unchanged, and `apply(old, reconcile(old, new)) == new` at every
//! nested list. Geometry is excluded from the a11y comparison: bounds are
//! the layout tier's contract, owned by the `incremental_layout` target
//! (M170), while this target owns identity, structure, order, props and the
//! words they carry.

use crate::TestHarness;
use alacer_core::passes::TreeSnapshot;
use alacer_view::{ReconcileRefusal, ViewNode, ViewRoot, apply, reconcile_checked};
use alacer_widgets::default_registry;
use std::fmt;

/// The four-byte corpus magic every seed begins with (`ARX1`).
pub const SEED_MAGIC: [u8; 4] = *b"ARX1";

/// The most children one sibling list may hold while decoding.
pub const MAX_CHILDREN: usize = 12;

/// The most frames one seed may produce (the opening frame included).
pub const MAX_FRAMES: usize = 10;

/// The deepest keyed nesting the decoder builds: keyed children inside
/// keyed children inside keyed children.
pub const MAX_DEPTH: usize = 4;

/// The most elements one frame may hold: the decoder's node budget and the
/// churn steps' insert cap.
pub const MAX_NODES: usize = 24;

/// The viewport the oracle lays out at.
pub const FUZZ_VIEWPORT: (f32, f32) = (320.0, 480.0);

/// The element vocabulary a seed may name: every one is registered by
/// [`alacer_widgets::default_registry`].
const ELEMENTS: [&str; 5] = ["label", "button", "checkbox", "text_input", "row"];

/// One declared child: its key, element, text prop and keyed children.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SeedChild {
    key: u64,
    element: &'static str,
    text: String,
    children: Vec<SeedChild>,
}

impl SeedChild {
    /// The view this child declares, its subtree included.
    fn view(&self) -> ViewNode {
        let mut node = ViewNode::element(self.element)
            .key(self.key)
            .prop("text", self.text.clone());
        for child in &self.children {
            node = node.child(child.view());
        }
        node
    }
}

/// The text prop a `(element, byte)` pair declares.
fn text_for(element: &str, byte: u8) -> String {
    match element {
        "button" => format!("save {byte}"),
        "checkbox" => format!("check {byte}"),
        "text_input" => format!("value {byte}"),
        "row" => format!("row {byte}"),
        _ => format!("label {byte}"),
    }
}

/// The bounded byte reader the opening tree decodes through.
struct Decoder<'a> {
    payload: &'a [u8],
    cursor: usize,
    nodes: usize,
    next_key: u64,
}

impl<'a> Decoder<'a> {
    const fn new(payload: &'a [u8]) -> Self {
        Self {
            payload,
            cursor: 0,
            nodes: 0,
            next_key: 0,
        }
    }

    /// The next byte, or zero when the payload is exhausted. The cursor
    /// never runs past the payload: a short seed decodes a smaller tree,
    /// it never loops.
    fn byte(&mut self) -> u8 {
        match self.payload.get(self.cursor) {
            Some(&byte) => {
                self.cursor += 1;
                byte
            }
            None => 0,
        }
    }

    /// One keyed element and its children, bounded by [`MAX_DEPTH`] and
    /// [`MAX_NODES`].
    fn tree(&mut self, depth: usize) -> Option<SeedChild> {
        if self.nodes >= MAX_NODES {
            return None;
        }
        self.nodes += 1;
        let kind = self.byte();
        let text = self.byte();
        let element = ELEMENTS[usize::from(kind) % ELEMENTS.len()];
        let key = self.next_key;
        self.next_key = self.next_key.saturating_add(1);
        let mut children = Vec::new();
        if depth < MAX_DEPTH {
            let count = usize::from(self.byte()) % (MAX_CHILDREN + 1);
            for _ in 0..count {
                match self.tree(depth + 1) {
                    Some(child) => children.push(child),
                    None => break,
                }
            }
        }
        Some(SeedChild {
            key,
            element,
            text: text_for(element, text),
            children,
        })
    }
}

/// A decoded seed: the opening child list plus the raw churn steps.
#[derive(Debug, Clone)]
pub struct ChurnScript {
    initial: Vec<SeedChild>,
    steps: Vec<[u8; 4]>,
    next_key: u64,
}

impl ChurnScript {
    /// Decodes `data`, or `None` when it is too short or carries no
    /// [`SEED_MAGIC`] (the fuzz target treats that as uninteresting
    /// input, never a failure).
    #[must_use]
    pub fn decode(data: &[u8]) -> Option<Self> {
        if data.len() < 5 || data.get(..4)? != SEED_MAGIC {
            return None;
        }
        let payload = data.get(4..)?;
        let mut decoder = Decoder::new(payload);
        let count = 1 + usize::from(decoder.byte()) % 6;
        let mut initial = Vec::with_capacity(count);
        for _ in 0..count {
            match decoder.tree(0) {
                Some(child) => initial.push(child),
                None => break,
            }
        }
        let mut steps = Vec::new();
        while decoder.cursor + 4 <= payload.len() && steps.len() < MAX_FRAMES - 1 {
            let step = payload.get(decoder.cursor..decoder.cursor + 4)?;
            steps.push([step[0], step[1], step[2], step[3]]);
            decoder.cursor += 4;
        }
        // Every seed patches at least once: the opening mount plus one
        // frame keeps the corpus's two-frame contract (M160) true even
        // when the tree spent every payload byte.
        if steps.is_empty() {
            steps.push([0, 0, 0, 0]);
        }
        Some(Self {
            initial,
            steps,
            next_key: decoder.next_key,
        })
    }

    /// The number of frames this script produces.
    #[must_use]
    pub fn frame_count(&self) -> usize {
        1 + self.steps.len()
    }

    /// The view frames this script walks, opening frame first.
    fn frames(&self) -> Vec<ViewNode> {
        let mut state = self.initial.clone();
        let mut next_key = self.next_key;
        let mut frames = vec![view_of(&state)];
        for step in &self.steps {
            apply_step(&mut state, *step, &mut next_key);
            frames.push(view_of(&state));
        }
        frames
    }

    /// Drives the script through the real pipeline and checks every frame
    /// against its rebuild.
    ///
    /// # Errors
    ///
    /// Returns the divergence's description when a patched frame's a11y
    /// tree differs from the fresh mount's, or when the keyed ops fail to
    /// transform the old key list into the new one.
    pub fn drive(&self) -> Result<ReconcileEvidence, String> {
        drive_frames(&self.frames())
    }
}

/// What one seed proved: the frames walked, the refusals named, and the
/// patch accounting summed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReconcileEvidence {
    /// Frames walked (the opening mount included).
    pub frames: usize,
    /// Frames the keyed contract refused by name (a duplicate key).
    pub refused: usize,
    /// Elements created across the patches.
    pub created: usize,
    /// Subtrees removed across the patches.
    pub removed: usize,
    /// Elements patched in place.
    pub patched: usize,
    /// Keyed children the LIS moved.
    pub moved: usize,
    /// Nodes in the final a11y snapshot.
    pub a11y_nodes: usize,
}

/// A frame the keyed contract refuses, named by its path and key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameRefusal {
    path: String,
    key: u64,
}

impl FrameRefusal {
    /// The sibling list's path, `/`-separated child indices from the root.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The repeated key.
    #[must_use]
    pub const fn key(&self) -> u64 {
        self.key
    }
}

impl fmt::Display for FrameRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "duplicate key {} under {}", self.key, self.path)
    }
}

/// Checks one frame against the keyed contract, recursing into every
/// sibling list: the first repeated key is refused by name (through
/// [`alacer_view::reconcile_checked`]), never silently dropped.
///
/// # Errors
///
/// Returns the named [`FrameRefusal`] of the first duplicate key.
pub fn check_frame(view: &ViewNode) -> Result<(), FrameRefusal> {
    check_children(&view.children, "/")
}

fn check_children(children: &[ViewNode], path: &str) -> Result<(), FrameRefusal> {
    // The keyed contract only governs a fully keyed list; the positional
    // path is index-paired and has no duplicate-key refusal.
    if children.iter().all(|child| child.key.is_some()) {
        let keys: Vec<u64> = children
            .iter()
            .map(|child| child.key.unwrap_or_default())
            .collect();
        if let Err(ReconcileRefusal::DuplicateKey { key, .. }) = reconcile_checked(&[], &keys) {
            return Err(FrameRefusal {
                path: path.to_owned(),
                key,
            });
        }
    }
    for (index, child) in children.iter().enumerate() {
        check_children(&child.children, &format!("{path}{index}/"))?;
    }
    Ok(())
}

/// Decodes and drives one seed. `Ok(None)` is uninteresting input (no
/// magic); `Err` is a real divergence.
///
/// # Errors
///
/// Returns the divergence [`ChurnScript::drive`] reports.
pub fn drive_seed(data: &[u8]) -> Result<Option<ReconcileEvidence>, String> {
    match ChurnScript::decode(data) {
        Some(script) => script.drive().map(Some),
        None => Ok(None),
    }
}

/// Drives arbitrary view frames (each a keyed root element) through the
/// real pipeline: mount the first frame, patch every later one, and compare
/// each accepted frame against a fresh rebuild.
///
/// A frame whose sibling lists repeat a key is refused by name
/// ([`check_frame`]) and skipped: the retained tree stays at the last
/// accepted frame, so the next accepted frame is still patch-from-rebuild.
///
/// # Errors
///
/// Returns the divergence's description when a patched frame's a11y tree
/// differs from the rebuild's, or when the keyed ops fail to transform an
/// old key list into the new one.
pub fn drive_frames(frames: &[ViewNode]) -> Result<ReconcileEvidence, String> {
    let Some(first) = frames.first() else {
        return Err("no frames to drive".to_owned());
    };
    let mut evidence = ReconcileEvidence::default();
    if let Err(refusal) = check_frame(first) {
        // The opening frame is the mount, but a duplicate key leaves the tree
        // ambiguous for every later patch: name it and stop honestly rather
        // than mount a tree the keyed contract cannot carry.
        if !refusal.to_string().starts_with("duplicate key") {
            return Err(format!("frame 0: unnamed keyed refusal: {refusal}"));
        }
        evidence.frames = 1;
        evidence.refused = 1;
        return Ok(evidence);
    }
    let mut incremental = TestHarness::new(FUZZ_VIEWPORT.0, FUZZ_VIEWPORT.1);
    let mut root = ViewRoot::mount(first, incremental.pipeline_mut(), default_registry());
    incremental.settle();
    compare_with_rebuild(0, first, &incremental)?;
    let mut previous = first.clone();
    for (index, frame) in frames.iter().enumerate().skip(1) {
        if let Err(refusal) = check_frame(frame) {
            // The documented refusal: the reconciler's checked door names
            // the duplicate, and the frame never reaches the panicking path.
            if !refusal.to_string().starts_with("duplicate key") {
                return Err(format!("frame {index}: unnamed keyed refusal: {refusal}"));
            }
            evidence.refused += 1;
            continue;
        }
        let report = root.update(frame, incremental.pipeline_mut());
        incremental.settle();
        evidence.created = evidence.created.saturating_add(report.created);
        evidence.removed = evidence.removed.saturating_add(report.removed);
        evidence.patched = evidence.patched.saturating_add(report.patched);
        evidence.moved = evidence.moved.saturating_add(report.moved);
        keyed_contract(&previous.children, &frame.children)?;
        compare_with_rebuild(index, frame, &incremental)?;
        previous.clone_from(frame);
    }
    evidence.frames = frames.len();
    evidence.a11y_nodes = incremental
        .pipeline()
        .a11y_snapshot()
        .map_or(0, |tree| tree.nodes.len());
    Ok(evidence)
}

/// The deterministic corpus bytes for one blessed scenario name: FNV-1a
/// over the name, spelled as the magic plus six rotated words.
#[must_use]
pub fn corpus_seed(scenario: &str) -> Vec<u8> {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in scenario.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut data = SEED_MAGIC.to_vec();
    for shift in [0, 11, 17, 23, 33, 41] {
        data.extend_from_slice(&hash.rotate_left(shift).to_le_bytes());
    }
    data
}

/// The sibling list a step targets: walk `hops` keyed levels down, each hop
/// choosing a child by `pick`.
fn list_at(list: &mut Vec<SeedChild>, hops: u8, pick: u8) -> &mut Vec<SeedChild> {
    if hops == 0 || list.is_empty() {
        return list;
    }
    let index = usize::from(pick) % list.len();
    list_at(&mut list[index].children, hops - 1, pick)
}

/// Nodes in a tree, root included.
fn count_nodes(children: &[SeedChild]) -> usize {
    children
        .iter()
        .map(|child| 1 + count_nodes(&child.children))
        .sum()
}

/// Applies one four-byte step to the sibling list `op`'s path selects.
fn apply_step(state: &mut Vec<SeedChild>, step: [u8; 4], next_key: &mut u64) {
    let [op, a, b, c] = step;
    let total = count_nodes(state);
    let target = list_at(state, c % 4, a);
    match op % 8 {
        0 => {
            if target.len() < MAX_CHILDREN && total < MAX_NODES {
                let at = usize::from(a) % (target.len() + 1);
                let element = ELEMENTS[usize::from(b) % ELEMENTS.len()];
                target.insert(
                    at,
                    SeedChild {
                        key: *next_key,
                        element,
                        text: text_for(element, a),
                        children: Vec::new(),
                    },
                );
                *next_key = next_key.saturating_add(1);
            }
        }
        1 => {
            if !target.is_empty() {
                let at = usize::from(a) % target.len();
                target.remove(at);
            }
        }
        2 => {
            if target.len() > 1 {
                let from = usize::from(a) % target.len();
                let to = usize::from(b) % target.len();
                let child = target.remove(from);
                target.insert(to.min(target.len()), child);
            }
        }
        3 => {
            if !target.is_empty() {
                let at = usize::from(a) % target.len();
                target[at].element = ELEMENTS[usize::from(b) % ELEMENTS.len()];
                target[at].text = text_for(target[at].element, a);
            }
        }
        4 => {
            if !target.is_empty() {
                let at = usize::from(a) % target.len();
                target[at].text = text_for(target[at].element, b);
            }
        }
        5 => {
            if !target.is_empty() {
                let by = usize::from(a) % target.len();
                target.rotate_left(by);
            }
        }
        6 => {
            // The deliberate contract violation: copy one sibling's key onto
            // another. `check_frame` names it; the frame is never patched.
            if target.len() > 1 {
                let source = usize::from(a) % target.len();
                let destination = (source + 1 + usize::from(b) % (target.len() - 1)) % target.len();
                target[destination].key = target[source].key;
            }
        }
        _ => {
            if target.len() > 1 {
                let left = usize::from(a) % target.len();
                let right = usize::from(b) % target.len();
                target.swap(left, right);
            }
        }
    }
}

/// The view one child list declares: a `column` root over keyed children.
fn view_of(children: &[SeedChild]) -> ViewNode {
    let mut root = ViewNode::element("column");
    for child in children {
        root = root.child(child.view());
    }
    root
}

/// Mounts the same frame fresh and compares the two a11y snapshots.
fn compare_with_rebuild(
    index: usize,
    frame: &ViewNode,
    incremental: &TestHarness,
) -> Result<(), String> {
    let mut fresh = TestHarness::new(FUZZ_VIEWPORT.0, FUZZ_VIEWPORT.1);
    let _root = ViewRoot::mount(frame, fresh.pipeline_mut(), default_registry());
    fresh.settle();
    let patched = incremental
        .pipeline()
        .a11y_snapshot()
        .ok_or_else(|| format!("frame {index}: the patched tree built no a11y snapshot"))?;
    let rebuilt = fresh
        .pipeline()
        .a11y_snapshot()
        .ok_or_else(|| format!("frame {index}: the rebuilt tree built no a11y snapshot"))?;
    // Node ids are arena ids folded into the path hash, so two pipelines
    // never agree on them. Canonicalize ids to pre-order positions before
    // comparing: every other field, the child order included, must agree.
    if canonical(patched) == canonical(rebuilt) {
        return Ok(());
    }
    Err(format!(
        "frame {index}: the patched tree diverges from the rebuild\n  patched: {}\n  rebuilt: {}\n  canonical patched: {:?}\n  canonical rebuilt: {:?}",
        summarize(patched),
        summarize(rebuilt),
        canonical(patched),
        canonical(rebuilt)
    ))
}

/// A snapshot with arena ids replaced by pre-order positions and geometry
/// dropped: the pipeline-independent shape two mounts can agree on.
///
/// Bounds are the layout tier's contract, not the reconcile tier's: the
/// `incremental_layout` target (M170) owns the dirty-propagation-vs-rebuild
/// geometry oracle. This target owns identity, structure, order, props and
/// the words they carry, so a geometry difference is recorded by M170, not
/// reported as a reconcile divergence.
fn canonical(tree: &TreeSnapshot) -> (Option<usize>, Vec<alacer_core::passes::TreeNode>) {
    let index_of = |id: u64| tree.nodes.iter().position(|node| node.id == id);
    let root = tree.root.and_then(index_of);
    let nodes = tree
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| {
            let mut node = node.clone();
            node.id = u64::try_from(index).unwrap_or(u64::MAX);
            node.bounds = None;
            node.children = node
                .children
                .iter()
                .filter_map(|child| index_of(*child))
                .map(|child| u64::try_from(child).unwrap_or(u64::MAX))
                .collect();
            node
        })
        .collect();
    (root, nodes)
}

/// A bounded, readable sketch of a snapshot for a failure message.
fn summarize(tree: &TreeSnapshot) -> String {
    let nodes: Vec<String> = tree
        .nodes
        .iter()
        .take(8)
        .map(|node| format!("{:?} {:?} {:?}", node.role, node.label, node.value))
        .collect();
    format!(
        "root {:?}, {} nodes: {}{}",
        tree.root,
        tree.nodes.len(),
        nodes.join(", "),
        if tree.nodes.len() > 8 { ", …" } else { "" }
    )
}

/// The keyed contract at every sibling list: `apply(old, reconcile(old,
/// new)) == new`, recursively into every new child (an inserted child is a
/// reconcile from the empty list). Positional lists have no keyed contract;
/// their surviving children still recurse pairwise.
fn keyed_contract(old: &[ViewNode], new: &[ViewNode]) -> Result<(), String> {
    if old.iter().chain(new).any(|child| child.key.is_none()) {
        for (index, child) in new.iter().enumerate() {
            if let Some(previous) = old
                .get(index)
                .filter(|previous| previous.element == child.element)
            {
                keyed_contract(&previous.children, &child.children)?;
            }
        }
        return Ok(());
    }
    let old_keys: Vec<u64> = old
        .iter()
        .map(|child| child.key.unwrap_or_default())
        .collect();
    let new_keys: Vec<u64> = new
        .iter()
        .map(|child| child.key.unwrap_or_default())
        .collect();
    let result = reconcile_checked(&old_keys, &new_keys).map_err(|refusal| {
        format!("a validated frame still refused: {refusal} (old {old_keys:?}, new {new_keys:?})")
    })?;
    let applied = apply(&old_keys, &result.ops);
    if applied != new_keys {
        return Err(format!(
            "the keyed ops transform {old_keys:?} into {applied:?}, not {new_keys:?} (ops {:?})",
            result.ops
        ));
    }
    for child in new {
        let previous: &[ViewNode] = old
            .iter()
            .find(|candidate| candidate.key == child.key)
            .filter(|candidate| candidate.element == child.element)
            .map_or(&[], |candidate| candidate.children.as_slice());
        keyed_contract(previous, &child.children)?;
    }
    Ok(())
}
