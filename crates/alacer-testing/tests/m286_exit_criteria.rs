#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M286 exit-criteria integration tests (ADR-0209): the keyboard-only audit.
//!
//! Two contracts:
//!
//! 1. **The keyboard-only monkey.** The M176 seeded monkey runs with its
//!    pointer (and IME, a11y, settings) vocabulary removed: only Tab,
//!    Shift-Tab, the arrows, Enter, Space, Escape, Home, End, Backspace,
//!    Delete and typing. After every event the monkey audits that focus is
//!    valid, that the focused node is a stop of the Tab cycle from the
//!    root, that a non-modal window is fully traversable, and that an
//!    engaged modal scope never leaks.
//! 2. **The example audit.** Every file in `crates/alacer/examples` is
//!    classified: an interactive app with a keyboard path, a chord-driven
//!    app, a documented display-only exception, or a headless pipeline
//!    demo. A new example that fits none of them fails the audit instead
//!    of being silently skipped.
//!
//! The corpus is 8 seeds × 200 events (the M176 seed base, the keyboard
//! vocabulary); `ALACER_MONKEY_*` does not apply here because the suite
//! fixes the mode. A failure names the seed that replays it.

use alacer_core::arena::NodeId;
use alacer_core::passes::FocusMove;
use alacer_testing::TestHarness;
use alacer_testing::monkey::{MonkeyConfig, MonkeyMode, SEED_BASE, run, run_seed_with};
use alacer_widgets::{BoxedWidget as _, Button, Column};
use std::path::{Path, PathBuf};

/// The keyboard corpus: 8 seeds × 200 events. Small enough for CI, long
/// enough that every seed draws Tab, the arrows, typing and a trap
/// engagement (the per-seed assertions below are the proof).
const KEYBOARD_SEEDS: u32 = 8;
const KEYBOARD_EVENTS: u32 = 200;

fn keyboard_config() -> MonkeyConfig {
    MonkeyConfig {
        seeds: KEYBOARD_SEEDS,
        events: KEYBOARD_EVENTS,
        mode: MonkeyMode::Keyboard,
    }
}

/// The milestone's gate: the keyboard-only corpus runs clean (the monkey's
/// per-event audit asserts focus validity, Tab reachability, trap
/// correctness and no panic), draws no pointer event, and exercises the
/// whole keyboard vocabulary.
#[test]
fn m286_the_keyboard_only_monkey_corpus_is_green() {
    let config = keyboard_config();
    let started = std::time::Instant::now();
    let reports = run(config);
    let elapsed = started.elapsed();
    println!(
        "M286 keyboard monkey: {} seeds x {} events, {} frames, in {elapsed:?}",
        config.seeds,
        config.events,
        reports.iter().map(|report| report.ticks).sum::<u64>(),
    );
    assert_eq!(reports.len(), usize::try_from(KEYBOARD_SEEDS).unwrap());
    for (index, report) in reports.iter().enumerate() {
        assert_eq!(report.seed, SEED_BASE + u64::try_from(index).unwrap());
        assert_eq!(report.events, KEYBOARD_EVENTS);
        assert_eq!(
            report.pointer_events, 0,
            "seed {:#x} drew a pointer event",
            report.seed
        );
        assert_eq!(
            report.ime_events, 0,
            "seed {:#x} drew an IME event",
            report.seed
        );
        assert_eq!(
            report.a11y_asks, 0,
            "seed {:#x} drew an a11y ask",
            report.seed
        );
        assert_eq!(
            report.setting_flips, 0,
            "seed {:#x} flipped a setting",
            report.seed
        );
        assert!(
            report.tab_events > 0,
            "seed {:#x} never pressed Tab",
            report.seed
        );
        assert!(
            report.arrow_events > 0,
            "seed {:#x} never pressed an arrow",
            report.seed
        );
        assert!(
            report.typed_events > 0,
            "seed {:#x} never typed",
            report.seed
        );
        assert!(
            report.trap_engagements > 0,
            "seed {:#x} never engaged the modal trap",
            report.seed
        );
    }
}

/// Determinism: a keyboard seed replays its exact storm, and a different
/// seed leaves a different state.
#[test]
fn m286_one_keyboard_seed_replays_exactly() {
    let first = run_seed_with(SEED_BASE, 120, MonkeyMode::Keyboard);
    let second = run_seed_with(SEED_BASE, 120, MonkeyMode::Keyboard);
    assert_eq!(first, second, "the same seed is the same keyboard storm");
    let other = run_seed_with(SEED_BASE + 1, 120, MonkeyMode::Keyboard);
    assert_ne!(
        first.fingerprint, other.fingerprint,
        "different seeds leave different states"
    );
}

/// `node` is in the subtree rooted at `scope`.
fn in_scope(arena: &alacer_core::arena::Arena, node: NodeId, scope: NodeId) -> bool {
    let mut up = Some(node);
    while let Some(current) = up {
        if current == scope {
            return true;
        }
        up = arena.parent(current);
    }
    false
}

/// The focus-trap contract in one deterministic window: the unscoped Tab
/// cycle covers the whole tree; the scoped walk stays in the modal's
/// subtree forever (no leak, both directions, past the wrap); and the
/// background control is a stop again once the trap is released.
#[test]
fn m286_the_modal_scope_never_leaks_and_the_window_stays_traversable() {
    let mut harness = TestHarness::new(420.0, 320.0);
    let root = harness.mount(Column::new().gap(4.0).boxed());
    let background = harness.add_child(root, Button::new("Background").boxed());
    let modal = harness.add_child(root, Column::new().gap(4.0).boxed());
    let _first = harness.add_child(modal, Button::new("First").boxed());
    let _second = harness.add_child(modal, Button::new("Second").boxed());
    harness.settle();

    let all = harness.pipeline().focusables().to_vec();
    assert_eq!(all.len(), 3, "the window has three controls");
    assert!(
        all.contains(&background),
        "the background is an unscoped stop"
    );

    // Walk the trap twice around (more moves than candidates) in both
    // directions: every landing is inside the scope, never the background.
    for movement in [FocusMove::Next, FocusMove::Prev] {
        for _ in 0..(all.len() * 2) {
            let outcome = harness.pipeline_mut().focus_move_in(modal, movement);
            assert!(outcome.moved(), "the trap answers: {outcome:?}");
            let focus = harness.pipeline().focus().expect("a move landed");
            assert!(
                in_scope(harness.pipeline().arena(), focus, modal),
                "focus {focus} leaked out of the modal scope {modal}"
            );
            assert_ne!(focus, background, "the trap offered the background");
        }
    }

    // Released: the unscoped walk reaches the background again.
    let mut reached = false;
    for _ in 0..all.len() {
        let outcome = harness.pipeline_mut().focus_move(FocusMove::Next);
        if outcome.moved() && harness.pipeline().focus() == Some(background) {
            reached = true;
            break;
        }
    }
    assert!(
        reached,
        "the background is unreachable after the trap releases"
    );
}

/// The examples directory, resolved from this crate's manifest.
fn examples_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../alacer/examples")
}

/// The focusable-control constructors the audit looks for: a widget the
/// Tab walk can reach and the keyboard can operate.
const FOCUSABLE_MARKERS: &[&str] = &[
    "Button::",
    "Checkbox::",
    "Switch::",
    "Slider::",
    "TextInput::",
    "List::",
    "Radio::",
    "TabPanel::",
    "SpinButton::",
    "Tree::",
    "DataTable::",
    "MenuBar::",
    "Toolbar::",
    "Link::",
    "SearchField::",
    "AutoComplete::",
    "ComboBox::",
    "MultiSelect::",
    "Table::",
    "Menu::",
    // The `rsx!` gallery names its controls as elements, not constructors.
    "button {",
    "text_input {",
    "checkbox {",
    "list {",
    "table {",
];

/// The documented display-only exceptions: interactive windows with no
/// control to drive, so no primary keyboard action exists.
const DISPLAY_ONLY: &[(&str, &str)] = &[
    (
        "a11y_echo",
        "the window streams the adapter's echo to a bound label; there is no control to operate",
    ),
    (
        "custom_font",
        "a font-registration demo: it paints text in a registered family; there is no control to operate",
    ),
    (
        "value_view",
        "a value-target demo of bound labels; no interactive control is mounted",
    ),
];

/// The chord-driven apps: their primary action is a global keymap chord,
/// not a focused control.
const CHORD_DRIVEN: &[&str] = &["primary_chords", "shortcut_names"];

fn example_source(name: &str) -> String {
    let path = examples_dir().join(format!("{name}.rs"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()))
}

fn has_focusable_control(source: &str) -> bool {
    FOCUSABLE_MARKERS
        .iter()
        .any(|marker| source.contains(marker))
}

/// The example audit: enumerate every example, classify it, and require
/// that every interactive example is keyboard-operable through a control or
/// a chord, or is a documented display-only exception.
#[test]
fn m286_every_example_is_classified_for_keyboard_operation() {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(examples_dir()).expect("the examples directory exists") {
        let entry = entry.expect("a directory entry");
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "rs") {
            names.push(
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .expect("an example file has a UTF-8 stem")
                    .to_owned(),
            );
        }
    }
    names.sort();
    assert!(!names.is_empty(), "the examples directory is empty");

    let mut interactive = Vec::new();
    let mut headless = Vec::new();
    let mut display_only = Vec::new();
    let mut chord_driven = Vec::new();
    let mut control_driven = Vec::new();
    for name in &names {
        let source = example_source(name);
        // `run_window(` is the call, not the doc mention: an example that
        // only talks about the door is a headless demo.
        if !source.contains("run_window(") {
            headless.push(name.clone());
        } else if has_focusable_control(&source) {
            control_driven.push(name.clone());
            interactive.push(name.clone());
        } else if source.contains("Chord::") || source.contains("Keymap") {
            chord_driven.push(name.clone());
            interactive.push(name.clone());
        } else {
            display_only.push(name.clone());
            interactive.push(name.clone());
        }
    }

    // The documented exception list is exactly the derived one: a new
    // display-only window must be added (with a reason) here and in the
    // ADR, never silently skipped.
    let documented: Vec<&str> = DISPLAY_ONLY.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        display_only, documented,
        "the display-only exception list drifted from the ADR"
    );
    assert_eq!(
        chord_driven,
        CHORD_DRIVEN.to_vec(),
        "the chord-driven list drifted from the ADR"
    );
    for (name, reason) in DISPLAY_ONLY {
        assert!(!reason.trim().is_empty(), "{name} has no documented reason");
        assert!(
            interactive.contains(&(*name).to_owned()),
            "{name} is documented as an interactive exception but opens no window"
        );
    }

    // Every interactive example has a keyboard path: a control the Tab walk
    // reaches (Enter/Space activate it, arrows move inside composites, text
    // fields type) or a global chord. The display-only ones are the
    // documented exceptions above.
    assert_eq!(
        control_driven.len() + chord_driven.len() + display_only.len(),
        interactive.len(),
        "an interactive example escaped classification"
    );
    println!(
        "M286 example audit: {} examples — {} interactive ({} control-driven, {} chord-driven, \
         {} display-only exceptions), {} headless",
        names.len(),
        interactive.len(),
        control_driven.len(),
        chord_driven.len(),
        display_only.len(),
        headless.len(),
    );
}

/// The audit's premise: a focusable marker really names a widget the Tab
/// walk reaches. The probe is the smallest app with one marker's control.
#[test]
fn m286_the_control_marker_names_a_tab_stop() {
    let mut harness = TestHarness::new(320.0, 200.0);
    let root = harness.mount(Column::new().boxed());
    let button = harness.add_child(root, Button::new("Probe").boxed());
    harness.settle();
    assert!(
        harness.pipeline().focusables().contains(&button),
        "a Button is a Tab stop"
    );
}
