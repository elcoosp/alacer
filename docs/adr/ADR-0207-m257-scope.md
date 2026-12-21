# ADR-0207: M257 scope — build budgets become a host-scoped gate

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/architecture.md` §13.5 (zero-to-first-pixel budgets), G23 (budgets)
- **Builds on:** ADR-0168 (M165: the budget ledger and its checker)
- **Companion checker:** `scripts/check_budgets.py` (+ `scripts/test_check_budgets.py`)
- **Companion suite:** `crates/alacer-testing/tests/m257_exit_criteria.rs`
- **Companion data:** `benchmarks/budgets.json`, `benchmarks/rig.json`

## Decision

M165 made every §13.5 budget a row with a host and a command, but the
checker could not express the gate the roadmap row asks for. Its only
strict switch, `--strict-host`, forced an over-target row to fail on *any*
host, which is the opposite of the host-scope rule it documents: a number
measured on an Apple M4 is not evidence about the declared 2-core Xeon rig.
M257 splits the two ideas:

- **`--host <fingerprint>`** selects the host whose §13.5 targets bind.
  It defaults to the declared rig in `benchmarks/rig.json` and is validated
  as the same 16-hex fingerprint `scripts/collect_rig.py` mints.
- **`--strict`** turns an over-target **hard** row into a failure *only*
  when that row was measured on the selected host. Without it every
  over-target row is advisory. `--strict-host` stays as an alias so the
  M165 documentation and hardware crons keep working.

The rule, in one sentence: **an over-target hard budget fails only in
`--strict` mode on the host that owns the target; on a foreign host it is
an advisory OVER and the exit code stays 0.** This is the same-host rule
`check_perf_contracts.py` applies to regression gates. `anchor` rows
(§13.5's approximate gallery numbers and the not-yet-budgeted startup) are
always advisory. The script always prints every over-target row as `OVER`
in its table, whatever the mode; the notes say why it did or did not bind.

Schema failures always fail: a ledger that cannot be read is not a host
question. Exit codes stay 0 = valid and no binding budget exceeded, 1 = any
failure, 2 = missing or invalid data.

The CI job (written here, not in `.github/workflows/ci.yml`, which is out of
this milestone's scope) runs the advisory pass everywhere and the strict
pass only where the declared rig is the runner:

```yaml
  budgets:
    name: budgets (G23, advisory)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: python3 scripts/check_budgets.py

  budgets-rig:
    name: budgets (G23, strict on the declared rig)
    # The self-hosted runner labelled as benchmarks/rig.json's host
    # (Linux x86_64, 2-core Xeon). Strict binds only there.
    runs-on: [self-hosted, linux, x64, alacer-rig]
    steps:
      - uses: actions/checkout@v4
      - run: python3 scripts/check_budgets.py --strict
```

## Host scope

The §13.5 targets belong to the declared rig (`ee37c3efc5995352`, Linux
x86_64, 2-core Xeon, no GPU). This milestone was executed on Apple Silicon
(`7318e385163e60b2`, Apple M4, 10 cores, macOS 26.6.2). Every number below
is labelled with that host. None of them is the rig's number, and none of
them moves a target.

## The measured table (Apple M4, `7318e385163e60b2`)

| Budget | §13.5 target | M165 recorded | M257 re-measured | Verdict |
|---|---|---|---|---|
| Cold build, counter | < 60 s | 113 s | **84.1 s** wall (`user 183 s`, 10 cores) | over, 1.40× |
| Incremental rebuild (leaf edit) | < 1 s | 21.57 s | **23.49 s** wall | over, ~23× |
| Stripped binary | < 10 MB | 10.29 MB | **10,465,056 B = 10.47 MB = 9.98 MiB** | over by 4.7% decimal, under 10 MiB |
| Idle RSS | < 40 MB | 40.52 MB | not re-measured (probe unchanged) | M165: over by 1.3% decimal, under binary |
| Startup to first frame | none declared | 37.22 ms | not re-measured | evidence, no gate |
| Counter example | ~ 30 LOC | 43 | unchanged | anchor, over |
| Todo example | ~ 70 LOC | 243 | unchanged | anchor, over |
| W4 input-to-paint p99 | ≤ 16.67 ms | UNMEASURED | unchanged | M252 owns it |

The MB rows are a knife-edge: §13.5 writes `MB`; read decimal both are a
hair over, read binary both are under. The ledger keeps the decimal
reading (the strict one) and records the MiB equivalence.

## Why the numbers exceed: build analysis

A cold `cargo build --release -p alacer --example counter --timings` into a
fresh target directory on this host took **84.1 s** wall and produced 302
compile units totalling **652 s** of unit time: **105.1 s in the workspace
(16%) and 546.9 s in dependencies (84%)**. Ten cores turn that into 84 s;
the declared rig has two. The cold build is a dependency build.

Top units by compile time (cold, this host):

| Unit | Unit time | Unit | Unit time |
|---|---|---|---|
| `objc2-app-kit` | 16.24 s | `accesskit_winit` | 11.91 s |
| `wgpu-core` | 15.75 s | `naga` | 11.63 s |
| `alacer-layout` | 14.37 s | `serde_core` | 11.30 s |
| `alacer-inspect` | 14.00 s | `image` | 11.13 s |
| `alacer-text` | 13.55 s | `icu_plurals_data` | 10.99 s |
| `alacer` | 13.02 s | `serde` | 10.71 s |
| `dhat` | 12.56 s | `icu_calendar_data` | 10.47 s |
| `alacer-widgets` | 12.15 s | `serde_json` | 9.95 s |
| `softbuffer` | 11.96 s | `moxcms` | 9.74 s |

Two dependency facts stand out:

- **`alacer-testing` is a normal dependency of the `alacer` facade**, and it
  pulls `dhat` (12.56 s) into every example build. This is test tooling in
  the shipped graph.
- **Backend selection does not trim the graph.** Building with
  `--no-default-features --features backend-softbuffer` still links `wgpu`:
  `alacer` depends on `alacer-platform` without `default-features = false`,
  so the platform's default `backend-wgpu` stays on. The build was faster
  (22.4 s with a warm shared graph) but the binary was still 10.47 MB.

The incremental number is a relink, not a recompile: a one-line edit to
`crates/alacer-widgets/src/label.rs` rebuilt four crates and relinked in
23.49 s. Thin LTO over a 10 MB image dominates; §13.5's own anchor already
says "ThinLink-style object patching if needed".

## Why the numbers exceed: binary-size analysis

Each variant is one full release build of the same counter example on this
host, changing one knob at a time. Baseline profile: `lto = "thin"`,
`codegen-units = 1`, `strip = "symbols"`, default `opt-level = 3`.

| Variant | Bytes | MB (10^6) | Delta vs baseline | Build wall |
|---|---|---|---|---|
| Baseline | 10,465,056 | 10.47 | — | 84.1 s |
| `opt-level = "z"` | 9,094,928 | 9.09 | −13.1% | 67.9 s |
| `panic = "abort"` | 9,487,904 | 9.49 | −9.3% | 93.0 s |
| `lto = "fat"` | 9,350,160 | 9.35 | −10.7% | 126.9 s |
| `codegen-units = 16` | 11,728,592 | 11.73 | +12.1% | 80.3 s |
| `--no-default-features --features backend-softbuffer` | 10,465,056 | 10.47 | 0% | 22.4 s |

So the binary *is* reducible below 10 MB by profile alone, but every lever
that does it trades runtime: `opt-level = "z"`, `panic = "abort"` and fat
LTO all change generated code, and **their runtime impact is UNMEASURED
here**. `codegen-units = 1` is worth ~1.3 MB and already costs build time;
going back to 16 would buy build time and spend the size budget. Backend
selection is not a lever today because of the feature-unification finding
above.

## Recommended §13.5 actions

1. **Trim the shipped dependency graph first** (helps both size and build):
   move `alacer-testing`/`dhat` out of the facade's normal dependencies, and
   set `default-features = false` on the facade's `alacer-platform`
   dependency so `backend-softbuffer` really drops `wgpu`/`naga`. Re-measure
   size and cold build after each.
2. **Then re-declare or re-scope the build budgets.** 84 s cold on a 10-core
   M4 means `< 60 s` on a 2-core Xeon is not reachable by workspace tuning
   alone; `< 1 s` incremental is not reachable with thin-LTO relinking. Either
   §13.5 is re-declared with a host-scoped number, or the roadmap commits to
   ThinLink-style patching / a no-LTO incremental profile. Do not move the
   target silently.
3. **Do not change the production profile without a paired runtime
   measurement.** If size must go below 10 MB, measure `opt-level = "z"` (or
   `panic = "abort"`, or fat LTO) against the W1–W5 corpus before adopting
   it; the size table above is only half the trade.
4. **Measure the declared rig before calling any hard row green.** Until
   `--strict` runs on `ee37c3efc5995352`, every §13.5 number is host-scoped
   evidence, and the ledger says so.

## Consequences

- The gate is now expressible: `--strict` on the rig is blocking,
  everywhere else is advisory, and a foreign host can never fail a build by
  being fast or slow.
- `--host` makes a hardware cron or a maintainer machine able to opt into
  its own targets without editing `rig.json`.
- The size/build findings are recorded with their host; the ledger's
  numbers are unchanged, and no §13.5 target was moved.
- **Not done here.** No production-profile change, no dependency-graph
  change, no CI workflow edit (the job above is for the maintainer), and no
  re-measurement of idle RSS, startup or W4.
