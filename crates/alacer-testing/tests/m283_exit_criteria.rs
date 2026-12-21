#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M283 exit-criteria integration tests (ADR-0212): the scripted AT-loop
//! regression suites.
//!
//! The machinery lives in [`alacer_testing::at_loop`]: a script is DATA
//! (a fixture name and ordered steps with per-step expectations), and
//! [`alacer_testing::at_loop::run`] drives it through the real a11y sink,
//! focus funnel and action door. This suite is the gate (G24): it runs
//! every scripted pattern the live AT matrices will walk, and checks the
//! script table itself so a malformed script fails as loudly as a step.
//!
//! The five patterns are the shapes a live matrix exercises: a form
//! (label → field → value → error), a menu (open → items → activate), a
//! dialog (open → focus trap → close), a table (rows → cells → sort ask)
//! and a list (scroll ask → position). Every expectation is a tree fact an
//! AT would consume, never a widget internal.
//!
//! No live screen-reader session runs here: this is the headless proxy the
//! roadmap's `[H]` legs land (roadmap §7). The recorded evidence for a live
//! session stays in `docs/production/at/<os>-<at>.md`, and its findings
//! extend these scripts per `docs/production/at-regression.md`.

use alacer_core::widget::Role;
use alacer_testing::at_loop::{AtScript, Facts, Locator, Pattern, SCRIPTS, Step, run};

/// The script table is well formed: unique names, at least one step each,
/// and all five live-matrix patterns covered.
#[test]
fn m283_the_script_table_covers_the_five_patterns() {
    let mut patterns = Vec::new();
    for (index, script) in SCRIPTS.iter().enumerate() {
        assert!(
            !script.steps.is_empty(),
            "script {:?} has no steps",
            script.name
        );
        assert!(
            !SCRIPTS[..index]
                .iter()
                .any(|earlier| earlier.name == script.name),
            "script name {:?} repeats",
            script.name
        );
        patterns.push(script.pattern);
    }
    for pattern in [
        Pattern::Form,
        Pattern::Menu,
        Pattern::Dialog,
        Pattern::Table,
        Pattern::List,
    ] {
        assert!(patterns.contains(&pattern), "no script covers {pattern:?}");
    }
}

/// A deliberately wrong step: the empty form field cannot hold this value.
const WRONG_STEPS: &[Step] = &[Step::Read {
    at: Locator::new(Role::TextInput, "Full name"),
    facts: Facts {
        value: Some("a value the empty field cannot hold"),
        ..Facts::NONE
    },
}];

/// The runner is not vacuous: a script whose expectation contradicts the
/// tree fails at the step that said it.
#[test]
fn m283_a_wrong_expectation_fails_at_its_step() {
    let _guard = alacer_core::flux::batch_test_lock();
    let wrong = AtScript {
        name: "form-must-fail",
        pattern: Pattern::Form,
        steps: WRONG_STEPS,
    };
    let failure = run(&wrong).expect_err("a wrong expectation must fail the script");
    assert_eq!(failure.step, 0, "the failure names the step that missed");
    assert_eq!(failure.script, "form-must-fail");
}

/// Every script in the table runs: the form (label → field → value →
/// error), the menu (open → items → activate), the dialog (open → focus trap
/// → close), the table (rows → cells → sort ask) and the list (scroll ask →
/// position). The loop, not a hardcoded list, so a new finding script is
/// gated the moment it joins the table.
#[test]
fn m283_every_script_runs() {
    let _guard = alacer_core::flux::batch_test_lock();
    for script in SCRIPTS {
        run(script).unwrap_or_else(|failure| panic!("{failure}"));
    }
}
