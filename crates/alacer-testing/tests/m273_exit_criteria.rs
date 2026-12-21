#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M273 exit-criteria integration tests (ADR-0204): error boundaries.
//!
//! The milestone adds a Result-shaped door beside the panicking mount and
//! reconcile path, and refuses panic recovery by name. Four contracts:
//!
//! 1. **A failing build is a typed `Err`.** An unregistered element, a
//!    repeated sibling key, or a root element change answers the M168
//!    umbrella with a `view.*` species through `try_mount` / `try_update` —
//!    and the mounted tree is untouched, because validation runs before the
//!    arena does.
//! 2. **The fallback renders.** `boundary` turns the typed `Err` into a
//!    fallback subtree, and that subtree mounts and paints like any other.
//! 3. **A valid build is unchanged.** The `try_*` doors answer exactly what
//!    the infallible doors answer for the same tree, and `try_tick` surfaces
//!    the pipeline's layout refusal through the same umbrella.
//! 4. **No `catch_unwind`.** Framework source never recovers from a panic;
//!    the boundary is for `Err`, not for unwinding.

use alacer_core::error::{Error, ViewRefusal};
use alacer_core::geom::Size;
use alacer_core::widget::{LabelSource, Role, Widget};
use alacer_testing::TestHarness;
use alacer_view::{ViewNode, ViewRoot, WidgetRegistry, boundary};
use std::path::{Path, PathBuf};

/// A text-carrying probe element: label resolves to its text, patching
/// rewrites it in place. Enough to observe identity and content.
struct BoxProbe {
    text: String,
}

impl Widget for BoxProbe {
    fn role(&self) -> Role {
        Role::Label
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.text.clone())
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

fn box_create(props: &alacer_view::ElementProps<'_>) -> BoxProbe {
    BoxProbe {
        text: props.text("text").unwrap_or_default().to_string(),
    }
}

fn box_patch(probe: &mut BoxProbe, props: &alacer_view::ElementProps<'_>) -> bool {
    match props.text("text") {
        Some(text) => {
            probe.text = text.to_string();
            true
        }
        None => false,
    }
}

/// The suite's registry: a normal element and the fallback element. The
/// name `"missing"` is deliberately absent, so a view can name it.
fn probe_registry() -> WidgetRegistry {
    let mut registry = WidgetRegistry::new();
    registry.register("box", box_create, box_patch);
    registry.register("fallback", box_create, box_patch);
    registry
}

/// The label tree of an arena subtree — the rendered shape.
fn walk_labels(arena: &alacer_core::Arena, node: alacer_core::NodeId) -> String {
    let label = arena.widget(node).label().resolve();
    let children: Vec<String> = arena
        .children(node)
        .iter()
        .map(|child| walk_labels(arena, *child))
        .collect();
    if children.is_empty() {
        label
    } else {
        format!("{label}[{}]", children.join(","))
    }
}

fn label_tree(harness: &TestHarness, node: alacer_core::NodeId) -> String {
    walk_labels(harness.pipeline().arena(), node)
}

fn root_view() -> ViewNode {
    ViewNode::element("box")
        .prop("text", "root")
        .child(ViewNode::element("box").prop("text", "child"))
}

#[test]
fn a_failing_build_returns_the_typed_err_through_try_update() {
    let mut harness = TestHarness::new(320.0, 240.0);
    let mut root = ViewRoot::try_mount(&root_view(), harness.pipeline_mut(), probe_registry())
        .expect("a registered tree mounts");
    let before = label_tree(&harness, root.root_id());

    let failing = ViewNode::element("box")
        .prop("text", "root")
        .child(ViewNode::element("missing").prop("text", "nope"));
    let error = root
        .try_update(&failing, harness.pipeline_mut())
        .expect_err("an unregistered element refuses");

    assert_eq!(error.species(), "view.unknown_element");
    let Error::View(ViewRefusal::UnknownElement { element }) = &error else {
        panic!("expected the view seam's unknown-element refusal, got {error:?}");
    };
    assert_eq!(element, "missing");
    assert_eq!(
        label_tree(&harness, root.root_id()),
        before,
        "validation refuses before the arena mutates"
    );
}

#[test]
fn the_fallback_renders_when_a_build_fails() {
    let mut harness = TestHarness::new(320.0, 240.0);
    let mut root = ViewRoot::try_mount(&root_view(), harness.pipeline_mut(), probe_registry())
        .expect("a registered tree mounts");

    let failing = ViewNode::element("box").child(ViewNode::element("missing"));
    let error = root
        .try_update(&failing, harness.pipeline_mut())
        .expect_err("the bad subtree refuses");

    // The app's boundary: render a fallback keyed on the typed species.
    let fallback = boundary(Err(error), |error| {
        ViewNode::element("box").prop("text", "root").child(
            ViewNode::element("fallback").prop("text", format!("failed: {}", error.species())),
        )
    });
    let report = root
        .try_update(&fallback, harness.pipeline_mut())
        .expect("the fallback is a valid tree");
    assert!(
        report.patched + report.created > 0,
        "the fallback replaced the child"
    );
    harness.settle();
    assert_eq!(
        label_tree(&harness, root.root_id()),
        "root[failed: view.unknown_element]",
        "the fallback subtree renders"
    );
}

#[test]
fn a_valid_build_is_unchanged() {
    // The same churn through the infallible and the fallible doors.
    let mut plain_harness = TestHarness::new(320.0, 240.0);
    let mut plain = ViewRoot::mount(&root_view(), plain_harness.pipeline_mut(), probe_registry());
    let next = ViewNode::element("box")
        .prop("text", "root2")
        .child(ViewNode::element("box").prop("text", "child2"));
    let plain_report = plain.update(&next, plain_harness.pipeline_mut());

    let mut try_harness = TestHarness::new(320.0, 240.0);
    let mut fallible =
        ViewRoot::try_mount(&root_view(), try_harness.pipeline_mut(), probe_registry())
            .expect("mount");
    let try_report = fallible
        .try_update(&next, try_harness.pipeline_mut())
        .expect("a valid update");
    assert_eq!(
        plain_report, try_report,
        "the try door answers the same report"
    );
    assert_eq!(
        label_tree(&try_harness, fallible.root_id()),
        label_tree(&plain_harness, plain.root_id()),
        "the try door renders the same tree"
    );

    // The mount door refuses an unknown root element by name.
    let mut harness = TestHarness::new(320.0, 240.0);
    let Err(error) = ViewRoot::try_mount(
        &ViewNode::element("missing"),
        harness.pipeline_mut(),
        probe_registry(),
    ) else {
        panic!("an unknown root refuses");
    };
    assert_eq!(error.species(), "view.unknown_element");

    // A repeated sibling key refuses instead of a debug assertion.
    let duplicate = ViewNode::element("box").children([
        ViewNode::element("box").key(7_u64),
        ViewNode::element("box").key(7_u64),
    ]);
    let error = fallible
        .try_update(&duplicate, try_harness.pipeline_mut())
        .expect_err("duplicate keys refuse");
    assert_eq!(error.species(), "view.duplicate_key");

    // The root element is fixed for the mount; the try door names it.
    let error = fallible
        .try_update(&ViewNode::element("fallback"), try_harness.pipeline_mut())
        .expect_err("a root swap refuses");
    assert_eq!(error.species(), "view.root_element_changed");

    // The pipeline's layout door surfaces through the view umbrella.
    let error = fallible
        .try_tick(try_harness.pipeline_mut(), Size::new(f32::NAN, 240.0))
        .expect_err("a non-finite viewport refuses");
    assert_eq!(error.species(), "frame.layout_error");
    assert!(
        fallible
            .try_tick(try_harness.pipeline_mut(), Size::new(320.0, 240.0))
            .is_ok(),
        "a finite viewport ticks"
    );
}

/// Every `.rs` file under `dir`, recursively.
fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rs_files(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            out.push(path);
        }
    }
}

/// The source before the inline test module: everything after the first
/// `#[cfg(test)]` line is test code, where catching a panic to assert it is
/// legitimate.
fn production_part(text: &str) -> &str {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if line.trim() == "#[cfg(test)]" {
            return &text[..offset];
        }
        offset += line.len();
    }
    text
}

#[test]
fn no_catch_unwind_in_framework_source() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("crates");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates).unwrap().flatten() {
        let src = entry.path().join("src");
        if src.is_dir() {
            rs_files(&src, &mut files);
        }
    }
    assert!(!files.is_empty(), "the walk found the source trees");

    let mut offenders = Vec::new();
    for file in files {
        // The replay fuzz driver contains an expected unwind by design
        // (M179, ADR-0180): replay is allowed to panic, and the driver
        // contains it so a stale recording is a regression, not a fuzz
        // finding. That is test-support code, not framework recovery.
        if file.ends_with("alacer-testing/src/alc_replay.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        if production_part(&text).contains("catch_unwind") {
            offenders.push(file.display().to_string());
        }
    }
    assert!(
        offenders.is_empty(),
        "framework source must not recover from panics with catch_unwind: {offenders:?}"
    );
}
