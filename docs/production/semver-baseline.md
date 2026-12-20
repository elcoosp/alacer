# Semver baseline report (M162, G15)

The API surface is compared against the last release tag with
`cargo-semver-checks`. This report records the first run so the API review
board (M192) and the semver policy (M190) have a baseline to argue from.

- **Command:** `cargo semver-checks --baseline-rev v0.17.0 --workspace`
- **Tool:** cargo-semver-checks 0.52.0
- **Toolchain:** rustc 1.99.1, edition 2024
- **Host:** macOS 26 (darwin, aarch64), 2026-12-20
- **Baseline:** tag `v0.17.0`, the last published cut.

## Verdicts

| Crate | Verdict |
| --- | --- |
| `alacer` | no semver update required |
| `alacer-a11y` | no semver update required |
| `alacer-core` | semver update required (7 major checks failed) |
| `alacer-inspect` | semver update required (5 major checks failed) |
| `alacer-layout` | semver update required (1 major check failed) |
| `alacer-macro` | no semver update required |
| `alacer-platform` | semver update required (3 major checks failed) |
| `alacer-render` | semver update required (1 major check failed) |
| `alacer-testing` | semver update required (3 major checks failed) |
| `alacer-text` | no semver update required |
| `alacer-view` | semver update required (1 major check failed) |
| `alacer-widgets` | semver update required (1 major check failed) |

## Reading the verdicts

The workspace is **pre-1.0**: in the `0.x` line a semver-“major” verdict is
a **minor** version bump (`0.17` → `0.18`), which is exactly the release
this train ships (R0 → 0.18.0). The findings are the expected consequence
of the M0–M156 architecture work landing after the `v0.17.0` tag, not
regressions to chase: pre-1.0 the API is allowed to move between minors,
and the README says so.

They are still useful, and the gate is advisory until then:

- `alacer-view`: new `PropValue` variants (an enum without
  `#[non_exhaustive]` gained variants) — the M182 `#[non_exhaustive]` sweep
  addresses exactly this class.
- `alacer-widgets`: `ListHandle::state` and `DataTableHandles::with_rows`
  removed or renamed.
- `alacer-core`, `alacer-inspect`, `alacer-platform`, `alacer-testing`,
  `alacer-layout`, `alacer-render`: removed/renamed public items and added
  enum variants, reported per crate in the job log.

The job (`semver` in `.github/workflows/ci.yml`) uploads none of this by
default: it prints the per-crate summary on every PR and is allowed to
fail (`continue-on-error: true`) until M190 flips it blocking.

## Reproduce

```bash
git fetch --tags
cargo semver-checks --baseline-rev v0.17.0 --workspace
```

Exit code `100` means at least one crate reported a required update; that
is the current, recorded state.
