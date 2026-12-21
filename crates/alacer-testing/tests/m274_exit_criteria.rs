#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M274 exit criteria (ADR-0211): hot-reload DX.
//!
//! The milestone is documentation, a template and a CI lane, so the suite
//! pins the artifacts rather than a new runtime API:
//!
//! 1. **The template exists and is prewired.** `template/` carries a
//!    `cargo-generate.toml`, a README, a `{{project-name}}` manifest that
//!    enables the `hot-reload` feature, and a main that mounts through
//!    `mount_hot`.
//! 2. **The runbook names the real workflow.** Every `cargo ...` command in
//!    the document's code fences resolves to something the repository
//!    actually ships (an example, a test target, a package, or the
//!    template), and no `dx` command is presented as runnable.
//! 3. **The runbook has the troubleshooting table.**
//!
//! No baselines here: every check reads the tree as it stands.

use std::path::PathBuf;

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

/// The value after a flag (`-p alacer`, `--example hot_reload`), also
/// accepting the `--flag=value` spelling.
fn flag_value<'a>(tokens: &[&'a str], flag: &str) -> Option<&'a str> {
    tokens.windows(2).find_map(|pair| {
        if pair[0] == flag {
            Some(pair[1])
        } else {
            pair[0]
                .strip_prefix(flag)
                .and_then(|rest| rest.strip_prefix('='))
        }
    })
}

/// Every `cargo ...` command inside a markdown code fence, with a leading
/// shell prompt stripped.
fn fenced_cargo_commands(markdown: &str) -> Vec<String> {
    let mut commands = Vec::new();
    let mut in_fence = false;
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence {
            continue;
        }
        let command = trimmed.strip_prefix("$ ").unwrap_or(trimmed);
        if command.starts_with("cargo ") {
            commands.push(command.to_string());
        }
    }
    commands
}

/// Every command inside a markdown code fence (any tool), for the phantom
/// check.
fn fenced_commands(markdown: &str) -> Vec<String> {
    let mut commands = Vec::new();
    let mut in_fence = false;
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence && !trimmed.is_empty() && !trimmed.starts_with('#') {
            commands.push(trimmed.strip_prefix("$ ").unwrap_or(trimmed).to_string());
        }
    }
    commands
}

/// A test target exists in the named package, or in either hot-reload crate
/// when the command names no package.
fn test_target_exists(package: Option<&str>, target: &str) -> bool {
    let file = format!("{target}.rs");
    match package {
        Some(package) => repo_root()
            .join("crates")
            .join(package)
            .join("tests")
            .join(file)
            .is_file(),
        None => ["alacer", "alacer-testing"].iter().any(|package| {
            repo_root()
                .join("crates")
                .join(package)
                .join("tests")
                .join(&file)
                .is_file()
        }),
    }
}

/// Asserts one fenced command is part of the repository's actual surface.
fn assert_real_cargo_command(command: &str) {
    let tokens: Vec<&str> = command.split_whitespace().collect();
    assert_eq!(
        tokens.first(),
        Some(&"cargo"),
        "{command}: not a cargo command"
    );
    let subcommand = tokens[1];
    let package = flag_value(&tokens, "-p").or_else(|| flag_value(&tokens, "--package"));
    match subcommand {
        "generate" => assert!(
            exists("template/cargo-generate.toml"),
            "{command}: no template/cargo-generate.toml to generate from"
        ),
        "run" | "build" | "check" => {
            if let Some(example) = flag_value(&tokens, "--example") {
                assert!(
                    exists(&format!("crates/alacer/examples/{example}.rs")),
                    "{command}: no example {example}"
                );
            } else if let Some(package) = package {
                assert!(
                    exists(&format!("crates/{package}/Cargo.toml")),
                    "{command}: no package {package}"
                );
            }
        }
        "test" => {
            if let Some(target) = flag_value(&tokens, "--test") {
                assert!(
                    test_target_exists(package, target),
                    "{command}: no test target {target}"
                );
            } else if let Some(package) = package {
                assert!(
                    exists(&format!("crates/{package}/Cargo.toml")),
                    "{command}: no package {package}"
                );
            }
        }
        // Workspace-wide checks are always a real surface.
        "fmt" | "clippy" => {}
        other => panic!("{command}: cargo subcommand {other} is not verified by this suite"),
    }
}

/// The runbook's path.
const RUNBOOK: &str = "docs/production/hot-reload.md";

#[test]
fn the_template_ships_with_cargo_generate() {
    assert!(
        exists("template/cargo-generate.toml"),
        "template config missing"
    );
    assert!(exists("template/Cargo.toml"), "template manifest missing");
    assert!(exists("template/README.md"), "template README missing");
    assert!(exists("template/src/main.rs"), "template main missing");

    let config = read("template/cargo-generate.toml");
    assert!(
        config.contains("[template.variables]"),
        "the template declares no variables"
    );
    assert!(
        config.contains("alacer_path"),
        "the template does not declare the alacer_path variable"
    );

    let manifest = read("template/Cargo.toml");
    assert!(
        manifest.contains("{{project-name}}"),
        "the manifest is not templatized"
    );
    assert!(
        manifest.contains("{{alacer_path}}"),
        "the manifest does not reference the local checkout"
    );
    assert!(
        manifest.contains("[workspace]"),
        "the generated app must be its own workspace"
    );
}

#[test]
fn the_template_enables_hot_reload() {
    let manifest = read("template/Cargo.toml");
    let alacer_line = manifest
        .lines()
        .find(|line| line.trim_start().starts_with("alacer ="))
        .expect("the template depends on alacer");
    assert!(
        alacer_line.contains("hot-reload"),
        "the template's alacer dependency does not enable hot-reload: {alacer_line}"
    );
    assert!(
        alacer_line.contains("features"),
        "the template's alacer dependency has no features list: {alacer_line}"
    );

    let main = read("template/src/main.rs");
    assert!(
        main.contains("mount_hot"),
        "the template's view generation is not mounted through mount_hot"
    );
    assert!(
        main.contains("register_patch_handler"),
        "the template never registers the patch handler"
    );
}

#[test]
fn the_runbook_names_the_real_workflow() {
    let runbook = read(RUNBOOK);

    // The supported workflow is cargo, and the document says what is not
    // shipped instead of inventing a dev server.
    assert!(
        runbook.contains("not shipped"),
        "the runbook must state plainly what is not shipped"
    );
    assert!(
        runbook.contains("dx serve"),
        "the runbook should name the dx serve-style watcher it does not ship"
    );

    let commands = fenced_cargo_commands(&runbook);
    assert!(
        !commands.is_empty(),
        "the runbook shows no cargo command in a code fence"
    );
    for command in &commands {
        assert_real_cargo_command(command);
    }

    // The one exact local command the milestone names.
    assert!(
        commands
            .iter()
            .any(|command| command.contains("--example hot_reload")
                && command.contains("hot-reload")),
        "the runbook does not show the hot_reload example under the feature: {commands:?}"
    );

    // No phantom `dx` command is presented as runnable.
    for command in fenced_commands(&runbook) {
        assert!(
            !command.starts_with("dx "),
            "the runbook presents a dx command as runnable: {command}"
        );
    }
}

#[test]
fn the_runbook_has_the_troubleshooting_table() {
    let runbook = read(RUNBOOK);
    let after_heading = runbook
        .split("## Troubleshooting")
        .nth(1)
        .expect("the runbook has a Troubleshooting section");

    let mut lines = after_heading
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('|'));
    let header = lines
        .next()
        .expect("the troubleshooting table has a header");
    assert!(
        header.contains("Symptom") && header.contains("Fix"),
        "the troubleshooting header names symptom and fix: {header}"
    );
    let rows = lines.filter(|line| !line.contains("---")).count();
    assert!(
        rows >= 5,
        "the troubleshooting table has {rows} rows, expected at least 5"
    );
}
