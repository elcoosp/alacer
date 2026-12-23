#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M194 exit-criteria integration tests (§11.5, ADR-0268): the publish
//! pipeline.
//!
//! Two halves: the release workflow carries a dispatch-gated registry cut
//! that loops over the DAG order, and the order itself is a real topological
//! sort of the workspace's runtime edges (every crate comes after its
//! dependencies). A publish loop over the wrong order fails on the first
//! dependent crate, so the order is the contract.

use std::collections::BTreeSet;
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
fn the_release_workflow_has_a_dispatch_gated_publish_job() {
    let workflow = read(".github/workflows/release.yml");
    let job = workflow
        .split("\n  publish:\n")
        .nth(1)
        .expect("release.yml declares the publish job");
    assert!(
        workflow.contains("workflow_dispatch"),
        "the cut is dispatchable"
    );
    assert!(
        workflow.contains("publish:") && workflow.contains("default: false"),
        "the registry step is opt-in (dry run by default)"
    );
    assert!(
        workflow.contains("check_publish.py --dry-run"),
        "the packaging pre-flight always runs"
    );
    assert!(
        job.contains("check_publish.py --order"),
        "the loop follows the computed DAG order"
    );
    assert!(
        job.contains("cargo publish -p \"$crate\""),
        "the loop publishes crate by crate"
    );
    assert!(
        job.contains("CARGO_REGISTRY_TOKEN"),
        "the token is the registry credential"
    );
    assert!(
        job.contains("if: ${{ inputs.publish }}"),
        "publishing only happens on the explicit dispatch"
    );
}

#[test]
fn the_publish_order_is_topological() {
    // The scripts need tomllib (3.11+); the newest available python runs them.
    let output = std::process::Command::new("sh")
        .args([
            "-c",
            "py=$(command -v python3.13 || command -v python3.12 || command -v python3.11 || command -v python3); exec \"$py\" scripts/check_publish.py --order",
        ])
        .current_dir(repo_root())
        .output()
        .expect("the order printer runs");
    assert!(
        output.status.success(),
        "check_publish.py --order failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let order: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(order.len(), 12, "all twelve crates are in the order");

    // Every path dependency comes earlier.
    for (position, crate_name) in order.iter().enumerate() {
        let manifest = read(&format!("crates/{crate_name}/Cargo.toml"));
        let mut deps: BTreeSet<String> = BTreeSet::new();
        let mut section = "";
        for line in manifest.lines() {
            if line.starts_with('[') {
                section = line.trim();
                continue;
            }
            // Dev edges do not gate publishing (the harness rides a dev-cycle).
            if section != "[dependencies]" {
                continue;
            }
            if let Some(rest) = line.trim().strip_prefix("alacer")
                && rest.contains(".workspace = true")
            {
                let name = line.trim().split('.').next().unwrap_or_default();
                deps.insert(name.to_string());
            }
        }
        for dep in deps {
            let dep_position = order
                .iter()
                .position(|c| *c == dep)
                .unwrap_or_else(|| panic!("{dep} is in the order"));
            assert!(
                dep_position < position,
                "{crate_name} (position {position}) publishes after its dependency {dep} ({dep_position})"
            );
        }
    }
}

#[test]
fn the_scope_adr_exists() {
    let adr = repo_root().join("docs/adr/ADR-0268-m194-scope.md");
    assert!(adr.is_file(), "M194's scope ADR is committed");
}
