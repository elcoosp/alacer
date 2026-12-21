#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M257 exit-criteria integration tests (§13.5, G23, ADR-0207): build and
//! binary budgets, host-scoped.
//!
//! M165 landed the §13.5 ledger (`benchmarks/budgets.json`) and its checker
//! (`scripts/check_budgets.py`). M257 makes the gate enforceable: `--strict`
//! fails an over-target hard row only on the host whose targets bind, and
//! `--host <fingerprint>` selects that host (the declared rig by default).
//! Absolute seconds, megabytes and milliseconds do not travel between
//! silicon, so a foreign host's over-target row is an advisory OVER, exactly
//! the `same-host` rule `check_perf_contracts.py` applies.
//!
//! This suite is the milestone's data contract: the ledger parses, every
//! §13.5 row is present exactly once, every over-target row is either
//! measured with evidence or honestly labelled, and the documentation names
//! the host-scope rule the checker implements.

use serde_json::Value;
use std::path::PathBuf;

/// The §13.5 (+ G23) budget set in architecture order.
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

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .canonicalize()
        .expect("workspace root resolves")
}

fn read(relative: &str) -> String {
    std::fs::read_to_string(workspace_root().join(relative))
        .unwrap_or_else(|error| panic!("{relative} is readable: {error}"))
}

/// The committed ledger, parsed from the workspace root.
fn ledger() -> Value {
    serde_json::from_str(&read("benchmarks/budgets.json")).expect("the budget ledger is valid JSON")
}

fn rows(ledger: &Value) -> &Vec<Value> {
    ledger["budgets"]
        .as_array()
        .expect("the ledger carries a budgets array")
}

fn rows_with<'a>(rows: &'a [Value], id: &str) -> Vec<&'a Value> {
    rows.iter()
        .filter(|row| row["id"].as_str() == Some(id))
        .collect()
}

fn is_fingerprint(text: &str) -> bool {
    text.len() == 16
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

#[test]
fn m257_the_ledger_parses_and_declares_one_host() {
    let ledger = ledger();
    assert_eq!(ledger["schema"].as_u64(), Some(1), "schema is 1");
    assert!(
        ledger["description"]
            .as_str()
            .is_some_and(|d| !d.is_empty()),
        "the ledger describes itself"
    );
    let host = &ledger["host"];
    let fingerprint = host["fingerprint"].as_str().expect("a host fingerprint");
    assert!(is_fingerprint(fingerprint), "host fingerprint is 16-hex");
    for field in ["os", "arch", "cpu_model", "cpu_count"] {
        assert!(
            host[field].as_str().is_some_and(|v| !v.is_empty()),
            "host.{field} is declared"
        );
    }
    for row in rows(&ledger) {
        assert_eq!(
            row["host"].as_str(),
            Some(fingerprint),
            "row {:?} names the ledger host",
            row["id"]
        );
    }
}

#[test]
fn m257_every_section_13_5_row_exists_exactly_once() {
    let ledger = ledger();
    for (id, _) in BUDGETS {
        assert_eq!(
            rows_with(rows(&ledger), id).len(),
            1,
            "§13.5 budget {id} appears exactly once"
        );
    }
    assert_eq!(
        rows(&ledger).len(),
        BUDGETS.len(),
        "one row per §13.5 budget and no stray rows"
    );
}

#[test]
fn m257_over_target_rows_are_measured_with_evidence_or_labelled() {
    let ledger = ledger();
    for row in rows(&ledger) {
        let id = row["id"].as_str().expect("every row has an id");
        let target = row["target"].as_f64();
        let value = row["value"].as_f64();
        let status = row["status"].as_str().expect("every row has a status");
        match status {
            "measured" => {
                assert!(
                    row["command"]
                        .as_str()
                        .is_some_and(|c| !c.trim().is_empty()),
                    "measured row {id} carries the command that produced it"
                );
                if matches!((target, value), (Some(target), Some(value)) if value > target) {
                    assert!(
                        row["detail"].as_str().is_some_and(|d| !d.is_empty()),
                        "over-target row {id} records its host-scoped detail"
                    );
                }
            }
            "unmeasured" => {
                assert!(value.is_none(), "unmeasured row {id} claims no value");
                assert!(
                    row["reason"].as_str().is_some_and(|r| !r.trim().is_empty()),
                    "unmeasured row {id} carries the reason it could not be measured"
                );
            }
            other => panic!("row {id} has a known status, got {other}"),
        }
    }
}

#[test]
fn m257_documentation_names_the_host_scope_rule() {
    let ledger = ledger();
    let description = ledger["description"]
        .as_str()
        .expect("the ledger description");
    assert!(
        description.contains("host-scoped") || description.contains("host scoped"),
        "the ledger says its numbers are host-scoped"
    );
    assert!(
        description.contains("never the rig's numbers"),
        "the ledger says a foreign host's row is not the rig's number"
    );
    assert!(
        ledger["host"]["declared_rig"]
            .as_str()
            .is_some_and(|r| !r.is_empty()),
        "the ledger names the declared rig (or that this host is not it)"
    );

    let checker = read("scripts/check_budgets.py");
    for flag in ["--strict", "--host", "--strict-host"] {
        assert!(checker.contains(flag), "the checker exposes {flag}");
    }
    assert!(
        checker.contains("same-host") || checker.contains("same host"),
        "the checker cites the same-host rule"
    );

    let adr = read("docs/adr/ADR-0207-m257-scope.md");
    let adr_lower = adr.to_lowercase();
    for needle in ["host scope", "--strict", "--host", "same-host"] {
        assert!(
            adr_lower.contains(needle),
            "ADR-0207 names the {needle} rule"
        );
    }
}
