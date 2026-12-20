//! M167 exit-criteria integration tests (§12, ADR-0172): the panic budget.
//!
//! The roadmap's truth ledger put the number plainly: ~1,094
//! `unwrap`/`expect`/`panic!` across crate `src`, inline test modules
//! included, with no ceiling and no ratchet. The audit classifies every
//! library-path site (removed, converted to a typed refusal, or kept
//! behind a reasoned `#[expect]` at a documented seam), the clippy
//! `unwrap_used`/`expect_used`/`panic` lints deny new ones in library
//! code, and `scripts/check_panic_budget.py` is the per-crate ratchet
//! (G18) over `benchmarks/panic-budget.json`.
//!
//! These tests read the committed artifacts the way CI reads them: the
//! budget is parsed from the repo root, every workspace crate must carry
//! a non-negative ceiling, the total must sit below the pre-audit figure
//! the ADR records, and the CI job that runs the checker must exist. A
//! file-reading suite takes no flux lock (none of it drives a pipeline),
//! so it can poison none for its neighbours.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use std::path::{Path, PathBuf};

/// The repo root, from this crate's manifest directory (the m156 pattern).
fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .canonicalize()
        .expect("workspace root resolves")
}

/// The parsed budget document.
fn budget() -> serde_json::Value {
    let path = repo_root().join("benchmarks/panic-budget.json");
    serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(&path).unwrap_or_else(
        |error| panic!("the panic budget is readable ({}): {error}", path.display()),
    ))
    .expect("the panic budget is valid JSON")
}

/// The workspace crate names: every directory under `crates/` with a `src`.
fn workspace_crates() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(repo_root().join("crates"))
        .expect("the crates directory is readable")
        .map(|entry| entry.expect("a readable directory entry").path())
        .filter(|path| path.join("src").is_dir())
        .map(|path| {
            path.file_name()
                .expect("a crate directory has a name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// Reads a workflow, if it exists.
fn workflow(relative: &str) -> Option<String> {
    std::fs::read_to_string(Path::new(&repo_root()).join(relative)).ok()
}

#[test]
fn m167_the_budget_covers_every_workspace_crate_with_a_ceiling() {
    let budget = budget();
    let ceilings = budget["crates"]
        .as_object()
        .expect("the budget carries a crates object");
    let crates = workspace_crates();
    assert!(!crates.is_empty(), "the workspace has crates to budget");
    for name in &crates {
        let ceiling = ceilings
            .get(name)
            .unwrap_or_else(|| panic!("{name} carries a panic ceiling"));
        assert!(
            ceiling.as_u64().is_some(),
            "{name}: the ceiling is a non-negative integer, got {ceiling}"
        );
    }
    assert_eq!(
        ceilings.len(),
        crates.len(),
        "the budget names exactly the workspace crates"
    );
}

#[test]
fn m167_the_total_is_below_the_pre_audit_count() {
    // The roadmap's truth ledger recorded ~1,094 occurrences across crate
    // src, inline test modules included; the ADR keeps that figure as the
    // pre-audit reference, and the budget must sit below it.
    const PRE_AUDIT_TOTAL: u64 = 1094;
    let budget = budget();
    let total = budget["total"]
        .as_u64()
        .expect("the budget carries an integer total");
    assert!(
        total < PRE_AUDIT_TOTAL,
        "the budgeted total {total} is below the pre-audit {PRE_AUDIT_TOTAL}"
    );
    let summed: u64 = budget["crates"]
        .as_object()
        .expect("the budget carries a crates object")
        .values()
        .map(|ceiling| ceiling.as_u64().expect("every ceiling is an integer"))
        .sum();
    assert_eq!(total, summed, "the total is the sum of the ceilings");
}

#[test]
fn m167_the_ci_job_runs_the_checker() {
    // G18 is a CI gate, not a local habit: the workflow that carries it must
    // run the checker. `ci.yml` is the shared workflow; when it does not yet
    // carry the job, the dedicated `panic-budget.yml` is the wired home (the
    // M167 session cannot edit the shared workflow, ADR-0172).
    let carries = |text: &str| text.contains("python3 scripts/check_panic_budget.py");
    let ci = workflow(".github/workflows/ci.yml").expect("the CI workflow is committed");
    if carries(&ci) {
        return;
    }
    let dedicated = workflow(".github/workflows/panic-budget.yml").unwrap_or_else(|| {
        panic!(
            "G18 is wired: neither ci.yml nor panic-budget.yml runs \
             `python3 scripts/check_panic_budget.py`"
        )
    });
    assert!(
        carries(&dedicated),
        "the dedicated workflow runs the checker as a step"
    );
    assert!(
        dedicated.contains("name: panic budget"),
        "the job is named for the gate it carries"
    );
}
