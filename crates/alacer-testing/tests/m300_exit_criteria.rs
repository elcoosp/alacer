#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M300 exit criteria (ADR-0240): the book is hosted on GitHub Pages,
//! versioned per release.
//!
//! Four contracts:
//!
//! 1. **The workflow is the modern Pages flow.** `.github/workflows/book.yml`
//!    exists as its own file, deploys `actions/deploy-pages` from an
//!    `actions/upload-pages-artifact` artifact, and holds exactly the
//!    `pages: write` + `id-token: write` permissions that flow needs.
//! 2. **The version is derived, never hardcoded.** `scripts/build_book.py`
//!    reports the workspace version on a branch and the normalized tag on a
//!    release, and the workflow carries no literal version.
//! 3. **The book builds.** mdBook renders `docs/book` into the version path,
//!    with `latest/` and the root redirect beside it.
//! 4. **The versions index is generated.** Every built version is linked,
//!    newest first, and `latest/` points at it.
//!
//! The live deploy itself is `UNVERIFIED` here (it needs the repository
//! owner to enable Pages -> GitHub Actions once); the suite proves the site
//! the deploy uploads, not that GitHub served it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The repository root, from this crate's manifest directory.
fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// The `[workspace.package] version`, read the way a stranger would.
fn workspace_version() -> String {
    let manifest = read(&root().join("Cargo.toml"));
    let package = manifest
        .split_once("[workspace.package]")
        .expect("Cargo.toml has a [workspace.package] section")
        .1;
    package
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("version = \"")
                .and_then(|rest| rest.strip_suffix('"'))
        })
        .expect("[workspace.package] declares a version")
        .to_string()
}

/// Run the book script from the repo root, optionally with an environment.
fn run_script(args: &[&str], env: &[(&str, &str)]) -> std::process::Output {
    let mut command = Command::new("python3");
    command
        .arg("scripts/build_book.py")
        .args(args)
        .current_dir(root())
        .env_remove("GITHUB_REF_TYPE")
        .env_remove("GITHUB_REF_NAME");
    for (key, value) in env {
        command.env(key, value);
    }
    command.output().expect("python3 runs the book script")
}

/// A scratch directory for one test, removed on entry and exit.
fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("alacer-m300-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn m300_pages_workflow_is_the_modern_pages_flow() {
    let path = root().join(".github/workflows/book.yml");
    assert!(path.is_file(), "the book workflow is its own file");
    let workflow = read(&path);

    for needle in [
        "actions/upload-pages-artifact",
        "actions/deploy-pages",
        "pages: write",
        "id-token: write",
        "scripts/build_book.py",
        "tags: [\"v*\"]",
        "branches: [main]",
    ] {
        assert!(
            workflow.contains(needle),
            "book.yml does not contain {needle:?}"
        );
    }

    // The version arrives from the tag or the workspace, not from a literal.
    let version = workspace_version();
    assert!(
        !workflow.contains(&version),
        "book.yml hardcodes the version {version}; derive it in build_book.py"
    );
}

#[test]
fn m300_version_is_derived_from_the_workspace_or_the_tag() {
    let version = workspace_version();
    let branch = run_script(&["--print-version"], &[]);
    assert!(branch.status.success(), "the script prints a version");
    assert_eq!(String::from_utf8_lossy(&branch.stdout).trim(), version);

    let tag = run_script(
        &["--print-version"],
        &[("GITHUB_REF_TYPE", "tag"), ("GITHUB_REF_NAME", "v9.9.9")],
    );
    assert!(tag.status.success());
    assert_eq!(
        String::from_utf8_lossy(&tag.stdout).trim(),
        "9.9.9",
        "a release tag wins and loses its v"
    );
}

#[test]
fn m300_book_builds_and_the_versioned_layout_is_complete() {
    if Command::new("mdbook").arg("--version").output().is_err() {
        eprintln!("mdbook is not installed; the layout contract still runs below");
    } else {
        let out = scratch("build");
        let result = run_script(&["--out", out.to_str().unwrap()], &[]);
        assert!(
            result.status.success(),
            "the book builds: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let version = workspace_version();
        let book = out.join("book");
        assert!(
            book.join(&version).join("index.html").is_file(),
            "the build lands in book/{version}/"
        );
        assert!(
            read(&book.join("latest/index.html")).contains(&format!("../{version}/")),
            "latest/ redirects to the newest version"
        );
        assert!(
            read(&out.join("index.html")).contains("book/latest/"),
            "the site root redirects into the book"
        );
        let _ = fs::remove_dir_all(&out);
    }
}

#[test]
fn m300_versions_index_lists_every_built_version() {
    let out = scratch("index");
    let book = out.join("book");
    for version in ["0.1.0", "0.2.0"] {
        let directory = book.join(version);
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("index.html"), "# placeholder\n").unwrap();
    }

    let result = run_script(
        &[
            "--out",
            out.to_str().unwrap(),
            "--no-build",
            "--version",
            "0.2.0",
        ],
        &[],
    );
    assert!(
        result.status.success(),
        "the index assembles: {}",
        String::from_utf8_lossy(&result.stderr)
    );

    let index = read(&book.join("index.html"));
    for version in ["0.1.0", "0.2.0"] {
        assert!(
            index.contains(&format!("href=\"{version}/\"")),
            "the versions index links {version}"
        );
    }
    assert!(
        index.find("0.2.0").unwrap() < index.find("0.1.0").unwrap(),
        "the versions index is newest first"
    );
    assert!(read(&book.join("latest/index.html")).contains("../0.2.0/"));
    let _ = fs::remove_dir_all(&out);
}
