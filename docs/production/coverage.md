# Coverage baseline (M159, G13)

The first recorded coverage measurement of the workspace. G13 is a
per-crate line-coverage floor that ratchets up only; M159 records the
baseline and enforces **no floor**, M178 turns these numbers into floors.
This report is the baseline, not a contract.

## Provenance

- **Date:** 2026-12-20
- **Tool:** `cargo-llvm-cov 0.9.4` (LLVM source-based coverage)
- **Toolchain:** `rustc 1.99.1 (58cf8f9c3 2026-10-13)` (the pinned
  `rust-toolchain.toml` channel)
- **Host:** `aarch64-apple-darwin` — macOS 26.6.2, Darwin 25.6.0,
  Apple silicon (arm64)
- **Artifact:** `coverage.json` (LLVM export JSON, ~14 MB). It is generated
  output under `target/coverage/`, which the existing `/target` ignore rule
  excludes; it is uploaded by CI and **never committed**.

## Exact commands

The branch's full test suite carries pre-existing failures unrelated to
M159 (stale living-document pins moved by the M157/M158 README and ADR
counts, host-dependent blessed PNGs whose per-OS tolerance is M249, and a
poisoned batch lock downstream of the first panic). To measure **every**
test binary anyway, the run disabled fail-fast and exported the merged
profile afterwards:

```
cargo llvm-cov --workspace --all-features --no-report --no-fail-fast
cargo llvm-cov report --json --output-path target/coverage/coverage.json
```

The test phase exits `101` on those pre-existing failures; the export
exits `0` and writes `coverage.json`. On a fully green suite the
equivalent single command is:

```
cargo llvm-cov --workspace --all-features --json --output-path target/coverage/coverage.json
```

Five pixel-snapshot tests were also tried alone and skipped in an earlier
attempt because their blessed PNGs were rendered on Linux and drift past
the harness's 0.02 tolerance on this host (`m0_counter_snapshot_is_stable`:
0.0266). They were **not** re-blessed: blessing would overwrite the shared
corpus. The final no-fail-fast run above executed them (they failed) and
still collected their profile data.

## Workspace totals

| Metric | Coverage |
| --- | --- |
| Lines | 87.83% (33,903 / 38,599) |
| Regions | 89.28% (50,624 / 56,702) |
| Functions | 86.79% (3,758 / 4,330) |

## Per crate

Aggregated from every file under `crates/<crate>/` in `coverage.json` by
summing covered and total counts (a crate is the source path, not the
test binary that exercised it). Percentages are `covered / count`; inline
`#[cfg(test)]` modules count toward their own crate, as with any
`cargo test`-driven measurement.

| Crate | Lines | Regions |
| --- | --- | --- |
| alacer | 79.07% | 81.48% |
| alacer-a11y | 99.33% | 99.28% |
| alacer-core | 95.53% | 95.83% |
| alacer-inspect | 89.59% | 89.79% |
| alacer-layout | 95.35% | 96.71% |
| alacer-macro | 87.60% | 88.24% |
| alacer-platform | 34.65% | 38.97% |
| alacer-render | 96.54% | 96.37% |
| alacer-testing | 93.42% | 93.96% |
| alacer-text | 98.23% | 98.65% |
| alacer-view | 92.56% | 93.89% |
| alacer-widgets | 89.31% | 89.69% |

`alacer-platform` is the low crate because the winit/wgpu/softbuffer
adapters are gated behind features and largely exercised only through the
headless composition; the other crates' seams are driven in-process.
That is a measured fact of this baseline, not a floor decision.

## CI job

The `coverage (G13, M159)` job runs the single command on
`ubuntu-latest`, uploads `coverage.json`, and enforces no floor yet. Its
YAML lives in ADR-0164 §Decision and in the M159 milestone report;
`.github/workflows/ci.yml` is owned elsewhere and is not edited by M159.
