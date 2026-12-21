# ADR-0224: M295 scope — Migration refresh: the guides against the frozen API

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M295 — migration refresh: iced/egui to the frozen API; add Dioxus desktop and Slint notes with honest interop limits
- **Depends on:** M181 (public API surface), M182 (the `#[non_exhaustive]` classification), M183 (the curated prelude), M185 (`AppBuilder`/`WindowConfig`), M188 (the `Widget` contract), M190 (the semver contract), M274 (hot reload's shipped workflow)
- **Companion suite:** `crates/alacer-testing/tests/m295_exit_criteria.rs`
- **Companion docs:** `docs/migration/README.md`, `from-iced.md`, `from-egui.md`, `from-dioxus-desktop.md`, `from-slint.md`

## Decision

The migration guides were written against the pre-freeze surface: they
called `alacer::run_window` (now a deprecated shim over
`AppBuilder`/`WindowConfig`), showed snippets that would not compile under
the book checker, and knew only iced and egui. M295 brings all four guides
onto the frozen 0.17 API and makes their claims testable.

**The API the guides now teach** (`crates/alacer/src/lib.rs`):

- the curated `alacer::prelude` (M183, ADR-0196) as the app door, and
  `alacer::core::…` / the on-demand tiers beyond it; the facade root's old
  core-prelude glob is described as deprecated, not recommended;
- `AppBuilder` + `WindowConfig` (M185) as the shell, with `.mount` for
  wiring that needs node ids, `.widget` for a ready root, `.backend` for the
  present path, `.patch_channel` for hot reload, and multi-window stated as
  pending (M213: the first config opens, later ones are held);
- the frozen `Widget` trait (M188): `role()` and `label()` required, every
  other method defaulted;
- `#[non_exhaustive]` (M182): `Role`/`A11yAction`/`EventResponse` are
  exhaustive decision tables, while the pass reports, typed errors, scene
  primitives and `LabelSource`/`ValueRange`/`BringIntoViewAsk` need a
  wildcard arm. The semver contract (`docs/production/semver.md`, M190) is
  the policy behind the distinction.

**The four guides, and their honest limits:**

| Guide | Best for | The limit it names plainly |
| --- | --- | --- |
| `from-iced.md` | Elm-style apps keeping the retained tree | no `Element`/compiler layer, no `Task` type, theme constants not a theme system, one window |
| `from-egui.md` | immediate-mode apps moving to declared invalidation | no `ui` escape hatch, no `epaint` per-pixel equivalent, no docking/multi-viewport, persistence is your code |
| `from-dioxus-desktop.md` | component-and-hooks apps wanting a native runtime | no web/server target, SSR, hydration or server functions; webview desktop host does not carry over; no hook system; `dx serve` hot-reload workflow is not shipped |
| `from-slint.md` | teams leaving a two-language declarative UI | no `.slint` language, compiler or embedded interpreter; no two-language ownership split; different renderer/target matrix; GPL/commercial runtime cannot be embedded beside Alacer; different a11y model; no live preview |

Each competitor's code fence is `rust,ignore` with a first-line reason
(the competitor is not a workspace dependency), or written in its own
language (the Slint fence); every Alacer fence is left compilable and is
checked by `scripts/check_book_links.py`'s `check_code` over
`docs/migration`.

## Consequences

- A guide can no longer invent an API: the exit suite checks every
  `alacer::…` path against the facade surface and a grounded allow-list, and
  greps a deny-list of hook/server/interpreter names Alacer does not ship.
- An Alacer snippet can no longer hide behind `ignore`: ignored fences must
  carry a documented reason naming the competitor, and each guide must keep
  at least one compiled Alacer fence.
- The "what does not map" section is mandatory, so a future competitor guide
  cannot be all mapping table and no limits.
- The guides point at `AppBuilder`; the deprecated `run_window` survives
  only as the compatibility shim the semver runway requires.

## Not done here

- No new framework features: this milestone is documentation plus its
  executable gate. The limits it names (multi-window M213, async bridge
  M272, web/server targets, a `.slint` interpreter) are roadmap facts, not
  promises made by the guides.
- No `docs/book` chapter rewrite: the book's short migration pages link to
  these long-form guides, and the book checker runs on `docs/book` while the
  M295 suite checks `docs/migration`.
- No live competitor builds: iced, egui, Dioxus and Slint are not workspace
  dependencies, so their snippets are `ignore`d with a reason rather than
  claimed to compile.
