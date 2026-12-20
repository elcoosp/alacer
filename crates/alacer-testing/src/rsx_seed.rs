//! The `rsx_reconcile` fuzz seed format and the patch-vs-rebuild oracle
//! (M160, ADR-0165).
//!
//! The fuzz target in `fuzz/fuzz_targets/rsx_reconcile.rs` and the M160
//! exit-criteria suite share this module so the bytes in
//! `fuzz/corpus/rsx_reconcile/` mean exactly one thing in both places: a
//! [`ChurnScript`] of keyed `rsx!` frames.
//!
//! A seed is a byte string beginning with [`SEED_MAGIC`]; the payload is
//! read as a small churn program:
//!
//! 1. one byte sizes the opening child list (`1..=6`), then each opening
//!    child spends a kind byte and a text byte;
//! 2. every following four-byte step is one operation on the list —
//!    insert, remove, move, replace the element, rewrite the text, or
//!    rotate;
//! 3. each step leaves a frame, capped at [`MAX_FRAMES`], and every list
//!    is capped at [`MAX_CHILDREN`].
//!
//! Every child is keyed and every key is unique within its sibling list,
//! so the retained tree always takes the keyed LIS path (§6.2). A `row`
//! child carries keyed `label` grandchildren, so the nested keyed path is
//! exercised too.
//!
//! The corpus is generated from the blessed M1 scenario names: the
//! harness's blessed snapshots are pixels, not view trees, so a seed is
//! the scenario's name folded into bytes by [`corpus_seed`] rather than a
//! copy of the image. One seed per `m1_*.png` keeps the linkage checkable
//! (the M160 suite asserts it).
//!
//! The invariant [`ChurnScript::drive`] asserts on every frame is the
//! §6.4 equivalence property: the incrementally patched tree's a11y
//! snapshot equals a fresh mount of the same view, and the keyed ops
//! transform the old key list into the new one exactly. Geometry is
//! excluded from that comparison: bounds are the layout tier's contract,
//! owned by the `incremental_layout` target (M170), while this target owns
//! identity, structure, order, props and the words they carry.

use crate::TestHarness;
use alacer_core::passes::TreeSnapshot;
use alacer_view::{ViewNode, ViewRoot};
use alacer_widgets::default_registry;

/// The four-byte corpus magic every seed begins with (`ARX1`).
pub const SEED_MAGIC: [u8; 4] = *b"ARX1";

/// The most children one sibling list may hold while decoding.
pub const MAX_CHILDREN: usize = 12;

/// The most frames one seed may produce (the opening frame included).
pub const MAX_FRAMES: usize = 10;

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
    /// Builds a child from two bytes: the kind and the text. A `row`
    /// spends the text byte as its grandchild count instead and carries
    /// keyed `label` children (the nested keyed path).
    fn from_bytes(key: u64, kind: u8, text: u8) -> Self {
        let element = ELEMENTS[usize::from(kind) % ELEMENTS.len()];
        let mut children = Vec::new();
        if element == "row" {
            let count = 1 + usize::from(text) % 3;
            for index in 0..count {
                let child_key = key
                    .saturating_mul(16)
                    .saturating_add(u64::try_from(index).unwrap_or(u64::MAX));
                children.push(Self {
                    key: child_key,
                    element: "label",
                    text: format!("item {index}"),
                    children: Vec::new(),
                });
            }
        }
        Self {
            key,
            element,
            text: text_for(element, text),
            children,
        }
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
        let mut cursor = 0_usize;
        let count = 1 + usize::from(take(payload, &mut cursor)?) % 6;
        let mut initial = Vec::with_capacity(count);
        let mut next_key = 0_u64;
        for _ in 0..count {
            let kind = take(payload, &mut cursor)?;
            let text = take(payload, &mut cursor)?;
            initial.push(SeedChild::from_bytes(next_key, kind, text));
            next_key = next_key.saturating_add(1);
        }
        let mut steps = Vec::new();
        while cursor + 4 <= payload.len() && steps.len() < MAX_FRAMES - 1 {
            let step = payload.get(cursor..cursor + 4)?;
            steps.push([step[0], step[1], step[2], step[3]]);
            cursor += 4;
        }
        Some(Self {
            initial,
            steps,
            next_key,
        })
    }

    /// The number of frames this script produces.
    #[must_use]
    pub fn frame_count(&self) -> usize {
        1 + self.steps.len()
    }

    /// The child lists this script walks, opening frame first.
    fn frames(&self) -> Vec<Vec<SeedChild>> {
        let mut state = self.initial.clone();
        let mut next_key = self.next_key;
        let mut frames = vec![state.clone()];
        for step in &self.steps {
            apply(&mut state, *step, &mut next_key);
            frames.push(state.clone());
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
        let frames = self.frames();
        let mut evidence = ReconcileEvidence::default();
        let mut incremental = TestHarness::new(FUZZ_VIEWPORT.0, FUZZ_VIEWPORT.1);
        let mut root = ViewRoot::mount(
            &view_of(&frames[0]),
            incremental.pipeline_mut(),
            default_registry(),
        );
        incremental.settle();
        compare_with_rebuild(0, &frames[0], &incremental)?;
        let mut previous = frames[0].clone();
        for (index, frame) in frames.iter().enumerate().skip(1) {
            let report = root.update(&view_of(frame), incremental.pipeline_mut());
            incremental.settle();
            evidence.created = evidence.created.saturating_add(report.created);
            evidence.removed = evidence.removed.saturating_add(report.removed);
            evidence.patched = evidence.patched.saturating_add(report.patched);
            evidence.moved = evidence.moved.saturating_add(report.moved);
            keyed_contract(&previous, frame)?;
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
}

/// What one seed proved: the frames walked and the patch accounting summed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReconcileEvidence {
    /// Frames walked (the opening mount included).
    pub frames: usize,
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

/// One byte at the cursor, advancing it.
fn take(payload: &[u8], cursor: &mut usize) -> Option<u8> {
    let byte = *payload.get(*cursor)?;
    *cursor += 1;
    Some(byte)
}

/// Applies one four-byte step to the sibling list.
fn apply(state: &mut Vec<SeedChild>, step: [u8; 4], next_key: &mut u64) {
    let [op, a, b, _c] = step;
    match op % 6 {
        0 => {
            if state.len() < MAX_CHILDREN {
                let at = usize::from(a) % (state.len() + 1);
                let child = SeedChild::from_bytes(*next_key, b, a);
                *next_key = next_key.saturating_add(1);
                state.insert(at, child);
            }
        }
        1 => {
            if !state.is_empty() {
                let at = usize::from(a) % state.len();
                state.remove(at);
            }
        }
        2 => {
            if state.len() > 1 {
                let from = usize::from(a) % state.len();
                let to = usize::from(b) % state.len();
                let child = state.remove(from);
                state.insert(to.min(state.len()), child);
            }
        }
        3 => {
            if !state.is_empty() {
                let at = usize::from(a) % state.len();
                let key = state[at].key;
                state[at] = SeedChild::from_bytes(key, b, a);
            }
        }
        4 => {
            if !state.is_empty() {
                let at = usize::from(a) % state.len();
                let element = state[at].element;
                state[at].text = text_for(element, b);
            }
        }
        _ => {
            if !state.is_empty() {
                let by = usize::from(a) % state.len();
                state.rotate_left(by);
            }
        }
    }
}

/// The view one child list declares: a `column` root over keyed children.
fn view_of(children: &[SeedChild]) -> ViewNode {
    let mut root = ViewNode::element("column");
    for child in children {
        root = root.child(node_of(child));
    }
    root
}

/// The view one child declares, its subtree included.
fn node_of(child: &SeedChild) -> ViewNode {
    let mut node = ViewNode::element(child.element)
        .key(child.key)
        .prop("text", child.text.clone());
    for grandchild in &child.children {
        node = node.child(node_of(grandchild));
    }
    node
}

/// Mounts the same frame fresh and compares the two a11y snapshots.
fn compare_with_rebuild(
    index: usize,
    frame: &[SeedChild],
    incremental: &TestHarness,
) -> Result<(), String> {
    let mut fresh = TestHarness::new(FUZZ_VIEWPORT.0, FUZZ_VIEWPORT.1);
    let _root = ViewRoot::mount(&view_of(frame), fresh.pipeline_mut(), default_registry());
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
/// new)) == new`, recursively into survivors whose element stayed.
fn keyed_contract(old: &[SeedChild], new: &[SeedChild]) -> Result<(), String> {
    let old_keys: Vec<u64> = old.iter().map(|child| child.key).collect();
    let new_keys: Vec<u64> = new.iter().map(|child| child.key).collect();
    let ops = alacer_view::reconcile(&old_keys, &new_keys).ops;
    let applied = alacer_view::apply(&old_keys, &ops);
    if applied != new_keys {
        return Err(format!(
            "the keyed ops transform {old_keys:?} into {applied:?}, not {new_keys:?} (ops {ops:?})"
        ));
    }
    for child in new {
        if let Some(previous) = old.iter().find(|candidate| candidate.key == child.key)
            && previous.element == child.element
        {
            keyed_contract(&previous.children, &child.children)?;
        }
    }
    Ok(())
}
