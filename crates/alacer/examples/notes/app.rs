//! The notes app's shared half (M297, ADR-0261): the note model and its JSON
//! file, the reactive state both windows ride, the async save/load bridge,
//! the main window's list and editor, the separate editor window, and the
//! menu vocabulary.
//!
//! Two consumers mount the same code: the example
//! (`crates/alacer/examples/notes.rs`) assembles it behind two windows, and
//! the exit suite (`crates/alacer-testing/tests/m297_exit_criteria.rs`)
//! drives it headlessly through the real pipeline. The app code stays an
//! example (the roadmap row's crate) rather than being promoted into a
//! library: the suite includes this file by path, the way the canon builders
//! are shared from `alacer-widgets`.
//!
//! # Persistence
//!
//! Notes are one JSON document written to one file:
//!
//! ```json
//! { "version": 1, "selected": 2, "notes": [
//!     { "id": 1, "title": "Groceries", "body": "milk\neggs" },
//!     { "id": 2, "title": "Ideas", "body": "a notes app" } ] }
//! ```
//!
//! `version` is the schema guard ([`FILE_VERSION`]): a file from another
//! version is refused, never guessed at. `selected` is the id the editor was
//! on, restored when it still exists. The path is [`notes_path`]: the
//! `ALACER_NOTES_PATH` override, else `alacer-notes/notes.json` under the
//! OS's temporary directory (the app documents where it writes; a shipping
//! app would choose a data directory, the path is one constant).
//!
//! # Async IO
//!
//! Save and load never touch the filesystem on the caller's stack: they
//! spawn a future through the M272 bridge
//! ([`Flux::spawn_into_signal`](alacer_core::flux::Flux::spawn_into_signal))
//! and land its result in a signal. With a real executor (`tokio`, wired once
//! by the app per ADR-0235) the future runs off the UI thread; the example
//! plugs a small demo executor because no runtime is a workspace
//! dependency, and the suite plugs a manual one so a poll is a test step.

#![allow(dead_code)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use alacer_core::Change;
use alacer_core::arena::NodeId;
use alacer_core::color::Color;
use alacer_core::events::KeyEvent;
use alacer_core::flux::{Flux, FluxRwSignal, RenderBinding};
use alacer_core::geom::{Point, Rect, Size};
use alacer_core::num::usize_to_f32;
use alacer_core::passes::PassPipeline;
use alacer_core::scene::Glyph;
use alacer_core::style::{MeasureSpec, Style};
use alacer_core::widget::{A11yAction, A11yActions, LabelSource, Role, Widget};
use alacer_platform::menu::{MenuAction, MenuDispatcher, MenuModel};
use alacer_widgets::{
    BoxedWidget as _, Column, Label, List, ListHandle, Menu, MenuBar, MenuItem, TextInput,
};
use reactive_graph::traits::{GetUntracked as _, Set as _};

/// The notes file's schema version: the guard a reader checks before it
/// trusts any field.
pub const FILE_VERSION: u64 = 1;

/// The file name under the notes directory.
pub const FILE_NAME: &str = "notes.json";

/// The editor window's title.
pub const EDITOR_TITLE: &str = "Alacer notes - editor";

/// The main window's title.
pub const MAIN_TITLE: &str = "Alacer notes";

/// Where the app persists notes: `ALACER_NOTES_PATH` when set, else
/// `alacer-notes/notes.json` under the OS temporary directory.
///
/// The example documents the path it writes; the suite passes its own temp
/// directory so a run never touches another's file.
#[must_use]
pub fn notes_path() -> PathBuf {
    std::env::var_os("ALACER_NOTES_PATH").map_or_else(
        || std::env::temp_dir().join("alacer-notes").join(FILE_NAME),
        PathBuf::from,
    )
}

// ----------------------------------------------------------------------
// The note model and its JSON file
// ----------------------------------------------------------------------

/// One note: the identity the windows share, the title the list shows, and
/// the body the editor edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Stable identity (never reused within a session; the file keeps it).
    pub id: u64,
    /// The list's label and the editor's heading.
    pub title: String,
    /// The editable text.
    pub body: String,
}

impl Note {
    /// A note with `id`, `title` and `body`.
    #[must_use]
    pub fn new(id: u64, title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            body: body.into(),
        }
    }
}

/// Serializes the notes and the selected id as the versioned JSON document.
#[must_use]
pub fn notes_to_json(notes: &[Note], selected: Option<u64>) -> String {
    let rows: Vec<serde_json::Value> = notes
        .iter()
        .map(|note| {
            serde_json::json!({
                "id": note.id,
                "title": note.title,
                "body": note.body,
            })
        })
        .collect();
    serde_json::json!({
        "version": FILE_VERSION,
        "selected": selected,
        "notes": rows,
    })
    .to_string()
}

/// Parses the JSON document, refusing a foreign version or a malformed row.
///
/// # Errors
///
/// The parse error, the version mismatch, or the name of the missing field.
pub fn notes_from_json(text: &str) -> Result<(Vec<Note>, Option<u64>), String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|error| format!("invalid notes JSON: {error}"))?;
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .ok_or("notes file has no version")?;
    if version != FILE_VERSION {
        return Err(format!(
            "unsupported notes file version {version} (this app reads {FILE_VERSION})"
        ));
    }
    let rows = value
        .get("notes")
        .and_then(serde_json::Value::as_array)
        .ok_or("notes file has no notes array")?;
    let mut notes = Vec::with_capacity(rows.len());
    for row in rows {
        let id = row
            .get("id")
            .and_then(serde_json::Value::as_u64)
            .ok_or("a note has no id")?;
        let title = row
            .get("title")
            .and_then(serde_json::Value::as_str)
            .ok_or("a note has no title")?;
        let body = row
            .get("body")
            .and_then(serde_json::Value::as_str)
            .ok_or("a note has no body")?;
        notes.push(Note::new(id, title, body));
    }
    let selected = value.get("selected").and_then(serde_json::Value::as_u64);
    Ok((notes, selected))
}

// ----------------------------------------------------------------------
// The commands
// ----------------------------------------------------------------------

/// The File menu's commands: the vocabulary the in-app menu items, the
/// keymap chords and the tests all share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Create a note and focus it.
    New,
    /// Read the notes file through the async bridge.
    Open,
    /// Commit the draft and write the notes file through the async bridge.
    Save,
    /// Close the editor window.
    Close,
}

impl Command {
    /// Every command, in menu order.
    pub const ALL: [Self; 4] = [Self::New, Self::Open, Self::Save, Self::Close];

    /// The menu item's label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::New => "New",
            Self::Open => "Open",
            Self::Save => "Save",
            Self::Close => "Close",
        }
    }

    /// The stable id: the menu item's name and the keymap binding's.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::New => "file.new",
            Self::Open => "file.open",
            Self::Save => "file.save",
            Self::Close => "file.close",
        }
    }
}

// ----------------------------------------------------------------------
// The app state
// ----------------------------------------------------------------------

/// The notes app: a cloneable handle over one reactive state shared by every
/// window (the windows' pipelines are assembled over `Flux::fork` of the
/// same root, ADR-0258).
#[derive(Clone)]
pub struct Notes {
    inner: Rc<NotesInner>,
}

/// The bridge's landing signal: the IO future's answer, `None` until it runs.
type Landed = FluxRwSignal<Option<Result<usize, String>>>;

/// What every [`Notes`] clone shares.
struct NotesInner {
    /// The reactive handle save/load futures spawn on. It is a fork of the
    /// windows' root: signals and effects are shared, the mask queue is the
    /// writer's own (ADR-0258).
    flux: Flux,
    /// The whole model.
    notes: FluxRwSignal<Vec<Note>>,
    /// The selected note's id.
    selected: FluxRwSignal<Option<u64>>,
    /// The title being edited (committed into the model by [`Notes::commit`]).
    draft_title: FluxRwSignal<String>,
    /// The body being edited.
    draft_body: FluxRwSignal<String>,
    /// The status line's text.
    status: FluxRwSignal<String>,
    /// The last save's landed answer (the bridge's signal).
    save_landed: RefCell<Option<Landed>>,
    /// The last load's landed answer.
    load_landed: RefCell<Option<Landed>>,
    /// Where the notes file lives.
    path: PathBuf,
    /// Whether the editor window was told to close.
    editor_closed: std::cell::Cell<bool>,
}

impl Notes {
    /// A notes app over `flux` (the reactive root shared with the windows)
    /// persisting to `path`.
    #[must_use]
    pub fn new(flux: Flux, path: impl Into<PathBuf>) -> Self {
        let notes = flux.signal(Vec::<Note>::new());
        let selected = flux.signal(None::<u64>);
        let draft_title = flux.signal(String::new());
        let draft_body = flux.signal(String::new());
        let status = flux.signal(String::from("ready"));
        Self {
            inner: Rc::new(NotesInner {
                flux,
                notes,
                selected,
                draft_title,
                draft_body,
                status,
                save_landed: RefCell::new(None),
                load_landed: RefCell::new(None),
                path: path.into(),
                editor_closed: std::cell::Cell::new(false),
            }),
        }
    }

    /// The notes file's path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.inner.path
    }

    /// The whole model.
    #[must_use]
    pub fn notes(&self) -> Vec<Note> {
        self.inner.notes.try_get_untracked().unwrap_or_default()
    }

    /// The selected note's id.
    #[must_use]
    pub fn selected(&self) -> Option<u64> {
        self.inner.selected.try_get_untracked().unwrap_or(None)
    }

    /// The selected note, when the id still names one.
    #[must_use]
    pub fn selected_note(&self) -> Option<Note> {
        let id = self.selected()?;
        self.notes().into_iter().find(|note| note.id == id)
    }

    /// The draft title.
    #[must_use]
    pub fn draft_title(&self) -> String {
        self.inner
            .draft_title
            .try_get_untracked()
            .unwrap_or_default()
    }

    /// The draft body.
    #[must_use]
    pub fn draft_body(&self) -> String {
        self.inner
            .draft_body
            .try_get_untracked()
            .unwrap_or_default()
    }

    /// The status line's text.
    #[must_use]
    pub fn status(&self) -> String {
        self.inner.status.try_get_untracked().unwrap_or_default()
    }

    /// The body signal (the editor window binds to it).
    #[must_use]
    pub fn body_signal(&self) -> FluxRwSignal<String> {
        self.inner.draft_body
    }

    /// The status signal (the main window's status label binds to it).
    #[must_use]
    pub fn status_signal(&self) -> FluxRwSignal<String> {
        self.inner.status
    }

    /// The last save's landed answer, or `None` before the future ran.
    #[must_use]
    pub fn save_status(&self) -> Option<Result<usize, String>> {
        self.inner
            .save_landed
            .borrow()
            .map(|landed| landed.try_get_untracked().unwrap_or(None))
            .unwrap_or(None)
    }

    /// The last load's landed answer, or `None` before the future ran.
    #[must_use]
    pub fn load_status(&self) -> Option<Result<usize, String>> {
        self.inner
            .load_landed
            .borrow()
            .map(|landed| landed.try_get_untracked().unwrap_or(None))
            .unwrap_or(None)
    }

    /// Whether the editor window was told to close.
    #[must_use]
    pub fn editor_closed(&self) -> bool {
        self.inner.editor_closed.get()
    }

    /// Seeds two notes so a fresh app has something to show.
    pub fn seed_demo(&self) {
        if self.notes().is_empty() {
            let first = self.create_note("Welcome", "Edit me, then Save.");
            self.create_note("Second note", "The editor window edits the same note.");
            self.select(first);
        }
    }

    /// The next free id: one past the model's maximum (reload-safe, no
    /// session counter to drift from the file).
    fn next_id(&self) -> u64 {
        self.notes().iter().map(|note| note.id).max().unwrap_or(0) + 1
    }

    /// Creates a note, selects it and returns its id.
    pub fn create_note(&self, title: &str, body: &str) -> u64 {
        let id = self.next_id();
        Flux::batch_of(|| {
            let mut notes = self.inner.notes.try_get_untracked().unwrap_or_default();
            notes.push(Note::new(id, title, body));
            self.inner.notes.set(notes);
            self.inner.selected.set(Some(id));
            self.inner.draft_title.set(title.to_string());
            self.inner.draft_body.set(body.to_string());
            self.inner.status.set(format!("new note {id}"));
        });
        id
    }

    /// Selects `id` and loads it into the draft.
    pub fn select(&self, id: u64) {
        let Some(note) = self.notes().into_iter().find(|note| note.id == id) else {
            return;
        };
        Flux::batch_of(|| {
            self.inner.selected.set(Some(id));
            self.inner.draft_title.set(note.title);
            self.inner.draft_body.set(note.body);
            self.inner.status.set(format!("editing note {id}"));
        });
    }

    /// Lands a title edit in the draft.
    pub fn edit_title(&self, text: &str) {
        self.inner.draft_title.set(text.to_string());
    }

    /// Lands a body edit in the draft.
    pub fn edit_body(&self, text: &str) {
        self.inner.draft_body.set(text.to_string());
    }

    /// Commits the draft into the selected note.
    pub fn commit(&self) {
        let Some(id) = self.selected() else {
            return;
        };
        let title = self.draft_title();
        let body = self.draft_body();
        Flux::batch_of(|| {
            let mut notes = self.inner.notes.try_get_untracked().unwrap_or_default();
            if let Some(note) = notes.iter_mut().find(|note| note.id == id) {
                note.title = title;
                note.body = body;
            }
            self.inner.notes.set(notes);
            self.inner.status.set(format!("edited note {id}"));
        });
    }

    /// Deletes `id`, picking a neighbour when it was selected.
    pub fn delete(&self, id: u64) {
        Flux::batch_of(|| {
            let mut notes = self.inner.notes.try_get_untracked().unwrap_or_default();
            notes.retain(|note| note.id != id);
            if self.selected() == Some(id) {
                let next = notes.first().map(|note| note.id);
                self.inner.selected.set(next);
                let (title, body) = notes
                    .first()
                    .map(|note| (note.title.clone(), note.body.clone()))
                    .unwrap_or_default();
                self.inner.draft_title.set(title);
                self.inner.draft_body.set(body);
            }
            self.inner.notes.set(notes);
            self.inner.status.set(format!("deleted note {id}"));
        });
    }

    /// Runs one File command.
    pub fn command(&self, command: Command) {
        match command {
            Command::New => {
                self.create_note("Untitled", "");
            }
            Command::Open => self.load(),
            Command::Save => {
                self.commit();
                self.save();
            }
            Command::Close => {
                self.inner.editor_closed.set(true);
                self.inner.status.set(String::from("editor closed"));
            }
        }
    }

    /// Spawns the save: serialize the model, write the file off the frame,
    /// land the count (or the error) in the bridge's signal.
    pub fn save(&self) {
        let notes = self.notes();
        let selected = self.selected();
        let path = self.inner.path.clone();
        let json = notes_to_json(&notes, selected);
        let count = notes.len();
        let landed = self.inner.flux.spawn_into_signal(async move {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
            }
            std::fs::write(&path, json).map_err(|error| error.to_string())?;
            Ok(count)
        });
        *self.inner.save_landed.borrow_mut() = Some(landed);
        self.inner.status.set(String::from("saving..."));
    }

    /// Spawns the load: read and parse the file off the frame, land the
    /// parsed model in its signals inside one batch, and the count (or the
    /// error) in the bridge's signal.
    pub fn load(&self) {
        let path = self.inner.path.clone();
        let notes_signal = self.inner.notes;
        let selected_signal = self.inner.selected;
        let title_signal = self.inner.draft_title;
        let body_signal = self.inner.draft_body;
        let status_signal = self.inner.status;
        let landed = self.inner.flux.spawn_into_signal(async move {
            let read = std::fs::read_to_string(&path)
                .map_err(|error| error.to_string())
                .and_then(|text| notes_from_json(&text));
            match read {
                Ok((parsed, picked)) => {
                    let count = parsed.len();
                    let pick = picked
                        .filter(|id| parsed.iter().any(|note| note.id == *id))
                        .or_else(|| parsed.first().map(|note| note.id));
                    let (title, body) = pick
                        .and_then(|id| parsed.iter().find(|note| note.id == id))
                        .map(|note| (note.title.clone(), note.body.clone()))
                        .unwrap_or_default();
                    Flux::batch_of(|| {
                        notes_signal.set(parsed);
                        selected_signal.set(pick);
                        title_signal.set(title);
                        body_signal.set(body);
                        status_signal.set(format!("loaded {count} notes"));
                    });
                    Ok(count)
                }
                Err(error) => {
                    Flux::batch_of(|| status_signal.set(format!("load failed: {error}")));
                    Err(error)
                }
            }
        });
        *self.inner.load_landed.borrow_mut() = Some(landed);
        self.inner.status.set(String::from("loading..."));
    }

    /// The native menubar model: the standard M220 tree.
    #[must_use]
    pub fn menu_model(&self) -> MenuModel {
        let mut model = MenuModel::standard("Notes");
        // Undo has nothing to undo until a note is selected.
        model.set_enabled(MenuAction::Undo, self.selected().is_some());
        model
    }

    /// The one menu handler both sources call.
    #[must_use]
    pub fn menu_dispatcher(&self) -> MenuDispatcher {
        let app = self.clone();
        MenuDispatcher::new(move |action| app.menu_action(action))
    }

    /// Answers one native menu action. The Edit actions belong to the focused
    /// field's own journal; the app-level Window actions map onto the File
    /// commands, and every answer is mirrored on the status line.
    pub fn menu_action(&self, action: MenuAction) {
        match action {
            MenuAction::Close | MenuAction::Quit => self.command(Command::Close),
            MenuAction::Undo
            | MenuAction::Redo
            | MenuAction::Cut
            | MenuAction::Copy
            | MenuAction::Paste
            | MenuAction::SelectAll => {
                self.inner
                    .status
                    .set(format!("menu: {} (the focused field owns it)", action.id()));
            }
            // `MenuAction` is non-exhaustive; a future action is announced
            // and handled when it gains a door.
            _ => {
                self.inner.status.set(format!("menu: {}", action.id()));
            }
        }
    }
}

// ----------------------------------------------------------------------
// The main window
// ----------------------------------------------------------------------

/// The main window's mounted nodes and the bindings it must keep alive.
pub struct MainWindow {
    /// The window's root.
    pub root: NodeId,
    /// The notes list.
    pub list: NodeId,
    /// The list's scroll handle.
    pub list_handle: ListHandle,
    /// The title field.
    pub title: NodeId,
    /// The body field.
    pub body: NodeId,
    /// The status line.
    pub status: NodeId,
    /// The preview of the shared draft (the second window's edits show here).
    pub preview: NodeId,
    row_host: NodeId,
    rows: Vec<NodeId>,
    wake: Option<Rc<dyn Fn()>>,
    status_binding: RenderBinding<String>,
    preview_binding: RenderBinding<String>,
}

impl MainWindow {
    /// Mounts the main window's tree: the File menu, the notes list, the
    /// editor fields and the status line, all reading the shared [`Notes`].
    ///
    /// `wake` is fired after a menu command or a row press: the write lands in
    /// the signals, but the list's structure is rebuilt by the patch hook, so
    /// the app asks the loop for one more patch. Pass `None` in a headless
    /// test that re-renders by hand.
    pub fn mount(pipeline: &mut PassPipeline, app: &Notes, wake: Option<Rc<dyn Fn()>>) -> Self {
        let root = pipeline.mount_root(Column::new().gap(8.0).padding(12.0).boxed());

        // The File menu: the in-app vocabulary over the same commands.
        let menubar = pipeline.add_child(root, MenuBar::new("File").boxed());
        let file = pipeline.add_child(menubar, Menu::new("File").boxed());
        for command in Command::ALL {
            let app = app.clone();
            let wake = wake.clone();
            let _ = pipeline.add_child(
                file,
                MenuItem::new(command.label())
                    .on_click(move || {
                        app.command(command);
                        if let Some(wake) = &wake {
                            wake();
                        }
                    })
                    .boxed(),
            );
        }

        let _ = pipeline.add_child(root, Label::new("Notes").boxed());

        let list_widget = List::new(180.0);
        let list_handle = list_widget.handle();
        let list = pipeline.add_child(root, list_widget.boxed());
        let row_host = pipeline.add_child(list, Column::new().gap(2.0).boxed());

        let title = pipeline.add_child(
            root,
            TextInput::new("Note title")
                .on_changed({
                    let app = app.clone();
                    move |text| app.edit_title(text)
                })
                .boxed(),
        );
        let body = pipeline.add_child(
            root,
            TextInput::new("Note body")
                .multiline()
                .on_changed({
                    let app = app.clone();
                    move |text| app.edit_body(text)
                })
                .boxed(),
        );

        let preview_binding = RenderBinding::new(app.draft_body());
        let preview = pipeline.add_child(root, Label::bound(preview_binding.clone()).boxed());
        pipeline.flux_mut().bind_value(
            app.body_signal(),
            preview,
            &preview_binding,
            Change::PAINT.union(Change::A11Y),
            |text: &String| format!("Shared draft: {text}"),
        );

        let status_binding = RenderBinding::new(app.status());
        let status = pipeline.add_child(root, Label::bound(status_binding.clone()).boxed());
        pipeline.flux_mut().bind_value(
            app.status_signal(),
            status,
            &status_binding,
            Change::LAYOUT.union(Change::PAINT).union(Change::A11Y),
            |text: &String| text.clone(),
        );

        let mut window = Self {
            root,
            list,
            list_handle,
            title,
            body,
            status,
            preview,
            row_host,
            rows: Vec::new(),
            wake,
            status_binding,
            preview_binding,
        };
        window.render(pipeline, app);
        window
    }

    /// Rebuilds the note rows from the model: the app's one structural write.
    /// Call it after any model change (the example does it from its patch
    /// hook; the suite calls it between beats).
    pub fn render(&mut self, pipeline: &mut PassPipeline, app: &Notes) {
        let notes = app.notes();
        let selected = app.selected();
        for row in self.rows.drain(..) {
            pipeline.arena_mut().remove_subtree(row);
        }
        let size = notes.len();
        for (index, note) in notes.iter().enumerate() {
            let app = app.clone();
            let wake = self.wake.clone();
            let row = pipeline.add_child(
                self.row_host,
                NoteRow::new(note, index, size, selected == Some(note.id), move |id| {
                    app.select(id);
                    if let Some(wake) = &wake {
                        wake();
                    }
                })
                .boxed(),
            );
            self.rows.push(row);
        }
        self.list_handle
            .set_content_height(usize_to_f32(self.rows.len()) * ROW_HEIGHT);
        // Re-sync the fields the draft drives (the selected note changed).
        set_input_value(pipeline, self.title, &app.draft_title());
        set_input_value(pipeline, self.body, &app.draft_body());
    }

    /// The status binding (kept alive by the window).
    #[must_use]
    pub fn status_binding(&self) -> &RenderBinding<String> {
        &self.status_binding
    }

    /// The draft preview binding.
    #[must_use]
    pub fn preview_binding(&self) -> &RenderBinding<String> {
        &self.preview_binding
    }
}

/// One note row's height.
pub const ROW_HEIGHT: f32 = 24.0;

/// Writes a field's value through the mutate seam (the app's text door).
pub fn set_input_value(pipeline: &mut PassPipeline, node: NodeId, value: &str) {
    let mut guard = pipeline.arena_mut().mutate(node);
    if let Some(input) = guard.widget_mut().as_any_mut().downcast_mut::<TextInput>()
        && input.value() != value
    {
        input.set_value(value);
    }
}

// ----------------------------------------------------------------------
// The note row: a list member carrying its span and its place
// ----------------------------------------------------------------------

/// One note in the list: role `ListItem`, named by the title, carrying the
/// set's span ([`Widget::size_of_set`]) and its own place
/// ([`Widget::position_in_set`]) beside the selected word, and pressing it
/// selects the note.
pub struct NoteRow {
    note: Note,
    position: usize,
    size: usize,
    selected: bool,
    focused: bool,
    style: Style,
    on_open: Rc<dyn Fn(u64)>,
}

impl NoteRow {
    /// A row for `note`, the `position`-th of `size`, selected or not, whose
    /// press calls `on_open` with the note's id.
    #[must_use]
    pub fn new(
        note: &Note,
        position: usize,
        size: usize,
        selected: bool,
        on_open: impl Fn(u64) + 'static,
    ) -> Self {
        Self {
            note: note.clone(),
            position,
            size,
            selected,
            focused: false,
            style: Style {
                padding: 6.0,
                gap: 4.0,
                ..Style::default()
            },
            on_open: Rc::new(on_open),
        }
    }
}

impl Widget for NoteRow {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn role(&self) -> Role {
        Role::ListItem
    }

    fn label(&self) -> LabelSource {
        LabelSource::text(self.note.title.clone())
    }

    fn style(&self) -> Style {
        self.style.clone()
    }

    fn measure_spec(&self) -> Option<MeasureSpec> {
        Some(MeasureSpec::Fixed(Size::new(260.0, ROW_HEIGHT)))
    }

    fn selected(&self) -> Option<bool> {
        Some(self.selected)
    }

    fn size_of_set(&self) -> Option<usize> {
        Some(self.size)
    }

    fn position_in_set(&self) -> Option<usize> {
        Some(self.position)
    }

    fn focusable(&self) -> bool {
        true
    }

    fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    fn a11y_actions(&self) -> A11yActions {
        A11yActions::DEFAULT_PRESS
    }

    fn on_a11y_action(&mut self, action: A11yAction) -> bool {
        if action == A11yAction::DefaultPress {
            (self.on_open)(self.note.id);
            return true;
        }
        false
    }

    fn paint(&self, ctx: &mut alacer_core::scene::PaintCtx<'_>) {
        let size = ctx.size();
        let palette = ctx.palette();
        let fill = if self.selected {
            palette.accent
        } else if self.focused {
            palette.panel
        } else {
            Color::TRANSPARENT
        };
        let ink = if self.selected {
            palette.on_accent
        } else {
            palette.text
        };
        ctx.push_quad(alacer_core::scene::Quad::filled(
            Rect::new(Point::new(0.0, 0.0), size),
            fill,
        ));
        alacer_core::text_seam::with_seam(|seam| {
            let layout = seam.layout_glyphs(&self.note.title, 14.0, Some(size.width));
            for glyph in &layout.glyphs {
                ctx.push_glyph(Glyph {
                    position: Point::new(
                        glyph.x + 6.0,
                        glyph.y + (size.height - layout.height) * 0.5,
                    ),
                    size: glyph.size,
                    color: ink,
                    font_id: glyph.font_id,
                    glyph_id: glyph.glyph_id,
                    clip: None,
                });
            }
        });
    }
}

// ----------------------------------------------------------------------
// The editor window: a second window over the same signals
// ----------------------------------------------------------------------

/// The editor window's mounted nodes.
pub struct EditorWindow {
    /// The window's root.
    pub root: NodeId,
    /// The title field.
    pub title: NodeId,
    /// The body field.
    pub body: NodeId,
}

impl EditorWindow {
    /// Mounts the editor window: the title and body fields write the shared
    /// draft signals, so an edit here reruns the main window's preview on its
    /// next frame.
    pub fn mount(pipeline: &mut PassPipeline, app: &Notes) -> Self {
        let root = pipeline.mount_root(Column::new().gap(8.0).padding(12.0).boxed());
        let _ = pipeline.add_child(root, Label::new("Editor window").boxed());
        let title = pipeline.add_child(
            root,
            TextInput::new("Note title")
                .on_changed({
                    let app = app.clone();
                    move |text| app.edit_title(text)
                })
                .boxed(),
        );
        let body = pipeline.add_child(
            root,
            TextInput::new("Note body")
                .multiline()
                .on_changed({
                    let app = app.clone();
                    move |text| app.edit_body(text)
                })
                .boxed(),
        );
        let mut window = Self { root, title, body };
        window.sync(pipeline, app);
        window
    }

    /// Loads the selected note into both fields (the selection changed).
    pub fn sync(&mut self, pipeline: &mut PassPipeline, app: &Notes) {
        set_input_value(pipeline, self.title, &app.draft_title());
        set_input_value(pipeline, self.body, &app.draft_body());
    }

    /// Types `text` into the body field: focuses it, settles the focus pass
    /// at `viewport`, then dispatches each character through the pipeline's
    /// real key route.
    pub fn type_body(&mut self, pipeline: &mut PassPipeline, viewport: Size, text: &str) {
        pipeline.request_focus(self.body);
        // Focus resolves in pass 3 of a tick: settle before typing, or the
        // keys route to no focused widget (the M11 suite's same rule).
        for _ in 0..16 {
            match pipeline.tick(viewport) {
                Ok(report) if report.is_idle() => break,
                Ok(_) => {}
                Err(error) => panic!("the editor did not lay out: {error}"),
            }
        }
        for ch in text.chars() {
            pipeline.dispatch_key(&KeyEvent::char(ch));
        }
    }
}
