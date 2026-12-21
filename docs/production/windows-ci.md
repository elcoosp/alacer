# Windows CI: the full headless suite

- **Milestone:** M228 (ADR-0243)
- **Gate:** G10, upgraded from a Windows smoke build to the full headless suite
- **Host of the recorded run:** **none** — no Windows host was available to this
  milestone. The job below is the plan and the triage; its CI leg is
  **UNVERIFIED until GitHub Actions runs it**.
- **Command the job will run:** `cargo test --workspace --all-features` plus
  `cargo test --workspace --doc`
- **Result:** **UNVERIFIED.** No Windows run was executed, so this record has no
  pass/fail counts and claims none.

The Linux gate (`test (headless, software backend)`) runs the whole workspace.
The Windows job is still a smoke build: five display-free crates, no
`--all-features`, no doctests, no `alacer-testing`, `alacer-text`,
`alacer-render`, `alacer-platform`, `alacer-inspect` or the facade. This record
upgrades it the way M217 upgraded macOS (ADR-0231): one command on both jobs,
so a Windows-only regression is a red CI job instead of a field report.

## The current job

From `.github/workflows/ci.yml` (unchanged by this milestone):

```yaml
  windows:
    name: windows build (smoke)
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v7
        with:
          persist-credentials: false
      - name: Install Rust (rust-toolchain.toml)
        run: rustup show active-toolchain
      - uses: Swatinem/rust-cache@v2
      - name: Headless tests (software backend)
        run: cargo test -p alacer-core -p alacer-layout -p alacer-view -p alacer-widgets -p alacer-a11y
```

## Triage

Every test or source area that can behave differently on Windows, with the
evidence and a disposition. The vocabulary is fixed:

- `OK` — portable as written; the Windows branch is the one the code already
  exercises.
- `GUARDED` — degrades or skips honestly on Windows, with a named reason.
- `FIXED` — changed in this milestone.
- `FOLLOW-UP` — platform-brittle but owned by another milestone's suite or a
  shared file; named here, not rewritten here.
- `UNVERIFIED` — cannot be decided without a Windows host; the CI leg decides.

| # | Area (test / source) | What is platform-sensitive | Windows behaviour | Disposition |
| --- | --- | --- | --- | --- |
| 1 | `crates/alacer-core/src/events.rs`, `keymap.rs` | `#[cfg(target_os = "macos")]` branches around the primary modifier | Takes the `not(macos)` branch: Control is primary, Command/Super is a distinct chord | `OK` — the branch Windows runs is the branch `m38` exercises |
| 2 | `crates/alacer-testing/tests/m38_exit_criteria.rs` | Command-vs-Control helpers and `#[cfg(not(target_os = "macos"))]` blocks | Control branch: the primary chord is Ctrl, and a meta event is a different chord that must fall through unnamed | `OK` |
| 3 | `crates/alacer-testing/src/soak.rs::resident_rss_bytes` | `/proc/self/status` on Linux, `ps` on macOS, no source on Windows | Returns `None`; the soak prints `peak RSS None` and `assert_bounded` skips only the RSS bound | `GUARDED` — honest `None`; follow-up: a Windows RSS source if the bound is wanted there |
| 4 | `crates/alacer-testing/src/stress.rs::cpu_model` | `/proc/cpuinfo` on Linux, `sysctl` on macOS, `PROCESSOR_IDENTIFIER` on Windows | Reads the environment variable; the fingerprint stays host-scoped | `OK` |
| 5 | `crates/alacer-testing/src/lib.rs::snapshot_tolerance` | Per-OS default: 2% Linux, 20% macOS/Windows (M249, ADR-0175) | Windows compares the Linux-blessed corpus at 20% | `GUARDED` — structural comparison only; a Windows-blessed corpus is a follow-up |
| 6 | Snapshot suites `m0`, `m94`, `m128`, `m205`, `m239`, `m240`, `m241`, `m267` | Pixel comparison against Linux-blessed PNGs under the per-OS tolerance | Same 20% headroom; no Windows-blessed pixels exist | `UNVERIFIED` — the first Windows run is the first measurement |
| 7 | `crates/alacer-testing/tests/m242_exit_criteria.rs` | Font discovery from host paths | Already lists `C:\Windows\Fonts`; a host with no usable font is skipped with its name on stderr, never silently passed | `GUARDED` |
| 8 | `crates/alacer-testing/tests/m7_exit_criteria.rs`, `m190_exit_criteria.rs`, `m300_exit_criteria.rs` | `Command::new("python3")` behind `.expect(...)` | Windows images expose Python as `python.exe`; a `python3` shim has shipped on the runners at times but is not guaranteed — if it is absent the test panics | `FOLLOW-UP` — resolve `python3` then `python`, or skip with a name |
| 9 | `crates/alacer-testing/tests/m300_exit_criteria.rs` (`mdbook`) | External tool | Probes `mdbook --version` and skips when absent | `GUARDED` |
| 10 | Suites that match raw file text across a newline: `m34` (multi-line `contains`), `m185`/`m186` (`find("\n}")`), `m217` (`find("\n## ")`) | Checkout line endings: the repo ships no `.gitattributes`, so a Windows checkout can be CRLF | `lines()` is CRLF-safe; raw `find("\n...")` and multi-line `contains` are not | `FOLLOW-UP` — add `.gitattributes` (`* text=auto eol=lf`) or normalize `\r\n` before matching; this milestone's own suite normalizes |
| 11 | `crates/alacer-testing/tests/m275_exit_criteria.rs` | Asserts templates do not hard-code a checkout path | Checks only `/Users/`; a `C:\Users\` leak would pass | `FOLLOW-UP` — check both separators or compare `Path` components |
| 12 | `crates/alacer-testing/tests/m168_exit_criteria.rs` | `concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/...")` | Windows file APIs accept forward slashes, so the read works | `FOLLOW-UP` — style: `Path::join`; not a failure |
| 13 | `crates/alacer-testing/tests/m159_exit_criteria.rs` | `entry.rsplit('/')` on `Cargo.toml` member strings | The manifest always writes `/`, independent of host | `OK` |
| 14 | `crates/alacer-testing/src/recording.rs` temp-file tests | `std::env::temp_dir()` joins | Windows temp directory, same joins, unique names per test | `OK` |
| 15 | `crates/alacer-testing/tests/wgpu_equivalence_fuzz.rs` | Headless wgpu adapter | Skips with a named message when no adapter exists; DX12/WARP availability on the runner is unknown | `UNVERIFIED` |
| 16 | `crates/alacer-platform` clipboard tests | Real OS clipboard | Windows has a clipboard, but a runner session's clipboard behaviour is not proven here | `UNVERIFIED` |
| 17 | `crates/alacer/tests/hot_reload_*`, `hot_patch_ci_simulation` | Dynamic library load and replace (`.dll` vs `.dylib`/`.so`), subsecond jump tables | Windows uses DLLs and locks a loaded module against overwrite; the swap sequence differs | `UNVERIFIED` — the most likely first real failure class |
| 18 | `crates/alacer-macro/tests/ui.rs`, `crates/alacer-testing/tests/m182_ui.rs` (trybuild) | Compiler-diagnostic golden files | The diagnostics should match, but paths and colouring differ; trybuild normalizes some of it | `UNVERIFIED` |
| 19 | Timing-sensitive cases (`hot_reload_subsecond`, soak frame counts, `Instant` deadlines) | A 2-core Windows runner is slower with coarser timers | Could time out where Linux and macOS pass | `UNVERIFIED` — a flake class, not OS logic |

No row claims a result. Row 5's 20% headroom and row 6's snapshots are the
M249 policy inherited, not loosened here. Rows 8, 10, 11, 12 are the fixes a
later milestone should take; none is in this milestone's assigned crates.

## What was fixed here

Nothing outside this milestone's own files could be changed: the brittle rows
live in other milestones' suites, and the working rules forbid rewriting them.
The M228 suite itself (`crates/alacer-testing/tests/m228_exit_criteria.rs`) is
written for Windows from the start:

- every repository path is a `Path`/`PathBuf` join, never a `/` literal;
- the record is read and its line endings normalized (`\r\n` → `\n`) before
  any section or table is parsed, so a CRLF checkout parses the same;
- the disposition vocabulary has no "passed" token, so the suite cannot
  accidentally record a run.

## Platform correctness (what the macOS upgrade found, re-read for Windows)

- **No hidden skips.** The workspace has no `#[ignore]` in a test file. The
  only OS-gated test blocks are in `m38_exit_criteria.rs`; on Windows they take
  the non-Apple branch, so nothing is dropped.
- **Snapshots.** The blessed corpus is Linux-blessed. Windows compares under
  the 20% foreign-font-stack tolerance from M249, not the 2% Linux gate.
- **Window/backend tests.** `--all-features` selects every backend the
  workspace declares. Whether a windowed or wgpu test can run on the runner is
  unproven (rows 15–17).

## Remaining gaps

- `[CI]` **The CI leg**: the job below is proposed, not applied, and has never
  run on Windows. `.github/workflows/ci.yml` is owner-edited by the working
  rules. The milestone's "CI job green" exit gate is therefore
  **UNVERIFIED**; only Actions can close it.
- `[UNVERIFIED]` **The full suite on Windows**: no counts exist. The triage
  above is from reading the source, not from a run.
- `[UNVERIFIED]` **Per-OS snapshot baselines** (M249/M225): Windows still
  compares against Linux-blessed pixels with 20% headroom, so a paint
  regression under that fraction can pass. A Windows-blessed corpus is the
  real fix.
- `[HW]` **DX12 baselines and the perf rig** (M237/M238): the full suite proves
  correctness only; W1–W5 and the §13.5 budgets need declared hardware.
- `[H]` **NVDA live matrix** (M230): the suite is headless; no screen reader is
  driven.
- `[UNVERIFIED]` **Hot-reload on Windows** (row 17): DLL replacement and the
  subsecond jump table need a run, not a reading.

## The CI job

Proposed replacement for the `windows` job in `.github/workflows/ci.yml` (not
applied here). The Windows runner image ships Python and the MSVC toolchain;
the Rust toolchain comes from `rust-toolchain.toml`, and the workspace needs no
`linux-deps` equivalent.

```yaml
  windows:
    name: windows (full headless suite)
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v7
        with:
          persist-credentials: false
      - name: Install Rust (rust-toolchain.toml)
        run: rustup show active-toolchain
      - uses: Swatinem/rust-cache@v2
      - name: Snapshot diagnostics on failure
        run: echo "ALACER snapshot corpus lives in crates/alacer-testing/blessed/"
      - name: Headless tests (full workspace, software backend)
        run: cargo test --workspace --all-features
      - name: doctests
        run: cargo test --workspace --doc
```

The `RUSTFLAGS: -D warnings` and `RUST_BACKTRACE: 1` environment comes from the
workflow-level `env`, exactly as on Linux.
