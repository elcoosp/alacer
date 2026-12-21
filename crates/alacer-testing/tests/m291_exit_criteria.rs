#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M291 exit criteria (ADR-0219): the tutorial series is a checked
//! progression, not four essays that happen to sit beside each other.
//!
//! Five contracts over `docs/book/src/tutorials`:
//!
//! 1. **Four chapters, in order.** `counter`, `todo`, `dashboard` and
//!    `shipping` exist and `SUMMARY.md` lists them in that order under
//!    Tutorials.
//! 2. **Each is grounded.** Every chapter links a real file under
//!    `crates/alacer/examples`.
//! 3. **Every Rust fence is accounted for.** It is either compiled (the
//!    plain `rust` fence the Python gate compiles) or `rust,ignore` with a
//!    documented reason on its first comment line.
//! 4. **The progression is a chain.** Every chapter states a goal and an
//!    exercise, the first three narrate the pipeline, and each chapter links
//!    forward to the next.
//! 5. **Shipping invents nothing.** Every `cargo ...` command in the
//!    shipping chapter uses a subcommand the repository itself uses, and
//!    every `--example`/`-p` it names really exists.
//!
//! The link check, the Rust-fence compilation and the `// =>` output
//! assertions are the Python gate (`scripts/check_book_links.py`), run in CI
//! beside `mdbook build`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The series, in reading order.
const TUTORIALS: [&str; 4] = ["counter", "todo", "dashboard", "shipping"];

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

/// One tutorial chapter by name.
fn tutorial(name: &str) -> String {
    read(&src().join("tutorials").join(format!("{name}.md")))
}

/// Every fenced block as `(info, body)`; a fence marker line toggles it.
fn fences(markdown: &str) -> Vec<(String, Vec<String>)> {
    let mut blocks = Vec::new();
    let mut current: Option<(String, Vec<String>)> = None;
    for line in markdown.lines() {
        if let Some(rest) = line.trim_start().strip_prefix("```") {
            match current.take() {
                Some(block) => blocks.push(block),
                None => current = Some((rest.trim().to_string(), Vec::new())),
            }
        } else if let Some((_, body)) = current.as_mut() {
            body.push(line.to_string());
        }
    }
    blocks
}

/// Whether a fence's info string is the Rust language.
fn is_rust(info: &str) -> bool {
    info.split(',')
        .next()
        .is_some_and(|language| language.trim() == "rust")
}

/// Whether a fence's info string asks to be ignored.
fn is_ignored(info: &str) -> bool {
    info.split(',').any(|part| part.trim() == "ignore")
}

/// Whether the body documents why it is ignored: `// ignore: <reason>`.
fn documents_ignore(body: &[String]) -> bool {
    body.iter()
        .map(|line| line.trim())
        .find(|line| line.starts_with("//"))
        .and_then(|line| line.strip_prefix("// ignore:"))
        .is_some_and(|reason| !reason.trim().is_empty())
}

/// Every file the command vocabulary may come from: CI, scripts, and prose.
fn command_surfaces() -> Vec<PathBuf> {
    let root = root();
    let mut files = Vec::new();
    for directory in [
        root.join(".github/workflows"),
        root.join("scripts"),
        root.join("docs"),
    ] {
        collect(&directory, &mut files);
    }
    for name in ["README.md", "CONTRIBUTING.md"] {
        let path = root.join(name);
        if path.is_file() {
            files.push(path);
        }
    }
    files
}

/// Every text file under `dir`, recursively (the book's shipping chapter
/// itself is skipped: the test judges it, it cannot cite it as evidence).
fn collect(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, found);
        } else if path.file_name().is_some_and(|name| name != "shipping.md") {
            found.push(path);
        }
    }
}

/// The `cargo <subcommand>` heads the repository itself uses.
fn known_cargo_subcommands() -> BTreeSet<String> {
    let mut known = BTreeSet::new();
    for path in command_surfaces() {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for line in text.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            for pair in words.windows(2) {
                let head = pair[0].trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
                if head != "cargo" {
                    continue;
                }
                let sub = pair[1].trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
                if !sub.is_empty() {
                    known.insert(sub.to_string());
                }
            }
        }
    }
    known
}

#[test]
fn m291_the_four_chapters_exist_and_summary_lists_them_in_order() {
    let src = src();
    let summary = read(&src.join("SUMMARY.md"));
    let section = summary
        .split("# Tutorials")
        .nth(1)
        .unwrap_or_else(|| panic!("SUMMARY.md has no Tutorials section"));

    let mut cursor = 0;
    for name in TUTORIALS {
        let target = format!("tutorials/{name}.md");
        assert!(
            src.join(&target).is_file(),
            "the tutorial chapter {target} does not exist"
        );
        let offset = section[cursor..]
            .find(&target)
            .unwrap_or_else(|| panic!("SUMMARY.md does not list {target} after its predecessor"));
        cursor += offset + target.len();
    }
}

#[test]
fn m291_each_chapter_links_a_real_example() {
    let examples = root().join("crates/alacer/examples");
    let marker = "crates/alacer/examples/";
    for name in TUTORIALS {
        let content = tutorial(name);
        let mut referenced = 0;
        for rest in content.split(marker).skip(1) {
            let file: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.')
                .collect();
            if file.is_empty() {
                continue;
            }
            referenced += 1;
            assert!(
                examples.join(&file).is_file(),
                "{name}.md references a missing example: {file}"
            );
        }
        assert!(referenced > 0, "{name}.md links no example");
    }
}

#[test]
fn m291_every_rust_fence_is_compiled_or_ignored_with_a_reason() {
    for name in TUTORIALS {
        let content = tutorial(name);
        let mut compiled = 0;
        for (info, body) in fences(&content) {
            if !is_rust(&info) {
                continue;
            }
            if is_ignored(&info) {
                assert!(
                    documents_ignore(&body),
                    "{name}.md has a rust,ignore fence with no `// ignore: <reason>`"
                );
                assert!(
                    !body.iter().any(|line| line.trim().starts_with("// =>")),
                    "{name}.md asserts output inside an ignored fence"
                );
            } else {
                assert!(
                    body.iter().any(|line| !line.trim().is_empty()),
                    "{name}.md has an empty Rust fence"
                );
                compiled += 1;
            }
        }
        if name != "shipping" {
            assert!(compiled > 0, "{name}.md compiles no Rust fence");
        }
    }
}

#[test]
fn m291_the_progression_is_a_chain() {
    for name in TUTORIALS {
        let content = tutorial(name);
        assert!(content.contains("**Goal:**"), "{name}.md states no goal");
        assert!(content.contains("## Exercise"), "{name}.md has no exercise");
    }
    for name in ["counter", "todo", "dashboard"] {
        assert!(
            tutorial(name).contains("## What happened in the pipeline"),
            "{name}.md does not narrate the pipeline"
        );
    }
    for pair in TUTORIALS.windows(2) {
        let link = format!("]({}.md)", pair[1]);
        assert!(
            tutorial(pair[0]).contains(&link),
            "{}.md does not link forward to {}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn m291_shipping_invents_no_command() {
    let known = known_cargo_subcommands();
    let examples = root().join("crates/alacer/examples");
    let mut checked = 0;
    for (info, body) in fences(&tutorial("shipping")) {
        if is_rust(&info) {
            continue;
        }
        for line in &body {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("cargo ") else {
                continue;
            };
            checked += 1;
            let tokens: Vec<&str> = rest.split_whitespace().collect();
            let sub = tokens
                .first()
                .copied()
                .unwrap_or_else(|| panic!("bare cargo command: {line}"));
            assert!(
                known.contains(sub),
                "shipping shows `cargo {sub}` but the repository never uses it"
            );
            for pair in tokens.windows(2) {
                match pair[0] {
                    "--example" => assert!(
                        examples.join(format!("{}.rs", pair[1])).is_file(),
                        "shipping runs a missing example: {}",
                        pair[1]
                    ),
                    "-p" => assert!(
                        root()
                            .join("crates")
                            .join(pair[1])
                            .join("Cargo.toml")
                            .is_file(),
                        "shipping names a missing package: {}",
                        pair[1]
                    ),
                    _ => {}
                }
            }
        }
    }
    assert!(checked > 0, "the shipping chapter shows no cargo command");
}
