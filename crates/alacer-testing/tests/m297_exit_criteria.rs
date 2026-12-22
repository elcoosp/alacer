#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M297 exit criteria (ADR-0261): the notes example app driven headlessly.
//!
//! The suite includes the app module the example assembles behind its
//! windows (`crates/alacer/examples/notes/app.rs`) and drives it through the
//! real pipeline:
//!
//! - a note is created, edited, saved through the async bridge, and a fresh
//!   app reloads it from the file;
//! - the second window edits the same note through the shared signal (two
//!   pipelines over one forked flux, the M213 model);
//! - the File menu items and the M220 native menu dispatcher run the same
//!   commands;
//! - the a11y tree is complete: every control is named, the list rows carry
//!   the set size and their place, and the editor is labelled.

#[path = "../../alacer/examples/notes/app.rs"]
mod notes;

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Waker};

use alacer_a11y::AccessKitSink;
use alacer_core::flux::{Flux, batch_test_lock};
use alacer_core::geom::Size;
use alacer_core::passes::PassPipeline;
use alacer_core::task::{CustomExecutor, Executor, PinnedFuture, PinnedLocalFuture};
use alacer_core::widget::Role;
use alacer_layout::LayoutHost;
use alacer_platform::menu::MenuAction;
use alacer_render::SceneJournalImpl;
use alacer_testing::TestHarness;
use alacer_text::{ThreadLocalMeasurer, ThreadLocalTextSeam};

type LocalTask = Pin<Box<dyn Future<Output = ()>>>;
type SendTask = Pin<Box<dyn Future<Output = ()> + Send>>;

thread_local! {
    static LOCAL: RefCell<Vec<LocalTask>> = const { RefCell::new(Vec::new()) };
}

static SHARED: Mutex<Vec<SendTask>> = Mutex::new(Vec::new());

/// The manual executor: queues tasks, polls them exactly when the test asks.
#[derive(Clone, Copy, Default)]
struct ManualExecutor;

impl CustomExecutor for ManualExecutor {
    fn spawn(&self, future: PinnedFuture<()>) {
        SHARED.lock().unwrap().push(future);
    }

    fn spawn_local(&self, future: PinnedLocalFuture<()>) {
        LOCAL.with(|queue| queue.borrow_mut().push(future));
    }

    fn poll_local(&self) {
        poll_once();
    }
}

fn install() {
    let _ = Executor::init_custom_executor(ManualExecutor);
}

fn noop_waker() -> Waker {
    Waker::noop().clone()
}

fn poll_once() {
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);

    let tasks = LOCAL.with(|queue| std::mem::take(&mut *queue.borrow_mut()));
    let mut pending = Vec::new();
    for mut task in tasks {
        if task.as_mut().poll(&mut cx).is_pending() {
            pending.push(task);
        }
    }
    LOCAL.with(|queue| queue.borrow_mut().extend(pending));

    let tasks = {
        let mut queue = SHARED.lock().unwrap();
        std::mem::take(&mut *queue)
    };
    let mut pending = Vec::new();
    for mut task in tasks {
        if task.as_mut().poll(&mut cx).is_pending() {
            pending.push(task);
        }
    }
    SHARED.lock().unwrap().extend(pending);
}

/// Polls until both queues are empty (bounded: a task that never completes is
/// a test bug).
fn run_until_stalled() {
    for _ in 0..64 {
        let idle =
            LOCAL.with(|queue| queue.borrow().is_empty()) && SHARED.lock().unwrap().is_empty();
        if idle {
            return;
        }
        poll_once();
    }
    panic!("the executor did not stall within 64 polls");
}

/// A fresh, empty directory per test (the suite owns its files).
fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("alacer-m297-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the test's temp dir");
    dir
}

/// The facade's default pipeline stages, assembled here because
/// `alacer-testing` cannot depend on the facade (ADR-9).
fn test_pipeline(flux: Flux) -> PassPipeline {
    alacer_core::text_seam::install(std::rc::Rc::new(ThreadLocalTextSeam));
    PassPipeline::new(
        flux,
        Box::new(LayoutHost::new(Arc::new(ThreadLocalMeasurer))),
        Box::new(SceneJournalImpl::new()),
        Box::new(AccessKitSink::new()),
    )
}

#[test]
fn m297_create_edit_save_reload_round_trips() {
    let _guard = batch_test_lock();
    install();
    let dir = temp_dir("round_trip");
    let path = dir.join("notes.json");

    let app = notes::Notes::new(Flux::new().fork(), &path);
    let id = app.create_note("Groceries", "milk");
    app.edit_body("milk\neggs");
    app.commit();

    app.save();
    assert_eq!(app.save_status(), None, "the future has not run yet");
    run_until_stalled();
    assert_eq!(app.save_status(), Some(Ok(1)), "one note written");
    assert!(path.exists(), "the file landed");

    // A fresh app, no shared state: it reads the file back.
    let reloaded = notes::Notes::new(Flux::new().fork(), &path);
    assert!(reloaded.notes().is_empty(), "nothing before the load");
    reloaded.load();
    run_until_stalled();
    assert_eq!(reloaded.load_status(), Some(Ok(1)));
    assert_eq!(
        reloaded.notes(),
        vec![notes::Note::new(id, "Groceries", "milk\neggs")],
        "the model came back from disk, not from memory"
    );
    assert_eq!(reloaded.selected(), Some(id), "the selection persisted");
}

#[test]
fn m297_the_json_file_guards_its_version() {
    let dir = temp_dir("json");
    let path = dir.join("notes.json");
    let text = notes::notes_to_json(&[notes::Note::new(1, "a", "b")], Some(1));
    let (parsed, selected) = notes::notes_from_json(&text).expect("our own document parses");
    assert_eq!(parsed, vec![notes::Note::new(1, "a", "b")]);
    assert_eq!(selected, Some(1));

    let foreign = text.replace("\"version\":1", "\"version\":2");
    let error = notes::notes_from_json(&foreign).expect_err("a foreign version is refused");
    assert!(error.contains("version 2"), "the error names it: {error}");

    let missing = notes::notes_from_json("{\"version\":1}").expect_err("no notes array");
    assert!(
        missing.contains("notes array"),
        "the error names it: {missing}"
    );
    assert!(!path.exists(), "parsing never writes");
}

#[test]
fn m297_the_second_window_edits_the_shared_note() {
    let _guard = batch_test_lock();
    let dir = temp_dir("two_windows");
    let mut main = TestHarness::new(640.0, 600.0);
    let app = notes::Notes::new(main.pipeline().flux().fork(), dir.join("notes.json"));
    let id = app.create_note("Shared", "start");
    app.select(id);
    let _window = notes::MainWindow::mount(main.pipeline_mut(), &app, None);
    main.settle();

    // The second window: its own pipeline (arena, focus, a11y sink) over the
    // same reactive root.
    let mut editor_pipeline = test_pipeline(main.pipeline().flux().fork());
    let mut editor = notes::EditorWindow::mount(&mut editor_pipeline, &app);
    let viewport = Size::new(420.0, 320.0);
    editor_pipeline.tick(viewport).expect("the editor lays out");

    editor.type_body(&mut editor_pipeline, viewport, " more");
    assert_eq!(
        app.draft_body(),
        "start more",
        "the editor window wrote the shared draft signal"
    );

    // The main window's bound preview reads the same signal on its next frame.
    main.tick();
    let labels: Vec<String> = main
        .query(Role::Label)
        .all()
        .iter()
        .map(|node| node.label.clone())
        .collect();
    assert!(
        main.query(Role::Label)
            .named("Shared draft: start more")
            .exists(),
        "the main window's preview re-rendered from the shared signal: {labels:?}"
    );
}

#[test]
fn m297_menu_actions_dispatch() {
    let _guard = batch_test_lock();
    install();
    let dir = temp_dir("menu");
    let path = dir.join("notes.json");
    let mut harness = TestHarness::new(640.0, 600.0);
    let app = notes::Notes::new(harness.pipeline().flux().fork(), &path);
    let _window = notes::MainWindow::mount(harness.pipeline_mut(), &app, None);
    harness.settle();

    // The in-app File menu item runs the command.
    harness.press(Role::MenuItem, "New");
    assert_eq!(app.notes().len(), 1, "New created a note");
    app.edit_body("menu body");
    harness.press(Role::MenuItem, "Save");
    run_until_stalled();
    assert_eq!(app.save_status(), Some(Ok(1)));
    assert!(path.exists(), "Save wrote the file");

    // The M220 native vocabulary: the model builds and the one dispatcher
    // runs the same app-level action.
    let model = app.menu_model();
    assert!(
        model.find(MenuAction::Close).is_some(),
        "the Window menu carries Close"
    );
    assert_eq!(
        MenuAction::from_id("window.close"),
        Some(MenuAction::Close),
        "the native id round-trips"
    );
    assert!(!app.editor_closed());
    app.menu_dispatcher().dispatch(MenuAction::Close);
    assert!(app.editor_closed(), "the native action reached the app");

    // Open brings the file back into the model through the bridge.
    let reloaded = notes::Notes::new(Flux::new().fork(), &path);
    reloaded.command(notes::Command::Open);
    run_until_stalled();
    assert_eq!(reloaded.notes().len(), 1);
}

#[test]
fn m297_the_a11y_tree_is_complete() {
    let _guard = batch_test_lock();
    let dir = temp_dir("a11y");
    let mut harness = TestHarness::new(640.0, 600.0);
    let app = notes::Notes::new(harness.pipeline().flux().fork(), dir.join("notes.json"));
    app.create_note("Alpha", "one");
    app.create_note("Beta", "two");
    let _window = notes::MainWindow::mount(harness.pipeline_mut(), &app, None);
    harness.settle();

    // Every role that requires a name has one.
    harness.assert_all_named();

    // The list rows carry the set's span and their own place.
    let query = harness.query(Role::ListItem);
    let rows = query.all();
    assert_eq!(rows.len(), 2, "one row per note");
    assert_eq!(rows[0].label, "Alpha");
    assert_eq!(rows[0].size_of_set, Some(2));
    assert_eq!(rows[0].position_in_set, Some(0));
    assert_eq!(rows[1].label, "Beta");
    assert_eq!(rows[1].size_of_set, Some(2));
    assert_eq!(rows[1].position_in_set, Some(1));
    assert_eq!(rows[0].selected, Some(false));
    assert_eq!(rows[1].selected, Some(true), "the newest note is selected");

    // The editor is labelled, and the body is the multiline field.
    let title = harness.expect_a11y(Role::TextInput, "Note title");
    assert!(!title.multiline, "the title is single-line");
    let body = harness.expect_a11y(Role::TextInput, "Note body");
    assert!(body.multiline, "the body is multiline");

    // The File menu's items are named like the commands they run.
    for command in notes::Command::ALL {
        let _ = harness.expect_a11y(Role::MenuItem, command.label());
    }
}
