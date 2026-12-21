# ADR-0250: M294 scope — the cookbook: twenty recipes, each one honest

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §18, row M294 — the cookbook
- **Companion suite:** `crates/alacer-testing/tests/m294_exit_criteria.rs`
- **Companion chapters:** `docs/book/src/cookbook/` (20 recipes),
  `docs/book/src/SUMMARY.md`

## Decision

M294 ships the book's cookbook: twenty short recipes, one task each, in
`docs/book/src/cookbook/`, listed in that order in `SUMMARY.md`.

Every recipe has the same four parts:

1. **Problem** — the task in one paragraph, and the smallest shape that
   solves it.
2. **Solution** — a Rust fence, compiled by `scripts/check_book_links.py`
   through the real workspace crates. A fence that prints a value marks the
   expected line with `// =>` (M291's convention) **only when the output is
   deterministic**; a clock, a GPU, a thread order or an OS panel is never
   asserted.
3. **Gotchas** — the traps the code alone does not explain.
4. **See also** — a link to the owning API source or a real example.

The twenty, in order: async task into a signal, native file dialog, native
menu, tray icon, multi-window, theming tokens, high contrast, i18n message
with a plural, right-to-left text, virtualized list, hot reload, packaging,
custom widget, form validation, toast, context menu, split pane, drag to
reorder, the inspector, testing an app.

### The honesty rule

A cookbook is where documentation most easily lies, so the rule is explicit:
**a recipe names only what the tree does.** Where the feature is not here
yet, the recipe says so and points at the roadmap row:

- **Multi-window** is one window today: `AppBuilder` takes one
  `WindowConfig`. M213 is the row that adds N windows with per-window
  pipelines and a shared flux. The recipe configures the one window and
  suggests in-app panes meanwhile.
- **Context menu** has no routing yet: the menu tier exists, but right-click
  and Menu-key dispatch, popup positioning and the optional native menu are
  M265. The recipe is an ignored fence with that reason, plus the menu tier
  the app can mount today.
- **Packaging** ships `check_publish.py` only: the publish pipeline,
  docs.rs metadata and per-OS bundles are M193–M196 and M216. The recipe links
  the rows instead of inventing a bundle format.
- **Native dialogs and the tray** compile their model fences everywhere, but
  the real OS panels need the `dialogs`/`tray` features and a human at the
  desktop; the recipe says which leg is verified where.

The scope suite enforces this mechanically: it checks that all twenty files
exist, that `SUMMARY.md` lists them in order, that each has a Rust fence (or
an `// ignore: <reason>` fence), that every repo path a recipe links exists,
and that no recipe contains a name from a small deny-list of API that is not
in `alacer::prelude` (`ContextMenu`, `WindowManager`, `open_window`,
`spawn_window`, `SystemTray`, `FileDialog`, `NativeMenu`).

## Consequences

- Adding a recipe is a coordinated change: the file, the SUMMARY entry, the
  recipe list in the suite, and a compiling fence.
- A fence that stops compiling breaks the book's CI gate, so a recipe cannot
  silently drift from the API.
- The `// =>` lines are executable documentation: they run in CI and fail on
  a changed value, which is what makes "smallest complete code" trustworthy.
- The honesty rule has a cost: three recipes point at pending rows instead of
  showing a finished feature. That is the intended trade — a reader can trust
  the ones that do show code.
- **Not done here.** No hosted docs (M300), no migration refresh (M295), no
  demo assets (M296), no second example app (M297/M298), and no new API: the
  cookbook documents the tree as it is.
