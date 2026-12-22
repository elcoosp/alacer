# ADR-0261: M297 scope — the notes app: two windows, async IO, persistence, menus, a11y

- **Status:** Accepted (2026-12-22)
- **Implements:** `docs/roadmap-production.md` §5, row M297
- **Depends on:** ADR-0258 (M213 multi-window: N windows over one flux), ADR-0235 (M272 the async bridge), ADR-0241 (M220 the native-menu model)
- **Companion suite:** `crates/alacer-testing/tests/m297_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/notes.rs` (the shared app in `examples/notes/app.rs`)

## Context

M297 is the first roadmap row that asks for a *whole app* rather than a
widget or a tier: a notes app with a list and an editor, persistence,
multi-window, native menus and a complete a11y tree. Its three dependencies
already ship their machinery: M213 pairs N window configs with N pipelines
over forked flux (ADR-0258), M272 exposes `any_spawner` through
`alacer_core::task` and lands a future's output in a signal inside one batch
(ADR-0235), and M220 owns the menu vocabulary and the one dispatcher
(ADR-0241). The row's work is composition, and the row's exit gate is *app
tests plus packaging*.

Two facts shaped the design:

- An example is a binary. A suite cannot call a binary's functions, so the
  app's logic must live somewhere both the example and the suite compile.
  The precedent in this tree is the canon builders shared from
  `alacer-widgets` and the M298 sysmon app: the shared half is a module the
  suite includes by path.
- The menu vocabulary is fixed by M220. `MenuAction` has no New/Open/Save
  variants, and `MenuModel` carries only `MenuAction` items. A File menu
  built from it would have to call Save "Paste".

## Decision

### The shared app module

`crates/alacer/examples/notes/app.rs` holds everything testable: the note
model and its JSON file, the reactive state, the save/load futures, the main
window's mount, the editor window's mount, the row widget and the commands.
`crates/alacer/examples/notes.rs` is the window: it builds two pipelines over
`Flux::fork` of one root, mounts the two windows, binds the File chords and
runs `AlacerApp::with_windows(..).run_windows()`. The suite includes the
module with `#[path = "../../alacer/examples/notes/app.rs"] mod notes;`, so it
drives exactly the code the example runs (the canon builders' sharing
pattern, applied to a whole app).

The app code stays an example; M297 promotes nothing into a library.

### Persistence: one versioned JSON document

`Note { id, title, body }` is written as
`{ "version": 1, "selected": <id|null>, "notes": [ { "id", "title", "body" } ] }`.
`version` is the schema guard: a reader refuses a foreign version instead of
guessing at fields. `selected` restores the editor's note when it still
exists. Ids are not a session counter: a new note takes one past the model's
maximum, so a reload never collides with a loaded id.

The path is `notes_path()`: `ALACER_NOTES_PATH` when set, else
`alacer-notes/notes.json` under the OS temporary directory. The example
documents it; the suite passes its own temp directory so no run touches
another's file. A package would point it at the per-user data directory (see
`docs/examples.md`, "Packaging the notes app").

### Async IO: the bridge, never the frame

`Notes::save` and `Notes::load` spawn a future through
`Flux::spawn_into_signal` (the M272 bridge): the file read/write happens when
the executor polls the future, and its `Result<usize, String>` lands in a
signal inside the bridge's one batch. Load additionally writes the parsed
model into the notes, selection and draft signals inside one
`Flux::batch_of`, so the AT view updates once, not per field.

The executor is the app's to install (ADR-0235's contract). The example
plugs a demo executor that polls each task to completion inline, because no
runtime is a workspace dependency; a shipping app installs `tokio`
(`Executor::init_tokio()`) and the same futures run off the UI thread. The
suite plugs a manual queue, so "the file is not written until the test polls"
is an assertable fact, not a timing guess.

### Multi-window: two pipelines, one reactive root

The main window and the editor window each get their own pipeline (arena,
focus, a11y sink, damage) assembled over `Flux::fork` of one root. The notes,
selection and draft are signals on that root, so the editor window's
`TextInput` writes the same draft the main window's preview is bound to:
typing there reruns the main window's effect and queues its mask on the main
window's queue (ADR-0258's sharing model). The suite proves it with two
pipelines and no window loop: type in the editor pipeline, tick the main
pipeline, read the new preview from the main a11y tree.

The patch hook is window 0 only (ADR-0258's per-window hook note stands):
the main window rebuilds its rows from the model, the editor window edits
itself.

### Menus: one command vocabulary, two sources

The app's `Command` is New/Open/Save/Close with stable ids (`file.new`, …).
The in-app `MenuBar`/`Menu`/`MenuItem` tree runs them, and the keymap binds
New/Open/Save to their primary chords. The M220 side is exactly what it
owns: `MenuModel::standard("Notes")` (app/Edit/Window), `MenuDispatcher`
handling the Window actions (Close/Quit map onto `Command::Close`), and the
Edit actions acknowledged as the focused field's own journal.

This is the row's one correction to its own text: the M220 `MenuModel`
cannot carry New/Open/Save without changing M220's vocabulary, and M297 does
not edit another milestone's crate. The File commands are the app's
vocabulary; the native model is the standard one.

### Accessibility

Every mounted control is named: the File menu items by their labels, the
title and body fields by their constructor names, the status and preview
labels by their content. `NoteRow` is a `ListItem` that reports
`size_of_set` (the collection's span), `position_in_set` (its own place) and
`selected`, and advertises the default press it answers (selecting the
note). The suite walks the tree with `assert_all_named` and pins the row
words and the editor's labels.

### Packaging

No packaging scripts are added. A packaged notes app is the template's app
(M275) cut by the release-train rows: Linux `.desktop`/icon/AppImage/deb/
flatpak (M216), the macOS `.app` with Info.plist a11y usage descriptions and
codesign/notarization (M224), the Windows WiX installer and signing (M236).
`docs/examples.md` records the mapping and the one app choice (the notes
path).

## Consequences

- A real app exercises the multi-window, async, menu and a11y tiers
  together, and its suite runs on the same code the example mounts.
- Persistence is one documented, versioned format; the file is written only
  by an executor poll, never by a frame.
- The second window is a genuine second pipeline over shared signals, not a
  second subtree in one arena.
- The list's a11y words (span, place, selection) come from the row widget's
  own declarations, so the AT sees a collection with members, not a pile of
  labels.
- **Not done here.** No per-window patch hook (window 0 rebuilds the list);
  no dialog for choosing the notes file (M221/M232); no live runtime (the
  demo executor is inline); no native-menubar attach in the example, because
  `AppBuilder::menu` and `AlacerApp::set_patch_hook` are separate assembly
  paths today and the app needs both.
- **UNVERIFIED at a live window session.** The two-window claim is proven
  headlessly (two pipelines over one flux), not by opening two OS windows;
  the native menubar leg is the M220 `[H]` check. The ask: on macOS run
  `cargo run -p alacer --example notes`, edit in the editor window, and
  watch the main window's preview and list follow.
