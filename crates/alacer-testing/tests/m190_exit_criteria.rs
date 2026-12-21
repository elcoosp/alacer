#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M190 exit-criteria integration tests (ADR-0215): the semver contract is
//! executable, and the gate really refuses a break.
//!
//! Three promises, checked from the outside:
//!
//! - **the policy covers every break class** — `docs/production/semver.md`
//!   defines B1–B8, the deprecation runway and the pre-1.0 bump rule, so a
//!   review has a class id to cite;
//! - **the baseline covers all twelve crates** — one committed listing per
//!   workspace member, non-empty, so the gate is not silently checking a
//!   subset;
//! - **the checker is a gate** — an identical surface passes, a synthetic
//!   break is refused, and `--accept` is the only way to re-baseline.
//!
//! The checker runs without cargo here: `--from-dir` feeds it a synthetic
//! surface, so this suite is fast and does not touch the real baseline.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const POLICY: &str = "docs/production/semver.md";
const BASELINE_DIR: &str = "docs/production/api";
const CHECKER: &str = "scripts/check_semver.py";

/// The twelve workspace members the baseline must cover.
const CRATES: &[&str] = &[
    "alacer",
    "alacer-core",
    "alacer-macro",
    "alacer-layout",
    "alacer-text",
    "alacer-render",
    "alacer-a11y",
    "alacer-view",
    "alacer-widgets",
    "alacer-platform",
    "alacer-testing",
    "alacer-inspect",
];

/// The documented break classes: every row of the policy's table.
const BREAK_CLASSES: &[&str] = &["B1", "B2", "B3", "B4", "B5", "B6", "B7", "B8"];

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root resolves from the testing crate")
}

fn read_workspace_file(relative: &str) -> String {
    let path = workspace_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} is readable: {error}", path.display()))
}

/// A fresh scratch directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("m190-semver-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("the scratch directory is created");
    dir
}

/// Run the checker over synthetic surfaces; `extra` carries flags.
fn run_checker(baseline: &Path, surface: &Path, extra: &[&str]) -> Output {
    Command::new("python3")
        .arg(workspace_root().join(CHECKER))
        .arg("--baseline-dir")
        .arg(baseline)
        .arg("--from-dir")
        .arg(surface)
        .arg("--crates")
        .arg("demo")
        .args(extra)
        .current_dir(workspace_root())
        .output()
        .expect("python3 is available (the DAG and claim checks already require it)")
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("the path has a parent"))
        .expect("the parent directory is created");
    fs::write(path, text).expect("the file is written");
}

// ---------------------------------------------------------------------------
// The policy (semver.md)
// ---------------------------------------------------------------------------

#[test]
fn the_policy_defines_every_break_class() {
    let policy = read_workspace_file(POLICY);
    for class in BREAK_CLASSES {
        assert!(
            policy.contains(&format!("| **{class}** |")),
            "{POLICY} must define break class {class} in its table"
        );
    }
    for topic in ["Pre-1.0", "Deprecation runway", "Accepting a new baseline"] {
        assert!(
            policy.contains(topic),
            "{POLICY} must have a `{topic}` section"
        );
    }
    assert!(
        policy.contains("at least one minor release") || policy.contains("at least one minor"),
        "{POLICY} must state the >= 1 minor deprecation runway"
    );
    assert!(
        policy.contains("#[deprecated"),
        "{POLICY} must require #[deprecated] for the runway"
    );
}

// ---------------------------------------------------------------------------
// The baseline
// ---------------------------------------------------------------------------

#[test]
fn the_baseline_covers_all_twelve_crates() {
    let dir = workspace_root().join(BASELINE_DIR);
    let mut found: Vec<String> = Vec::new();
    for entry in fs::read_dir(&dir).expect("the baseline directory is readable") {
        let path = entry.expect("a directory entry").path();
        if path.extension().is_some_and(|ext| ext == "txt") {
            let name = path
                .file_stem()
                .expect("a baseline file has a stem")
                .to_string_lossy()
                .into_owned();
            let listing = fs::read_to_string(&path).expect("a baseline listing is readable");
            assert!(
                !listing.trim().is_empty(),
                "{} is not empty",
                path.display()
            );
            found.push(name);
        }
    }
    found.sort();
    let mut expected: Vec<String> = CRATES.iter().map(|c| (*c).to_owned()).collect();
    expected.sort();
    assert_eq!(found, expected, "one baseline listing per workspace crate");
}

// ---------------------------------------------------------------------------
// The checker
// ---------------------------------------------------------------------------

const SURFACE: &str = "\
pub fn demo::Widget::width(&self) -> u32
pub enum demo::Color
pub enum demo::Color::Red
pub enum demo::Color::Blue
";

#[test]
fn the_checker_accepts_an_identical_surface() {
    let dir = scratch("identical");
    write(&dir.join("baseline/demo.txt"), SURFACE);
    write(&dir.join("surface/demo.txt"), SURFACE);
    let output = run_checker(&dir.join("baseline"), &dir.join("surface"), &[]);
    assert!(
        output.status.success(),
        "an identical surface passes:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_checker_refuses_a_synthetic_break() {
    let dir = scratch("break");
    write(&dir.join("baseline/demo.txt"), SURFACE);
    write(
        &dir.join("surface/demo.txt"),
        "pub enum demo::Color\npub enum demo::Color::Red\n",
    );
    let output = run_checker(&dir.join("baseline"), &dir.join("surface"), &[]);
    assert!(
        !output.status.success(),
        "a removed item fails the gate: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("BREAK") && stderr.contains("demo::Color::Blue"),
        "the failure names the removed item, got: {stderr}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn accept_is_the_only_way_to_rebaseline() {
    let dir = scratch("accept");
    write(&dir.join("baseline/demo.txt"), SURFACE);
    let changed = "pub fn demo::Widget::width(&self) -> u64\n";
    write(&dir.join("surface/demo.txt"), changed);
    assert!(
        !run_checker(&dir.join("baseline"), &dir.join("surface"), &[])
            .status
            .success()
    );
    let accepted = run_checker(&dir.join("baseline"), &dir.join("surface"), &["--accept"]);
    assert!(
        accepted.status.success(),
        "--accept re-baselines: {}",
        String::from_utf8_lossy(&accepted.stderr)
    );
    let baseline = fs::read_to_string(dir.join("baseline/demo.txt")).expect("the baseline is read");
    assert_eq!(baseline, changed, "--accept wrote the current surface");
    assert!(
        run_checker(&dir.join("baseline"), &dir.join("surface"), &[])
            .status
            .success(),
        "the re-accepted surface now passes"
    );
    let _ = fs::remove_dir_all(&dir);
}
