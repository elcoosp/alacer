# Public API surface (M181, G15's baseline for the freeze)

The first complete listing of what the twelve crates actually expose, as the
input to the API review board (M192) and the freeze (M303). Generated with
`cargo public-api` over rustdoc JSON for every workspace member.

## Provenance

- **Command:** `cargo public-api -p <crate> --simplified` for each of the
  twelve members (the raw listings are build artifacts, not committed).
- **Tool:** cargo-public-api (mise shim), rustdoc JSON via the pinned
  toolchain.
- **Toolchain:** rustc 1.99.1 (2026-10-13), edition 2024.
- **Host:** macOS 26 (darwin, aarch64), 2026-12-20.
- **Semver comparison:** `cargo semver-checks --baseline-rev v0.17.0` (see
  `docs/production/semver-baseline.md`).

## Counts per crate

`--simplified` omits blanket impls and auto-trait impls; `impl` counts the
inherent and trait impls that remain.

| Crate | Items | `pub fn` | Structs | Enums | Traits | Impls | Classification |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `alacer` | 38 | 5 | 0 | 0 | 0 | 0 | **keep** — the facade: prelude re-exports, `pipeline_default`, `mount_view`, `run_window`. It is the curated door; nothing here is accidental. |
| `alacer-core` | 11,131 | 2,300 | 212 | 183 | 35 | 6,110 | **keep + seal** — the engine vocabulary. Every growable public enum (`A11yAction`, `EventResponse`, `Key`, `ScrollUnit`, `Role`-adjacent words, pass/error kinds) is a `#[non_exhaustive]` candidate (M182); the extension traits are sealed. |
| `alacer-macro` | 3 | 0 | 0 | 0 | 0 | 0 | **keep** — `rsx!` and `#[derive(Widget)]`, no runtime surface. |
| `alacer-layout` | 327 | 96 | 13 | 2 | 0 | 193 | **keep** — the layout seam; the engine types are sealed by construction. |
| `alacer-text` | 233 | 64 | 11 | 0 | 0 | 142 | **keep** — shaping/measurement seam. |
| `alacer-render` | 203 | 53 | 8 | 2 | 0 | 124 | **keep** — the scene journal/damage vocabulary. |
| `alacer-a11y` | 38 | 18 | 1 | 0 | 0 | 14 | **keep** — the AccessKit sink; deliberately tiny. |
| `alacer-view` | 486 | 127 | 17 | 3 | 0 | 263 | **keep + seal** — `PropValue` is the known growable enum (the semver report's finding); `ViewNode`/`PatchReport` are the stable shapes. |
| `alacer-widgets` | 1,379 | 802 | 40 | 1 | 1 | 462 | **keep** — the widget canon; the one trait is the widget extension contract (M188 freezes it). |
| `alacer-platform` | 323 | 87 | 11 | 5 | 0 | 189 | **keep + change** — `PlatformError`/`BackendError` just moved to the typed taxonomy (M168); `WindowConfig`/`AppBuilder` land at M185, and `run_window` becomes a deprecated shim there. |
| `alacer-testing` | 666 | 188 | 22 | 4 | 0 | 340 | **keep** — the harness is a published dev surface: snapshots, a11y queries, the recording/replay session. |
| `alacer-inspect` | 1,097 | 224 | 19 | 7 | 0 | 353 | **keep + change** — the wire vocabulary is versioned (protocol v1); M200 bumps the version with the security work. |

## The freeze decisions this report feeds

- **Seal (M182):** `alacer-core` and `alacer-view` growable enums, plus every
  extension trait that is meant to be implemented only by the framework.
- **Change (M185/M200):** `alacer-platform`'s window/app configuration and
  the inspector protocol version bump.
- **Keep:** everything else, unchanged, as the 1.0 surface.

## Honest limits

- `--simplified` hides blanket and auto-trait impls; the full listing is
  reproducible with the command above.
- The counts are host- and toolchain-dependent only in formatting, not in
  membership.
- Classification is a proposal for the review board (M192), not a decision:
  the board records the final call.
- `alacer-core`'s 11k items are dominated by generated impls; the
  hand-written vocabulary is a few hundred names, which the board should
  read from the raw listing.
