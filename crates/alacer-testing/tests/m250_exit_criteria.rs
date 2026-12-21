#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M250 exit criteria (§5, ADR-0203): the a11y language tier.
//!
//! Pins the three contracts the milestone names:
//!
//! - **Document language.** The root node carries the message seam's active
//!   locale, or `en` when none is installed ([`alacer_core::l10n`]).
//! - **Per-node language.** A widget's declared `language()` rides its node,
//!   and a descendant that declares none inherits its nearest declaring
//!   ancestor's tag (AccessKit's own contract: "only set this when it differs
//!   from the parent").
//! - **Mixed runs.** A tree with a French run and a Japanese run carries both
//!   tags beside the English document.
//!
//! Every test runs the real pipeline (A4) through the harness and reads the
//! AccessKit tree the installed sink produced — the platform-facing a11y
//! tree, never the widget tree. Inheritance is resolved the way a consumer
//! resolves it: walk the node's ancestors for the nearest `Language`.

use accesskit::TreeUpdate;
use alacer_a11y::{AccessKitSink, find_in_update};
use alacer_core::l10n::{Locale, install_active_locale};
use alacer_core::widget::{LabelSource, Role, Widget};
use alacer_testing::TestHarness;
use alacer_widgets::{BoxedWidget as _, Column, Label};

/// A container probe that declares a language: the scope a child sits in.
/// Only `language()` is overridden; the role, label and layout are the
/// defaults a plain container answers.
struct LanguageScope {
    language: Option<String>,
}

impl LanguageScope {
    fn new(language: &str) -> Self {
        Self {
            language: Some(language.to_owned()),
        }
    }
}

impl Widget for LanguageScope {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
    fn role(&self) -> Role {
        Role::Container
    }
    fn label(&self) -> LabelSource {
        LabelSource::text("language scope")
    }
    fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }
}

/// The full AccessKit tree the harness's installed sink holds: the same
/// builder the deltas use, forced full so every node is readable.
fn accesskit_update(harness: &mut TestHarness) -> TreeUpdate {
    harness
        .pipeline_mut()
        .a11y_sink_mut()
        .as_any_mut()
        .expect("the harness's sink carries the type-erased escape hatch")
        .downcast_mut::<AccessKitSink>()
        .expect("the harness installs the AccessKit sink")
        .full_tree_update()
        .expect("pass 9 published a tree")
}

/// The root node's id-path hash, as the a11y snapshot resolved it.
fn root_hash(harness: &TestHarness) -> u64 {
    harness
        .pipeline()
        .a11y_snapshot()
        .and_then(|tree| tree.root)
        .expect("a root is mounted")
}

/// The id-path hash of the node the a11y query resolves.
fn node_hash(harness: &TestHarness, role: Role, name: &str) -> u64 {
    harness.expect_a11y(role, name).id
}

/// The language a node is voiced in: its own `Language` property, else the
/// nearest ancestor's, else none. This is the inheritance the AccessKit
/// contract describes, resolved from the tree alone (no widget internals).
fn effective_language(update: &TreeUpdate, id: u64) -> Option<String> {
    let mut parents = std::collections::HashMap::new();
    for (node_id, node) in &update.nodes {
        for child in node.children() {
            parents.insert(child.0, node_id.0);
        }
    }
    let mut cursor = Some(id);
    while let Some(current) = cursor {
        if let Some((_, node)) = update
            .nodes
            .iter()
            .find(|(node_id, _)| node_id.0 == current)
            && let Some(language) = node.language()
        {
            return Some(language.to_owned());
        }
        cursor = parents.get(&current).copied();
    }
    None
}

#[test]
fn m250_the_root_carries_the_document_language() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(320.0, 240.0);
    let root = harness.mount(Column::new().boxed());
    let _ = harness.add_child(root, Label::new("Hello").boxed());
    harness.settle();

    let root_id = root_hash(&harness);
    let update = accesskit_update(&mut harness);
    let root_node = find_in_update(&update, root_id).expect("the root rides the full tree");
    assert_eq!(
        root_node.language(),
        Some("en"),
        "no installed locale reads as en — the fallback tail every chain ends at"
    );
}

#[test]
fn m250_the_document_language_follows_the_active_locale() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(320.0, 240.0);
    let root = harness.mount(Column::new().boxed());
    let _ = harness.add_child(root, Label::new("こんにちは").boxed());
    harness.settle();

    install_active_locale(Locale::parse("ja-JP").expect("a well-formed tag"));
    let root_id = root_hash(&harness);
    let update = accesskit_update(&mut harness);
    let root_node = find_in_update(&update, root_id).expect("the root rides the full tree");
    assert_eq!(
        root_node.language(),
        Some("ja-jp"),
        "the installed locale is the document language (normalized to BCP 47's lowercase)"
    );
}

#[test]
fn m250_a_widgets_declared_language_rides_its_node() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(320.0, 240.0);
    let root = harness.mount(Column::new().boxed());
    let _ = harness.add_child(root, Label::new("Bienvenue").language("fr-FR").boxed());
    harness.settle();

    let id = node_hash(&harness, Role::Label, "Bienvenue");
    let update = accesskit_update(&mut harness);
    let node = find_in_update(&update, id).expect("the worded node rides");
    assert_eq!(
        node.language(),
        Some("fr-FR"),
        "the declared tag is the node's own word, verbatim"
    );
}

#[test]
fn m250_a_child_inherits_its_parents_language() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(320.0, 240.0);
    let root = harness.mount(LanguageScope::new("fr-FR").boxed());
    let _ = harness.add_child(root, Label::new("Bonjour").boxed());
    harness.settle();

    let child = node_hash(&harness, Role::Label, "Bonjour");
    let update = accesskit_update(&mut harness);
    assert_eq!(
        find_in_update(&update, child)
            .expect("the child rides")
            .language(),
        None,
        "the child declares none, so it sets nothing — AccessKit inherits the parent"
    );
    assert_eq!(
        effective_language(&update, child).as_deref(),
        Some("fr-FR"),
        "the nearest declaring ancestor is the language it is voiced in"
    );
}

#[test]
fn m250_a_plain_node_under_a_plain_root_carries_the_document_default() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(320.0, 240.0);
    let root = harness.mount(Column::new().boxed());
    let _ = harness.add_child(root, Label::new("Plain").boxed());
    harness.settle();

    let child = node_hash(&harness, Role::Label, "Plain");
    let update = accesskit_update(&mut harness);
    assert_eq!(
        find_in_update(&update, child)
            .expect("the plain child rides")
            .language(),
        None,
        "nothing declares a language down this path, so no node repeats one"
    );
    assert_eq!(
        effective_language(&update, child).as_deref(),
        Some("en"),
        "the document default is what the plain subtree is voiced in"
    );
}

#[test]
fn m250_a_mixed_language_tree_carries_both_tags() {
    let _guard = alacer_core::flux::batch_test_lock();
    let mut harness = TestHarness::new(360.0, 280.0);
    let root = harness.mount(Column::new().boxed());
    let _ = harness.add_child(root, Label::new("Bienvenue").language("fr-FR").boxed());
    let japanese = harness.add_child(root, LanguageScope::new("ja-JP").boxed());
    let _ = harness.add_child(japanese, Label::new("ようこそ").boxed());
    harness.settle();

    let french = node_hash(&harness, Role::Label, "Bienvenue");
    let japanese_child = node_hash(&harness, Role::Label, "ようこそ");
    let root_id = root_hash(&harness);
    let update = accesskit_update(&mut harness);

    assert_eq!(
        effective_language(&update, french).as_deref(),
        Some("fr-FR"),
        "the French run declares its own tag"
    );
    assert_eq!(
        effective_language(&update, japanese_child).as_deref(),
        Some("ja-JP"),
        "the Japanese run inherits its scope's tag"
    );
    assert_eq!(
        find_in_update(&update, root_id)
            .expect("the root rides")
            .language(),
        Some("en"),
        "the document stays English around the declared runs"
    );
}
