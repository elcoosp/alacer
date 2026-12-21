#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M165 exit-criteria integration tests (§13.5, ADR-0168): budget truth.
//!
//! §13.5 publishes the budgets a user feels before the first pixel: cold
//! build < 60 s, incremental rebuild < 1 s, stripped binary < 10 MB, idle
//! RSS < 40 MB, the example gallery's line anchors. Through M164 they were
//! prose: `benchmarks/contracts.json` carries W1-W5 ratio gates and no
//! build, binary, RSS or startup budget, so nothing in CI could say whether
//! a change spent one. M165 lands the ledger (`benchmarks/budgets.json`)
//! and its checker (`scripts/check_budgets.py`, G23): one row per §13.5
//! budget, each either measured with its value, host fingerprint and the
//! command that produced it, or honestly labelled unmeasured with the
//! reason.
//!
//! The ledger is data, so this suite is the ledger's own schema test: it
//! parses the committed JSON from the workspace root and pins every rule
//! the checker enforces and the honesty rules beside it - every §13.5 id
//! exactly once, the canonical unit per id, measured rows carrying
//! evidence, unmeasured rows carrying a reason, values sane in their unit,
//! and the targets still the architecture's numbers. The host scope is the
//! suite's own assertion: absolute numbers belong to the host that
//! measured them, and an over-target row must say why in its detail rather
//! than pretend the target moved.

use serde_json::Value;
use std::path::PathBuf;

/// The §13.5 (+ G23) budget set with its canonical unit, in architecture
/// order: the four build/binary/RSS budgets, startup, the gallery anchors,
/// and W4.
const BUDGETS: [(&str, &str); 8] = [
    ("cold_build_counter", "s"),
    ("incremental_rebuild", "s"),
    ("stripped_binary_size", "MB"),
    ("idle_rss", "MB"),
    ("startup_to_first_frame", "ms"),
    ("example_gallery_counter_loc", "lines"),
    ("example_gallery_todo_loc", "lines"),
    ("w4_input_to_paint_p99", "ms"),
];

/// The units the ledger may spell, and the ceiling past which a value is
/// not a measurement but a typo (one day of seconds, a million megabytes,
/// a million lines, a day of milliseconds).
fn ceiling(unit: &str) -> f64 {
    match unit {
        "s" => 86_400.0,
        "ms" => 86_400_000.0,
        "MB" | "lines" => 1_000_000.0,
        other => panic!("unknown unit {other}"),
    }
}

/// The committed ledger, parsed from the workspace root.
fn ledger() -> Value {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .canonicalize()
        .expect("workspace root resolves");
    let text = std::fs::read_to_string(root.join("benchmarks/budgets.json"))
        .expect("the budget ledger is readable");
    serde_json::from_str(&text).expect("the budget ledger is valid JSON")
}

/// The ledger's rows.
fn rows(ledger: &Value) -> &Vec<Value> {
    ledger["budgets"]
        .as_array()
        .expect("the ledger carries a budgets array")
}

/// The 16-hex sha256-truncated fingerprint `scripts/collect_rig.py` mints.
fn is_fingerprint(text: &str) -> bool {
    text.len() == 16
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// Every row with this id (the exactly-once rule counts them).
fn rows_with<'a>(rows: &'a [Value], id: &str) -> Vec<&'a Value> {
    rows.iter()
        .filter(|row| row["id"].as_str() == Some(id))
        .collect()
}

#[test]
fn m165_the_ledger_declares_its_host_and_schema() {
    let ledger = ledger();
    assert_eq!(ledger["schema"].as_u64(), Some(1), "schema is 1");
    assert!(
        ledger["description"]
            .as_str()
            .is_some_and(|d| !d.is_empty()),
        "the ledger describes itself"
    );
    let generated_at = ledger["generated_at"]
        .as_str()
        .expect("a generated_at stamp");
    assert!(
        generated_at.contains('T') && generated_at.ends_with('Z'),
        "generated_at is a UTC RFC3339 stamp, got {generated_at}"
    );
    let host = &ledger["host"];
    for field in ["os", "arch", "cpu_model", "cpu_count", "fingerprint"] {
        assert!(
            host[field].as_str().is_some_and(|v| !v.is_empty()),
            "host.{field} is declared"
        );
    }
    let fingerprint = host["fingerprint"].as_str().expect("a fingerprint");
    assert!(
        is_fingerprint(fingerprint),
        "host fingerprint is 16-hex: {fingerprint}"
    );
    assert!(
        host["declared_rig"].as_str().is_some_and(|r| !r.is_empty()),
        "the host says which declared rig it is not (or is)"
    );
}

#[test]
fn m165_every_section_13_5_budget_appears_exactly_once() {
    let ledger = ledger();
    for (id, _) in BUDGETS {
        let found = rows_with(rows(&ledger), id);
        assert_eq!(found.len(), 1, "§13.5 budget {id} appears exactly once");
    }
    assert_eq!(
        rows(&ledger).len(),
        BUDGETS.len(),
        "the ledger has one row per §13.5 budget and no stray rows"
    );
}

#[test]
fn m165_every_row_is_measured_with_evidence_or_labelled() {
    let ledger = ledger();
    let host = ledger["host"]["fingerprint"]
        .as_str()
        .expect("a host fingerprint");
    for row in rows(&ledger) {
        let id = row["id"].as_str().expect("every row has an id");
        assert!(
            BUDGETS.iter().any(|(known, _)| *known == id),
            "row {id} is in the §13.5 set"
        );
        assert_eq!(
            row["host"].as_str(),
            Some(host),
            "row {id} names its measuring host"
        );
        let status = row["status"].as_str().expect("every row has a status");
        assert!(
            status == "measured" || status == "unmeasured",
            "row {id} has a known status, got {status}"
        );
        assert!(
            row["cite"].as_str().is_some_and(|c| !c.is_empty()),
            "row {id} cites the architecture section it enforces"
        );
        let target = &row["target"];
        assert!(
            target.is_null() || target.as_f64().is_some_and(|t| t > 0.0),
            "row {id} has a positive target or none, got {target}"
        );
        if status == "measured" {
            assert!(
                row["value"].as_f64().is_some_and(|v| v > 0.0),
                "measured row {id} carries its value"
            );
            assert!(
                row["command"]
                    .as_str()
                    .is_some_and(|c| !c.trim().is_empty()),
                "measured row {id} carries the command that produced it"
            );
            assert!(
                row["reason"].is_null(),
                "measured row {id} carries no reason"
            );
            if let Some(target) = target.as_f64() {
                let value = row["value"].as_f64().expect("a measured value");
                if value > target {
                    assert!(
                        row["detail"].as_str().is_some_and(|d| !d.is_empty()),
                        "over-target row {id} explains the host scope in its detail"
                    );
                }
            }
        } else {
            assert!(
                row["value"].is_null(),
                "unmeasured row {id} claims no value"
            );
            assert!(
                row["reason"].as_str().is_some_and(|r| !r.trim().is_empty()),
                "unmeasured row {id} carries the reason it could not be measured"
            );
        }
    }
}

#[test]
fn m165_units_and_values_are_sane() {
    let ledger = ledger();
    for (id, unit) in BUDGETS {
        let row = rows_with(rows(&ledger), id)[0];
        assert_eq!(row["unit"].as_str(), Some(unit), "row {id} is in {unit}");
        let value = row["value"].as_f64();
        if let Some(value) = value {
            assert!(value.is_finite(), "row {id} is finite");
            assert!(
                value < ceiling(unit),
                "row {id} is sane in {unit}, got {value}"
            );
            if unit == "lines" {
                assert_eq!(value.fract(), 0.0, "row {id} counts whole lines");
            }
        }
        assert!(
            row["enforcement"].as_str() == Some("hard")
                || row["enforcement"].as_str() == Some("anchor"),
            "row {id} declares how its target binds"
        );
    }
}

#[test]
fn m165_the_targets_pin_the_architecture_numbers() {
    let ledger = ledger();
    let target = |id: &str| rows_with(rows(&ledger), id)[0]["target"].as_f64();
    // §13.5's own numbers: the build, binary and RSS budgets and the two
    // gallery anchors.
    assert_eq!(
        target("cold_build_counter"),
        Some(60.0),
        "cold build < 60 s"
    );
    assert_eq!(
        target("incremental_rebuild"),
        Some(1.0),
        "incremental < 1 s"
    );
    assert_eq!(target("stripped_binary_size"), Some(10.0), "binary < 10 MB");
    assert_eq!(target("idle_rss"), Some(40.0), "idle RSS < 40 MB");
    assert_eq!(
        target("example_gallery_counter_loc"),
        Some(30.0),
        "counter ~ 30 LOC"
    );
    assert_eq!(
        target("example_gallery_todo_loc"),
        Some(70.0),
        "todo ~ 70 LOC"
    );
    // Startup's number is M256's host-local budget (ADR-0216): §13.5 still
    // declares none, so the target is 2x M165's quiet-host median, rounded
    // up, and binds only on the Apple M4 that measured it.
    assert_eq!(
        target("startup_to_first_frame"),
        Some(75.0),
        "startup budget is 75 ms on the measuring host"
    );
    let w4 = target("w4_input_to_paint_p99").expect("W4 carries its target");
    assert!(
        (w4 - 1_000.0 / 60.0).abs() < 0.01,
        "W4 is p99 <= 2 frames at 120 Hz, got {w4} ms"
    );
}
