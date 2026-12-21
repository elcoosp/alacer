#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M275 exit criteria (ADR-0237): project templates.
//!
//! The milestone ships templates and a smoke rule, not a new runtime API, so
//! the suite pins the artifacts:
//!
//! 1. **Every template exists and is generateable.** `templates/{counter,
//!    todo,dashboard}` each carry a `cargo-generate.toml` declaring the
//!    `alacer_path` variable (default `..`), a README, and a
//!    `{{project-name}}` manifest that depends on the local checkout by
//!    path and is its own workspace.
//! 2. **Every template mounts a real app.** Its `main.rs` assembles a
//!    pipeline and mounts a tree (or uses `AppBuilder`'s mount door).
//! 3. **The matrix is ordered by size.** Counter is the smallest, todo is
//!    larger, dashboard is the largest.
//! 4. **No template points at a phantom example.** Every `--example NAME`
//!    or `examples/NAME.rs` reference resolves to a real file.
//! 5. **M274's hot-reload template still ships** untouched at `template/`.
//!
//! No baselines here: every check reads the tree as it stands.

use std::path::{Path, PathBuf};

/// The repository root, from this crate's manifest directory.
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Reads a repository-relative file, naming it on failure.
fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{relative}: {error}"))
}

/// Whether a repository-relative path exists.
fn exists(relative: &str) -> bool {
    repo_root().join(relative).exists()
}

/// The templates and the capability each one is named for.
const TEMPLATES: [(&str, &str); 3] = [
    ("counter", "the smallest app"),
    ("todo", "state plus a list"),
    ("dashboard", "layout, theme tokens and a chart canvas"),
];

/// Every file under a repository-relative directory.
fn files_under(relative: &str) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(&repo_root().join(relative), &mut out);
    out
}

/// The example names a text references, in either `--example NAME` or
/// `examples/NAME.rs` spelling.
fn example_names(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let tokens: Vec<&str> = text.split_whitespace().collect();
    for pair in tokens.windows(2) {
        if pair[0] == "--example" {
            let name = pair[1]
                .trim_matches(|c: char| !c.is_alphanumeric() && c != '_')
                .to_string();
            if !name.is_empty() {
                names.push(name);
            }
        }
    }
    for token in tokens {
        if let Some((_, rest)) = token.split_once("examples/")
            && let Some(end) = rest.find(".rs")
        {
            let name = rest[..end].trim_matches(|c: char| !c.is_alphanumeric() && c != '_');
            if !name.is_empty() {
                names.push(name.to_string());
            }
        }
    }
    names
}

#[test]
fn every_template_exists_and_is_generateable() {
    for (kind, capability) in TEMPLATES {
        for file in [
            "cargo-generate.toml",
            "Cargo.toml",
            "README.md",
            "src/main.rs",
        ] {
            let relative = format!("templates/{kind}/{file}");
            assert!(
                exists(&relative),
                "{kind} ({capability}): missing {relative}"
            );
        }

        let config = read(&format!("templates/{kind}/cargo-generate.toml"));
        assert!(
            config.contains("[template.variables]"),
            "{kind}: the template declares no variables"
        );
        assert!(
            config.contains("alacer_path") && config.contains("default = \"..\""),
            "{kind}: alacer_path must default to the checkout root (`..`)"
        );

        let manifest = read(&format!("templates/{kind}/Cargo.toml"));
        assert!(
            manifest.contains("{{project-name}}"),
            "{kind}: the manifest is not templatized"
        );
        assert!(
            manifest.contains("{{alacer_path}}/crates/alacer"),
            "{kind}: the manifest does not depend on the local checkout by path"
        );
        assert!(
            manifest.contains("[workspace]"),
            "{kind}: the generated app must be its own workspace"
        );
        assert!(
            !manifest.contains("/Users/"),
            "{kind}: the manifest hardcodes a checkout path instead of alacer_path"
        );
    }
}

#[test]
fn every_template_mounts_a_real_app() {
    for (kind, _) in TEMPLATES {
        let main = read(&format!("templates/{kind}/src/main.rs"));
        assert!(
            main.contains("pipeline_default"),
            "{kind}: the template never assembles a pipeline"
        );
        assert!(
            main.contains("mount_root(")
                || main.contains("mount_view(")
                || main.contains("AppBuilder::new("),
            "{kind}: the template never mounts a tree"
        );
    }
}

#[test]
fn the_template_matrix_is_ordered_by_size() {
    let lines = |kind: &str| {
        read(&format!("templates/{kind}/src/main.rs"))
            .lines()
            .count()
    };
    let counter = lines("counter");
    let todo = lines("todo");
    let dashboard = lines("dashboard");
    assert!(
        counter < todo,
        "counter ({counter} lines) should be smaller than todo ({todo})"
    );
    assert!(
        todo < dashboard,
        "todo ({todo} lines) should be smaller than dashboard ({dashboard})"
    );

    let readme = read("templates/README.md");
    for (kind, _) in TEMPLATES {
        assert!(
            readme.contains(kind),
            "templates/README.md does not document the {kind} template"
        );
    }
    assert!(
        readme.contains("alacer_path"),
        "templates/README.md does not document the generate variable"
    );
    assert!(
        readme.contains("cargo check"),
        "templates/README.md does not document the smoke rule"
    );
}

#[test]
fn no_template_references_a_phantom_example() {
    for file in files_under("templates") {
        let text = std::fs::read_to_string(&file).unwrap();
        for name in example_names(&text) {
            let example = format!("crates/alacer/examples/{name}.rs");
            assert!(
                exists(&example),
                "{} references example {name}, but {example} does not exist",
                file.display()
            );
        }
    }
}

#[test]
fn the_example_detector_sees_both_spellings() {
    assert_eq!(example_names("cargo run --example counter"), ["counter"]);
    assert_eq!(
        example_names("see `crates/alacer/examples/todo.rs`"),
        ["todo"]
    );
    assert_eq!(example_names("no example here"), Vec::<String>::new());
}

#[test]
fn the_hot_reload_template_still_ships() {
    // M274's template is a separate app; M275 adds templates/ beside it and
    // never restructures it.
    assert!(exists("template/cargo-generate.toml"));
    assert!(exists("template/Cargo.toml"));
    assert!(exists("template/src/main.rs"));
    assert!(
        read("template/Cargo.toml").contains("hot-reload"),
        "the hot-reload template lost its feature"
    );
}
