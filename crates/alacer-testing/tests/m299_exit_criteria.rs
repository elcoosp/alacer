#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M299 exit-criteria integration tests (§11.5, ADR-0267): the FAQ and
//! troubleshooting guide.
//!
//! Every question in the guide is one a user hit in a real gate (a backend
//! refusal, a headless CI run, a snapshot drift, an IME anchor, a silent
//! screen reader, an inspector that will not connect, a patch that does not
//! land, an MSRV mismatch, a benchmark number that does not match the
//! README, packaging). The suite keeps the guide honest: every answer must
//! point at a document or an API that exists.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

const REQUIRED_TOPICS: &[(&str, &str)] = &[
    ("backend refusal", "ALACER_SOFTWARE"),
    ("headless CI", "alacer-testing"),
    ("snapshot drift", "ALACER_SNAPSHOT_TOLERANCE"),
    ("IME anchor", "ime_caret_area"),
    ("screen reader", "a11y-guide.md"),
    ("inspector connection", "inspector-security.md"),
    ("hot reload", "hot-reload.md"),
    ("MSRV", "msrv.md"),
    ("benchmark numbers", "rig.json"),
    ("packaging", "templates"),
];

#[test]
fn the_faq_answers_every_documented_topic() {
    let faq = read("docs/production/faq.md");
    for (topic, anchor) in REQUIRED_TOPICS {
        assert!(
            faq.contains(anchor),
            "the FAQ covers {topic} (expected {anchor:?})"
        );
    }
}

#[test]
fn every_linked_path_in_the_faq_exists() {
    let faq = read("docs/production/faq.md");
    let root = repo_root();
    let mut checked = 0;
    for word in
        faq.split(|c: char| c.is_whitespace() || c == '(' || c == ')' || c == ',' || c == ';')
    {
        let word =
            word.trim_matches(|c: char| c == '`' || c == '[' || c == ']' || c == ':' || c == '.');
        let looks_like_path = word.contains('/')
            && (word.starts_with("docs/")
                || word.starts_with("scripts/")
                || word.starts_with("benchmarks/")
                || word.starts_with("crates/")
                || word.starts_with("templates/")
                || word.starts_with("template/"));
        if !looks_like_path {
            continue;
        }
        let path = word.split('#').next().unwrap_or(word);
        assert!(
            root.join(path).exists(),
            "FAQ links {path}, which does not exist"
        );
        checked += 1;
    }
    assert!(
        checked >= 8,
        "the FAQ links real documents ({checked} checked)"
    );
}

#[test]
fn the_book_carries_the_faq_chapter() {
    let summary = read("docs/book/src/SUMMARY.md");
    assert!(
        summary.contains("reference/faq.md"),
        "the book's summary lists the FAQ chapter"
    );
    let chapter = read("docs/book/src/reference/faq.md");
    assert!(
        chapter.contains("docs/production/faq.md"),
        "the chapter points at the full guide"
    );
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0267-m299-scope.md");
    assert!(adr.is_file(), "M299's scope ADR is committed");
}
