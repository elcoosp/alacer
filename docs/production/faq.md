# FAQ & troubleshooting (M299)

## The window does not open / the app exits with a backend refusal

`PlatformError::BackendUnavailable` means the preferred backend was not
compiled in. Either build it (`--features backend-wgpu` / `backend-softbuffer`)
or ask for the one you have. On a VM or a machine without a GPU driver set
`ALACER_SOFTWARE=1`: the software presenter draws the same scene journal.
See the README's backends section and `docs/architecture.md` §12.

## Nothing renders on CI (no display)

The headless harness (`alacer-testing`) runs the real pipeline with the
software rasterizer and needs no display: `cargo test --workspace` is the CI
path. A windowed example needs a display; use `xvfb-run -a` on Linux or the
`--headless` beat where the example offers one (e.g. `sysmon`).

## A snapshot fails: "N of pixels differ"

The blessed corpus is Linux-rendered. On another OS the harness allows a
per-OS tolerance (2% Linux, 20% macOS/Windows; `ALACER_SNAPSHOT_TOLERANCE`
overrides it, ADR-0175). If the drift is real and intended:
`ALACER_BLESS=1 cargo test -p alacer-testing`, then review the PNG diff
before committing. A blessed PNG over 512 KiB is refused: compress it.

## My IME candidate window does not follow the caret

The pipeline reports the caret rect through `Widget::ime_caret_area`
(logical coordinates) and the platform converts it once to physical
(ADR-0232). A live IME leg needs a real desktop: fcitx5/ibus on Linux is
M209, macOS M218, Windows M229 - all recorded as human legs in
`docs/production/at/` and the ratchet.

## A screen reader says nothing / the wrong thing

Start with `docs/production/a11y-guide.md` and its checklist: every control
named (`assert_all_named`), the narrowest role, advertised actions that are
actually answered. The AT-loop scripts (`alacer-testing::at_loop`) reproduce
an AT's walk headlessly; live matrices are in `docs/production/at/` and need
a human session. The accessibility statement is
`docs/production/a11y/statement.md`.

## The inspector page cannot connect

As of M200 the WebSocket refuses browser origins by default. The server's
own page origin is allowed; any other page needs an explicit allowlist
(`InspectorOptions::allow_origin`) and, if set, the `ALACER_INSPECT_TOKEN`
as `/ws?token=…`. See `docs/production/inspector-security.md`.

## Hot reload does not patch

The `hot-reload` feature must be on (`--features hot-reload`) and the app
must run the patch channel. A `dx serve`-style watcher is not shipped - see
`docs/production/hot-reload.md`, including what state survives a patch.

## My build is older than the book says (MSRV)

The workspace is Rust 1.99, edition 2024 (`rust-toolchain.toml` pins it).
Raising it is a minor-version bump - `docs/production/msrv.md`.

## The benchmark numbers do not match the README

Every number is host-scoped: the README's rig is the declared 2-core Xeon;
`benchmarks/rig.json` records it and `benchmarks/budgets.json` labels each
row with the host it was measured on. Ratio budgets are host-independent;
absolute times only compare on the same host (`scripts/check_perf_contracts.py`).

## How do I package my app?

Templates: `templates/` (counter/todo/dashboard) and `template/` (hot
reload). Packaging is still roadmap work on this branch: macOS bundle M224,
Linux M216, Windows installer M236 - each a row in the ratchet.
