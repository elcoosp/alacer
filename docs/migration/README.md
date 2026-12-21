# Migrating to Alacer

Four guides map a competitor's concepts onto the frozen Alacer 0.17 surface:
the curated `alacer::prelude`, the `AppBuilder`/`WindowConfig` shell, the
`Widget` trait, and the `#[non_exhaustive]` enums. Each ends with a **What
does not map** section — the limits are stated, not marketed away.

| Guide | Best for |
| --- | --- |
| [From iced](from-iced.md) | Elm-style apps that want to keep the retained tree and delete the message plumbing. |
| [From egui](from-egui.md) | Immediate-mode apps ready to declare invalidation instead of re-running the whole UI. |
| [From Dioxus desktop](from-dioxus-desktop.md) | Component-and-hooks apps that want a native retained runtime without a webview or server target. |
| [From Slint](from-slint.md) | Teams leaving a two-language declarative UI for one Rust surface. |

Every Alacer code fence in these guides is intended to compile (the book's
checker convention); competitor fences are marked `rust,ignore` with a
first-line reason, or written in their own language where that is not Rust.
The exit suite is
`crates/alacer-testing/tests/m295_exit_criteria.rs` and the scope decision is
`docs/adr/ADR-0224-m295-scope.md`.
