#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M199 exit criteria (ADR-0254): the security policy and the private route.
//!
//! - `SECURITY.md` exists and has the three required sections: the
//!   disclosure policy, the GitHub Security Advisories route, and the
//!   supported-versions table;
//! - the versions table names the workspace version (read from
//!   `Cargo.toml`), so a version bump without a policy review fails here;
//! - the scope names every workspace member, so a new crate cannot ship
//!   outside the policy;
//! - `.github/ISSUE_TEMPLATE/config.yml` links the private advisory URL and
//!   the bug-report template warns against filing security issues publicly;
//! - the README's Learn more list links `SECURITY.md`.
//!
//! The GitHub repository setting that actually enables private advisories
//! is the owner's (`[H]` in the ADR): this suite checks the files, not the
//! setting.

use std::fs;
use std::path::{Path, PathBuf};

/// The private advisory form the policy and the templates must point at.
const ADVISORY_URL: &str = "https://github.com/elcoosp/alacer/security/advisories/new";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The `[workspace.package]` version, e.g. `0.17.0`.
fn workspace_version() -> String {
    let manifest = read("Cargo.toml");
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[workspace.package]";
        } else if in_package && let Some(value) = line.strip_prefix("version = ") {
            return value.trim_matches('"').to_owned();
        }
    }
    panic!("[workspace.package] declares a version");
}

/// Every workspace member path, e.g. `crates/alacer-core`.
fn workspace_members() -> Vec<String> {
    let manifest = read("Cargo.toml");
    let start = manifest
        .find("members = [")
        .expect("the workspace declares its members");
    let block = &manifest[start..];
    let end = block.find(']').expect("the members list is closed");
    block[..end]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

// ----------------------------------------------------------------------
// 1. The policy exists with the three required sections.
// ----------------------------------------------------------------------

#[test]
fn the_security_policy_exists_with_the_three_required_sections() {
    let policy = read("SECURITY.md");

    // The disclosure policy, the advisories route, the versions table.
    for heading in [
        "## Reporting a vulnerability",
        "## GitHub Security Advisories",
        "## Supported versions",
    ] {
        assert!(
            policy.contains(heading),
            "SECURITY.md has the section `{heading}`"
        );
    }

    // The disclosure policy is private-first and says where the report goes.
    assert!(
        policy.to_lowercase().contains("privately first"),
        "the policy asks for a private report first"
    );
    assert!(
        policy.contains(ADVISORY_URL),
        "the policy names the private advisory URL"
    );
    assert!(
        policy.contains("Do not open a public issue"),
        "the policy forbids a public report"
    );

    // What a report carries and what the reporter can expect back.
    for fact in [
        "What to include",
        "What to expect",
        "reproduction",
        "trust boundary",
        "90 days",
    ] {
        assert!(policy.contains(fact), "the policy documents `{fact}`");
    }
}

// ----------------------------------------------------------------------
// 2. The versions table names the workspace version.
// ----------------------------------------------------------------------

#[test]
fn the_supported_versions_table_names_the_workspace_version() {
    let version = workspace_version();
    let line: Vec<&str> = version.split('.').collect();
    assert_eq!(line.len(), 3, "the version is MAJOR.MINOR.PATCH: {version}");
    let minor_line = format!("{}.{}", line[0], line[1]);

    let policy = read("SECURITY.md");
    assert!(
        policy.contains(&format!("| `{minor_line}.x`")),
        "the table has a row for the current minor line `{minor_line}.x` (workspace {version})"
    );
    assert!(
        policy.contains(&version),
        "the policy names the exact workspace version `{version}`"
    );
    assert!(
        policy.to_lowercase().contains("best effort"),
        "older lines are labelled best effort"
    );
}

// ----------------------------------------------------------------------
// 3. The scope names every workspace crate and the inspector exposure.
// ----------------------------------------------------------------------

#[test]
fn the_scope_names_every_workspace_crate() {
    let policy = read("SECURITY.md");
    let members = workspace_members();
    assert_eq!(members.len(), 12, "the workspace has twelve crates");

    for member in &members {
        let name = member.rsplit('/').next().expect("a member path has a name");
        assert!(
            policy.contains(&format!("`{name}`")),
            "the scope names the crate `{name}`"
        );
    }

    // The inspector's local exposure is the non-crate scope, named with its
    // loopback default.
    assert!(
        policy.contains("127.0.0.1"),
        "the scope states the inspector's loopback binding"
    );
}

// ----------------------------------------------------------------------
// 4. The issue templates point at the private advisory URL.
// ----------------------------------------------------------------------

#[test]
fn the_issue_templates_point_at_the_private_advisory_url() {
    let config = read(".github/ISSUE_TEMPLATE/config.yml");
    assert!(
        config.contains("contact_links:"),
        "the config uses GitHub's contact links"
    );
    assert!(
        config.contains(ADVISORY_URL),
        "the config links the private advisory form"
    );

    let bug = read(".github/ISSUE_TEMPLATE/bug_report.md");
    assert!(
        bug.contains("Do not file security issues publicly"),
        "the bug template warns against a public security report"
    );
    assert!(
        bug.contains(ADVISORY_URL),
        "the bug template points at the private route"
    );
}

// ----------------------------------------------------------------------
// 5. The README links the policy.
// ----------------------------------------------------------------------

#[test]
fn the_readme_learn_more_links_the_security_policy() {
    let readme = read("README.md");
    let start = readme
        .find("## Learn more")
        .expect("the README has a Learn more section");
    let list = &readme[start..];
    let end = list.find("\n## ").unwrap_or(list.len());

    assert!(
        list[..end].contains("(SECURITY.md)"),
        "the Learn more list links SECURITY.md"
    );
}
