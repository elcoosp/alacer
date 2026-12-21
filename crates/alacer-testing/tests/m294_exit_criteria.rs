#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M294 exit criteria: the cookbook is twenty recipes, in order, each with a
//! compiled Rust fence (or a documented ignore), each linking a real repo
//! path, and none claiming an API the tree does not have.
//!
//! The honesty rule is a deny-list, not a vibe: the names below sound like
//! API but are absent from `alacer::prelude`
//! (`crates/alacer/src/lib.rs`). A recipe may discuss a missing feature in
//! prose, but must never present one of these as callable code.

use std::fs;
use std::path::{Path, PathBuf};

/// The cookbook, in SUMMARY order. The file names are the order.
const RECIPES: [&str; 20] = [
    "01-async-task-into-signal.md",
    "02-native-dialog.md",
    "03-native-menu.md",
    "04-tray.md",
    "05-multi-window.md",
    "06-theming-tokens.md",
    "07-high-contrast.md",
    "08-i18n-message-and-plural.md",
    "09-rtl-text.md",
    "10-virtualized-list.md",
    "11-hot-reload.md",
    "12-packaging.md",
    "13-custom-widget.md",
    "14-form-validation.md",
    "15-toast.md",
    "16-context-menu.md",
    "17-split-pane.md",
    "18-drag-to-reorder.md",
    "19-inspector.md",
    "20-testing-an-app.md",
];

/// Names that sound like API but are not in `alacer::prelude`.
const NOT_IN_PRELUDE: [&str; 7] = [
    "ContextMenu",
    "WindowManager",
    "open_window",
    "spawn_window",
    "SystemTray",
    "FileDialog",
    "NativeMenu",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cookbook() -> PathBuf {
    repo_root().join("docs/book/src/cookbook")
}

fn read(path: &Path) -> String {
    let shown = path.display();
    fs::read_to_string(path).unwrap_or_else(|error| panic!("read {shown}: {error}"))
}

fn expected() -> Vec<String> {
    RECIPES.iter().map(|name| (*name).to_string()).collect()
}

/// Every `(info, body)` pair of a ```` ```rust ```` fence in `text`.
fn rust_fences(text: &str) -> Vec<(String, Vec<String>)> {
    let mut fences = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        let Some(info) = trimmed.strip_prefix("```rust") else {
            continue;
        };
        let info = info.trim().to_string();
        let mut body = Vec::new();
        for body_line in lines.by_ref() {
            if body_line.trim_start().starts_with("```") {
                break;
            }
            body.push(body_line.to_string());
        }
        fences.push((info, body));
    }
    fences
}

/// The chapter text with fenced code blocks removed, so a path inside code is
/// never mistaken for a prose link.
fn prose(text: &str) -> String {
    let mut out = String::new();
    let mut in_fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Repo-relative paths written as `` `crates/...` `` (or docs/scripts/template)
/// in prose. A path with `::` is a Rust item path, not a file.
fn backticked_paths(text: &str) -> Vec<String> {
    const PREFIXES: [&str; 4] = ["crates/", "docs/", "scripts/", "template/"];
    let mut paths = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('`') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('`') else {
            break;
        };
        let token = &after[..close];
        if PREFIXES.iter().any(|prefix| token.starts_with(prefix)) && !token.contains("::") {
            paths.push(token.to_string());
        }
        rest = &after[close + 1..];
    }
    paths
}

/// The cookbook entries SUMMARY lists, in order.
fn summary_entries(summary: &str) -> Vec<String> {
    summary
        .lines()
        .filter_map(|line| {
            let start = line.find("(cookbook/")? + "(cookbook/".len();
            let rest = &line[start..];
            let end = rest.find(')')?;
            Some(rest[..end].to_string())
        })
        .collect()
}

#[test]
fn twenty_recipes_exist() {
    let directory = cookbook();
    let shown = directory.display();
    let mut files: Vec<String> = fs::read_dir(&directory)
        .unwrap_or_else(|error| panic!("read {shown}: {error}"))
        .map(|entry| {
            entry
                .expect("a directory entry")
                .file_name()
                .into_string()
                .expect("a UTF-8 file name")
        })
        .filter(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
        })
        .collect();
    files.sort();
    assert_eq!(files, expected());
}

#[test]
fn summary_lists_every_recipe_in_order() {
    let summary = read(&repo_root().join("docs/book/src/SUMMARY.md"));
    assert_eq!(summary_entries(&summary), expected());
}

#[test]
fn every_recipe_compiles_or_documents_its_ignore() {
    for recipe in RECIPES {
        let text = read(&cookbook().join(recipe));
        let fences = rust_fences(&text);
        assert!(!fences.is_empty(), "{recipe}: has no Rust fence");
        for (info, body) in fences {
            let ignored = info.split(',').any(|part| part.trim() == "ignore");
            if ignored {
                let reason = body
                    .iter()
                    .find(|line| !line.trim().is_empty())
                    .map_or("", |line| line.trim());
                assert!(
                    reason.starts_with("// ignore:"),
                    "{recipe}: an ignored fence must start with `// ignore: <reason>`"
                );
            }
        }
    }
}

#[test]
fn every_recipe_links_an_existing_repo_path() {
    let root = repo_root();
    for recipe in RECIPES {
        let text = read(&cookbook().join(recipe));
        let paths = backticked_paths(&prose(&text));
        assert!(!paths.is_empty(), "{recipe}: links no repo path");
        for path in paths {
            assert!(
                root.join(&path).exists(),
                "{recipe}: links `{path}`, which does not exist"
            );
        }
    }
}

#[test]
fn no_recipe_claims_an_api_the_tree_lacks() {
    for recipe in RECIPES {
        let text = read(&cookbook().join(recipe));
        for name in NOT_IN_PRELUDE {
            assert!(
                !text.contains(name),
                "{recipe}: names `{name}`, which the prelude does not have"
            );
        }
    }
}
