#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M290 exit criteria (ADR-0214): the book is a whole, well-formed mdBook.
//!
//! Four contracts over `docs/book`:
//!
//! 1. **No orphans, no ghosts.** Every chapter `SUMMARY.md` lists exists,
//!    and every markdown file under `src/` is listed (except the summary
//!    itself).
//! 2. **One H1 per chapter.** The first non-empty line is the only `# `
//!    heading in the file.
//! 3. **Tutorials are grounded.** Each of the counter, todo and dashboard
//!    tutorials names an example file under `crates/alacer/examples` that
//!    really exists.
//! 4. **The spec is one link away.** The book links `architecture.md`; the
//!    spec is not duplicated into the book.
//!
//! The link check and the Rust-fence compilation are the Python gate
//! (`scripts/check_book_links.py`), run in CI beside `mdbook build`.

use std::fs;
use std::path::{Path, PathBuf};

/// The repository root, from this crate's manifest directory.
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn src() -> PathBuf {
    root().join("docs/book/src")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The chapter paths `SUMMARY.md` links, relative to `src/`.
fn summary_chapters(summary: &str) -> Vec<String> {
    summary
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if !line.starts_with('-') && !line.starts_with('[') {
                return None;
            }
            let open = line.find("](")?;
            let close = line[open + 2..].find(')')? + open + 2;
            let target = &line[open + 2..close];
            Path::new(target)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
                .then(|| target.to_string())
        })
        .collect()
}

/// Every markdown file under `dir`, recursively.
fn markdown_files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "md") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

#[test]
fn m290_summary_lists_every_chapter_and_no_orphan_exists() {
    let src = src();
    let summary = read(&src.join("SUMMARY.md"));
    let listed: Vec<PathBuf> = summary_chapters(&summary)
        .into_iter()
        .map(|chapter| src.join(chapter))
        .collect();

    assert!(!listed.is_empty(), "SUMMARY.md lists no chapters");
    for chapter in &listed {
        assert!(
            chapter.is_file(),
            "SUMMARY.md lists a missing file: {}",
            chapter.display()
        );
    }

    let mut on_disk = markdown_files(&src);
    on_disk.retain(|path| path.file_name().is_some_and(|name| name != "SUMMARY.md"));
    for orphan in &on_disk {
        assert!(
            listed.contains(orphan),
            "orphan chapter not in SUMMARY.md: {}",
            orphan.display()
        );
    }
    assert_eq!(listed.len(), on_disk.len(), "SUMMARY.md and src/ disagree");
}

#[test]
fn m290_every_chapter_starts_with_exactly_one_h1() {
    let src = src();
    for chapter in summary_chapters(&read(&src.join("SUMMARY.md"))) {
        let path = src.join(&chapter);
        let content = read(&path);
        let h1: Vec<&str> = content
            .lines()
            .filter(|line| line.starts_with("# "))
            .collect();
        assert_eq!(
            h1.len(),
            1,
            "{} has {} H1 headings, want exactly 1",
            path.display(),
            h1.len()
        );
        let first = content
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default();
        assert_eq!(
            first,
            h1[0],
            "{} does not start with its H1",
            path.display()
        );
    }
}

#[test]
fn m290_tutorials_reference_examples_that_exist() {
    let root = root();
    let examples = root.join("crates/alacer/examples");
    let marker = "crates/alacer/examples/";
    for tutorial in ["counter", "todo", "dashboard"] {
        let path = src().join("tutorials").join(format!("{tutorial}.md"));
        let content = read(&path);
        let mut referenced = 0;
        for rest in content.split(marker).skip(1) {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.')
                .collect();
            if name.is_empty() {
                continue;
            }
            referenced += 1;
            assert!(
                examples.join(&name).is_file(),
                "{} references a missing example: {name}",
                path.display()
            );
        }
        assert!(referenced > 0, "{} references no example", path.display());
    }
}

#[test]
fn m290_the_spec_is_linked_not_duplicated() {
    let src = src();
    let mut linked = false;
    for chapter in markdown_files(&src) {
        if read(&chapter).contains("architecture.md") {
            linked = true;
        }
    }
    assert!(linked, "no chapter links the architecture specification");
    assert!(
        !src.join("architecture.md").exists(),
        "the spec must stay in docs/, not be copied into the book"
    );
}
