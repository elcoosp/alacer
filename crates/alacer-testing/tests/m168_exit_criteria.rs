#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M168 exit-criteria integration tests (ADR-0179): the error taxonomy.
//!
//! Three contracts, checked against the real enums and the real document:
//!
//! 1. **Every variant is typed, named, and says something.** For every
//!    refusal enum's `ALL`, `Display` is non-empty and `species()` follows
//!    the naming rules (dotted lowercase `snake_case`, no empty segment).
//! 2. **The document and the code agree exactly.** The taxonomy table in
//!    `docs/production/errors.md` names every variant that exists and no
//!    variant that does not, in both directions.
//! 3. **A refused operation never panics.** A malformed viewport, an empty
//!    focus walk, and a bring-into-view ask on a dead node each answer their
//!    typed refusal instead of unwinding.

use alacer_core::arena::NodeId;
use alacer_core::clipboard::{ClipboardReadRefusal, ClipboardWriteRefusal};
use alacer_core::error::{BackendRefusal, PlatformRefusal};
use alacer_core::geom::Size;
use alacer_core::inspect::{
    ActionRefusal, AnnounceRefusal, ClipboardRefusal, FrameRefusalSpecies, KeyEditRefusal,
    ScrollRefusal, TextWriteRefusal, ValueRefusal,
};
use alacer_core::passes::{
    FocusMove, FocusRefusal, LayoutError, ScrollIntoViewOutcome, ScrollIntoViewRefusal,
};
use alacer_testing::TestHarness;
use std::collections::BTreeSet;

/// The documented table, parsed: the first column of every taxonomy row,
/// stripped of its backticks. Only rows under the `## Taxonomy` heading
/// count, so prose tables elsewhere cannot leak in.
fn documented_species() -> BTreeSet<String> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/production/errors.md"
    );
    let text = std::fs::read_to_string(path).expect("the errors document ships with the repo");
    let mut in_taxonomy = false;
    let mut out = BTreeSet::new();
    for line in text.lines() {
        if line.starts_with("## ") {
            in_taxonomy = line.trim() == "## Taxonomy";
            continue;
        }
        if !in_taxonomy || !line.starts_with('|') {
            continue;
        }
        let Some(first) = line.split('|').nth(1) else {
            continue;
        };
        let cell = first.trim().trim_matches('`');
        // Skip the header and its rule.
        if cell == "Species" || cell.starts_with("---") || cell.is_empty() {
            continue;
        }
        out.insert(cell.to_owned());
    }
    out
}

/// Every species the code declares, one per enum variant.
fn declared_species() -> Vec<&'static str> {
    let mut out = Vec::new();
    out.extend(AnnounceRefusal::ALL.iter().map(|refusal| refusal.species()));
    out.extend(
        ClipboardRefusal::ALL
            .iter()
            .map(|refusal| refusal.species()),
    );
    out.extend(
        ClipboardWriteRefusal::ALL
            .iter()
            .map(|refusal| refusal.species()),
    );
    out.extend(
        ClipboardReadRefusal::ALL
            .iter()
            .map(|refusal| refusal.species()),
    );
    out.extend(ValueRefusal::ALL.iter().map(|refusal| refusal.species()));
    out.extend(ScrollRefusal::ALL.iter().map(|refusal| refusal.species()));
    out.extend(
        TextWriteRefusal::ALL
            .iter()
            .map(|refusal| refusal.species()),
    );
    out.extend(KeyEditRefusal::ALL.iter().map(|refusal| refusal.species()));
    out.extend(ActionRefusal::ALL.iter().map(|refusal| refusal.species()));
    out.extend(
        FrameRefusalSpecies::ALL
            .iter()
            .map(|refusal| refusal.species()),
    );
    out.extend(FocusRefusal::ALL.iter().map(|refusal| refusal.species()));
    out.extend(
        ScrollIntoViewRefusal::ALL
            .iter()
            .map(|refusal| refusal.species()),
    );
    out.extend(PlatformRefusal::ALL.iter().map(|refusal| refusal.species()));
    out.extend(BackendRefusal::ALL.iter().map(|refusal| refusal.species()));
    let layout = LayoutError {
        message: "probe".to_owned(),
        node: Some(NodeId::INVALID),
    };
    out.push(layout.species());
    out
}

/// A species is dotted lowercase `snake_case`: every segment non-empty and
/// made only of `a-z`, `0-9`, and `_`.
fn assert_naming_rules(species: &str) {
    assert!(!species.is_empty(), "a species is never empty");
    for segment in species.split('.') {
        assert!(!segment.is_empty(), "{species}: no empty segment");
        assert!(
            segment
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "{species}: `{segment}` is not lowercase snake_case"
        );
    }
}

/// Every variant of every enum is typed, names a species obeying the rules,
/// and says something.
#[test]
fn every_variant_is_typed_named_and_speaks() {
    for refusal in AnnounceRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in ClipboardRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in ClipboardWriteRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in ClipboardReadRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in ValueRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in ScrollRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in TextWriteRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in KeyEditRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in ActionRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in FrameRefusalSpecies::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in FocusRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in ScrollIntoViewRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in PlatformRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    for refusal in BackendRefusal::ALL {
        assert_naming_rules(refusal.species());
        assert_ne!(refusal.to_string(), "");
    }
    let layout = LayoutError {
        message: "probe".to_owned(),
        node: None,
    };
    assert_naming_rules(layout.species());
    assert_ne!(layout.to_string(), "");
}

/// Each enum's own `ALL` names each of its variants once.
#[test]
fn each_enums_list_is_unique() {
    fn unique<'a>(species: impl Iterator<Item = &'a str>) {
        let mut seen = BTreeSet::new();
        for name in species {
            assert!(seen.insert(name), "`{name}` is listed twice");
        }
    }
    unique(AnnounceRefusal::ALL.iter().map(|r| r.species()));
    unique(ClipboardRefusal::ALL.iter().map(|r| r.species()));
    unique(ClipboardWriteRefusal::ALL.iter().map(|r| r.species()));
    unique(ClipboardReadRefusal::ALL.iter().map(|r| r.species()));
    unique(ValueRefusal::ALL.iter().map(|r| r.species()));
    unique(ScrollRefusal::ALL.iter().map(|r| r.species()));
    unique(TextWriteRefusal::ALL.iter().map(|r| r.species()));
    unique(KeyEditRefusal::ALL.iter().map(|r| r.species()));
    unique(ActionRefusal::ALL.iter().map(|r| r.species()));
    unique(FrameRefusalSpecies::ALL.iter().map(|r| r.species()));
    unique(FocusRefusal::ALL.iter().map(|r| r.species()));
    unique(ScrollIntoViewRefusal::ALL.iter().map(|r| r.species()));
    unique(PlatformRefusal::ALL.iter().map(|r| r.species()));
    unique(BackendRefusal::ALL.iter().map(|r| r.species()));
}

/// The document and the code agree exactly: no documented species without a
/// variant, no variant without a documented species.
#[test]
fn the_document_matches_the_variants_exactly() {
    let documented = documented_species();
    let declared: BTreeSet<String> = declared_species().into_iter().map(str::to_owned).collect();
    let undocumented: Vec<_> = declared.difference(&documented).collect();
    let phantom: Vec<_> = documented.difference(&declared).collect();
    assert!(
        undocumented.is_empty(),
        "variants missing from docs/production/errors.md: {undocumented:?}"
    );
    assert!(
        phantom.is_empty(),
        "documented species with no variant: {phantom:?}"
    );
}

/// The umbrella forwards the inner species unchanged.
#[test]
fn the_umbrella_never_collapses_a_species() {
    let error = alacer_core::error::Error::from(LayoutError {
        message: "probe".to_owned(),
        node: None,
    });
    assert_eq!(error.species(), LayoutError::SPECIES);
    assert_ne!(error.to_string(), "");

    let error = alacer_core::error::Error::Focus(FocusRefusal::NoCandidates);
    assert_eq!(error.species(), FocusRefusal::NoCandidates.species());
}

/// A refused operation answers its typed refusal; nothing unwinds.
#[test]
fn refused_operations_never_panic() {
    let mut harness = TestHarness::new(64.0, 48.0);

    // A malformed viewport: the tick refuses with a typed layout error.
    let refused = harness.pipeline_mut().tick(Size::new(f32::NAN, 48.0));
    let error = refused.expect_err("a non-finite viewport is refused");
    assert_eq!(error.species(), LayoutError::SPECIES);
    assert_ne!(error.to_string(), "");

    // An empty tree: the focus walk refuses, never panics.
    let outcome = harness.pipeline_mut().focus_move(FocusMove::Next);
    let refusal = outcome.refusal().expect("an empty arena has no candidate");
    assert_ne!(refusal.to_string(), "");

    // A dead node: bring-into-view refuses before reading geometry.
    let outcome = harness.pipeline_mut().scroll_into_view(NodeId::INVALID);
    match outcome {
        ScrollIntoViewOutcome::Refused(ScrollIntoViewRefusal::UnknownNode) => {}
        other => panic!("a sentinel is not live, got {other:?}"),
    }
}
