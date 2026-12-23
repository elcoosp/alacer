#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M197 exit-criteria integration tests (§11.5, ADR-0269): the release
//! SBOM and provenance attestation.
//!
//! A release binary with no inventory is an unauditable artifact. The
//! release job generates a `CycloneDX` SBOM per crate and attests the build
//! provenance; the generated files are artifacts (git-ignored), so this
//! suite pins the wiring: the steps, the permissions they need, the
//! artifact path, and the ignore rule.

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the workspace root is reachable from the testing crate")
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn the_release_generates_an_sbom_per_crate() {
    let workflow = read(".github/workflows/release.yml");
    assert!(
        workflow.contains("cargo cyclonedx --format json --all-features"),
        "the release generates the CycloneDX SBOM"
    );
    assert!(
        workflow.contains("dist/") && workflow.contains(".cdx.json"),
        "the SBOM joins the release artifact"
    );
}

#[test]
fn the_build_provenance_is_attested_with_the_permissions_it_needs() {
    let workflow = read(".github/workflows/release.yml");
    assert!(
        workflow.contains("actions/attest-build-provenance@v2"),
        "the build attests its provenance"
    );
    assert!(
        workflow.contains("subject-path: dist/"),
        "the artifact is the subject"
    );
    for permission in ["id-token: write", "attestations: write"] {
        assert!(
            workflow.contains(permission),
            "the attestation declares {permission} (GitHub refuses it otherwise)"
        );
    }
}

#[test]
fn the_generated_sboms_are_not_committed() {
    let ignore = read(".gitignore");
    assert!(
        ignore.contains("*.cdx.json"),
        "the generated SBOMs are artifacts, never committed"
    );
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0269-m197-scope.md");
    assert!(adr.is_file(), "M197's scope ADR is committed");
}
