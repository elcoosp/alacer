#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M255 exit-criteria integration tests (§5, ADR-0227): 100k-node stress.
//!
//! The milestone's tree is exact and documented ([`alacer_testing::stress`]):
//! a root column over 271 fixed-size sections of 368 label leaves, 100,000
//! live nodes. This suite is the gate:
//!
//! - the 100k tree mounts through the headless harness (the real pipeline)
//!   and the pre-order walk visits exactly 100k nodes;
//! - W1 at 100k is measured (incremental relayout vs full rebuild) and the
//!   ratio is recorded with the host fingerprint; incremental is not slower
//!   than rebuild (ratio ≥ 1);
//! - the degradation ladder's rungs land in the inspector's frame journal at
//!   100k, in the ladder's documented order;
//! - the corpus budget rows exist: the 100k W1 ratio budget and the three
//!   stress bench cases, each published and regression-gated.
//!
//! Absolute numbers are host-scoped: the report prints them beside the
//! fingerprint, and ADR-0227 records them as this host's, never the rig's.

use alacer_core::passes::DegradationStep;
use alacer_testing::TestHarness;
use alacer_testing::stress::{self, STRESS_NODES};

/// The 100k tree mounts through the real pipeline; the walk is exact.
#[test]
fn m255_the_100k_tree_mounts_and_the_walk_visits_every_node() {
    let mut harness = TestHarness::new(800.0, 600.0);
    let root = stress::mount_tree(&mut harness);
    let report = harness.tick();
    assert!(
        report.layout_ran,
        "the first frame lays the mounted tree out"
    );
    let mut walked = 0_usize;
    harness
        .pipeline()
        .arena()
        .for_each_pre_order(&mut |_, _| walked += 1);
    assert_eq!(
        walked, STRESS_NODES,
        "the mounted tree is exactly 100k nodes"
    );
    assert_eq!(STRESS_NODES, 100_000, "the milestone's count is 100k");
    assert!(
        harness.bounds(root).width() > 0.0,
        "the root resolved a real box"
    );
}

/// W1 at 100k: the measured pair, the ratio recorded with its host, and the
/// ratio is at least 1 (incremental is not slower than rebuild).
#[test]
fn m255_w1_at_100k_is_recorded_and_not_slower_than_rebuild() {
    let report = stress::run();
    println!("{report}");
    assert_eq!(report.nodes, 100_000, "the workload is exactly 100k nodes");
    assert!(
        !report.host.fingerprint.is_empty() && report.host.fingerprint.len() == 16,
        "the host fingerprint is recorded: {}",
        report.host.fingerprint
    );
    assert!(
        report.w1_ratio >= 1.0,
        "W1 at 100k: incremental {:?} must not be slower than full {:?} (ratio {:.2}×)",
        report.layout_incremental,
        report.layout_full,
        report.w1_ratio
    );
    assert!(
        report.layout_full > std::time::Duration::ZERO,
        "the full relayout was really measured"
    );
    assert!(
        report.arena_walk > std::time::Duration::ZERO,
        "the walk was really measured"
    );
}

/// The ladder's rungs are observable in the frame journal at 100k, in the
/// ladder's documented order: input, paint, a11y, then a clean frame.
#[test]
fn m255_the_ladder_rungs_are_in_the_journal_at_100k() {
    let phases = stress::ladder_rungs_at_100k();
    assert_eq!(
        phases,
        vec![
            DegradationStep::DropInput,
            DegradationStep::ForceFullPaint,
            DegradationStep::SkipA11y,
            DegradationStep::None,
        ],
        "each rung fired in ladder order and the journal recorded it"
    );
}

/// The corpus rows exist: the 100k W1 budget and the three stress cases,
/// each published in the baseline and gated by a same-host regression.
#[test]
fn m255_the_budget_rows_exist() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../");
    let contracts: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("benchmarks/contracts.json")).expect("contracts"),
    )
    .expect("contracts parse");
    let baselines: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("benchmarks/baselines/baselines.json"))
            .expect("baselines"),
    )
    .expect("baselines parse");

    let budget = contracts["budgets"]
        .as_array()
        .expect("budgets")
        .iter()
        .find(|row| row["id"] == "w1_100k_incremental_speedup")
        .expect("the 100k W1 budget row exists");
    assert_eq!(budget["numerator"], "stress/layout_full_100k");
    assert_eq!(budget["denominator"], "stress/layout_incremental_100k");
    assert_eq!(budget["op"], ">=");
    assert_eq!(budget["budget"], 1.0);

    for id in [
        "stress/arena_walk_100k",
        "stress/layout_full_100k",
        "stress/layout_incremental_100k",
    ] {
        assert!(
            baselines["benches"].get(id).is_some(),
            "{id} is published in the baseline"
        );
        assert!(
            contracts["regressions"]
                .as_array()
                .expect("regressions")
                .iter()
                .any(|gate| gate["baseline"] == id),
            "{id} has a regression gate"
        );
    }
}
