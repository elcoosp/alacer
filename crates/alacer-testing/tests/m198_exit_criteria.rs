#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M198 exit-criteria integration tests (§11.5, ADR-0263): the audit gate.
//!
//! `cargo-vet` answers the question the other gates cannot: has anyone we
//! trust reviewed this crate? The store is `supply-chain/`; the trusted
//! imports are Mozilla, Google and the Bytecode Alliance; everything not
//! yet covered is an exemption - reviewed debt that may only shrink. This
//! suite pins the store's shape, the policy document and the debt bound.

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
fn the_store_names_the_three_trusted_imports() {
    let config = read("supply-chain/config.toml");
    for import in [
        "[imports.mozilla]",
        "[imports.google]",
        "[imports.bytecodealliance]",
    ] {
        assert!(config.contains(import), "the store imports {import}");
    }
    assert!(
        config.contains("version = \"0.10\""),
        "the store declares its format version"
    );
    assert!(
        repo_root().join("supply-chain/audits.toml").is_file(),
        "the audits file exists"
    );
    assert!(
        repo_root().join("supply-chain/imports.lock").is_file(),
        "the fetched imports are locked (a reproducible vet)"
    );
}

#[test]
fn the_exemption_debt_is_bounded_and_recorded() {
    // The count at the M198 cut: 465 exemptions after pruning the imports'
    // coverage. It may only shrink - a dependency bump that adds one is a
    // review, not an accident.
    let config = read("supply-chain/config.toml");
    let exemptions = config.matches("[[exemptions.").count();
    assert!(
        exemptions <= 465,
        "exemptions grew to {exemptions} (the bound is 465): certify the crate or justify it"
    );
    assert!(exemptions > 0, "the store records its debt honestly");
}

#[test]
fn the_policy_document_states_the_workflow() {
    let doc = read("docs/production/supply-chain.md");
    for fragment in [
        "safe-to-deploy",
        "cargo vet certify",
        "cargo vet inspect",
        "cargo vet prune",
        "exemption",
        "cargo vet --locked",
    ] {
        assert!(doc.contains(fragment), "the policy names {fragment}");
    }
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0263-m198-scope.md");
    assert!(adr.is_file(), "M198's scope ADR is committed");
}
