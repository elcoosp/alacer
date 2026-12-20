# ADR-0168: M165 scope — budget truth: the §13.5 ledger, measured or labelled

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/architecture.md` §13.5 (zero-to-first-pixel budgets), G23 (budgets)
- **Companion data:** `benchmarks/budgets.json`
- **Companion checker:** `scripts/check_budgets.py` (+ `scripts/test_check_budgets.py`)
- **Companion suite:** `crates/alacer-testing/tests/m165_exit_criteria.rs`
- **Companion probe:** `crates/alacer/examples/budget_probe.rs`

## Decision

§13.5 has published the budgets a user feels before the first pixel since
the architecture was ratified: cold build < 60 s, incremental rebuild < 1 s,
stripped binary < 10 MB, idle RSS < 40 MB, the example gallery's line
anchors. They were prose. `benchmarks/contracts.json` gates W1–W5 and the
per-case medians; it carries no build, binary, RSS or startup budget, so no
CI job could say whether a change spent one, and the truth ledger records
exactly that gap ("No W4/startup/build/binary/RSS budgets"). M165 lands the
ledger and its checker:

- **`benchmarks/budgets.json`** — one row per §13.5 budget plus the two G23
  names beside them (startup-to-first-frame, W4). Each row carries `id`,
  `target` (§13.5's number and unit, or `null` where none is declared yet),
  `unit`, `value` or `null`, `host` (the 16-hex fingerprint
  `scripts/collect_rig.py` mints), `command`, `status`
  (`measured` | `unmeasured`), `enforcement` (`hard` | `anchor`), `cite`,
  `reason` when unmeasured, and a `detail` for the context one number
  cannot carry.
- **`scripts/check_budgets.py`** (G23) — validates the schema, requires
  every §13.5 id exactly once with its canonical unit and enforcement
  class, requires measured rows to carry value + host + command and
  unmeasured rows to carry a reason, and fails when a measured hard budget
  exceeds its target **on the host that owns the target**.
- **`crates/alacer-testing/tests/m165_exit_criteria.rs`** — the ledger's
  schema test, in the m-suite shape: it parses the committed JSON from the
  workspace root, pins the id set, the units, the evidence/label rule, the
  sanity bounds, and that the targets still equal §13.5's numbers.
- **`crates/alacer/examples/budget_probe.rs`** — the headless production
  pipeline mounted, settled, timed to the first idle frame, then idling so
  an external sampler can read RSS.

**Host scope is the decision's centre.** §13.5's numbers are the declared
benchmark rig's (`benchmarks/rig.json`: Linux x86_64, 2-core Xeon, no GPU).
M165 was executed on an Apple Silicon macOS host instead (Apple M4, 10
cores, fingerprint `7318e385163e60b2`). Absolute seconds, megabytes and
milliseconds do not travel between silicon, so:

- every row is labelled with the host that measured it;
- an over-target hard row on a foreign host is an **advisory OVER**, not a
  failure — exactly the `same-host` rule `check_perf_contracts.py` already
  applies to its regression gates; `--strict-host` makes it a failure for
  the declared rig and hardware crons;
- `anchor` rows (§13.5's `~ 30 LOC` and the not-yet-budgeted startup) are
  always reported, never failed.

## The measured truth on this host (Apple M4)

| Budget | §13.5 target | Measured here | Verdict |
|---|---|---|---|
| Cold build, counter example | < 60 s | 113 s | over, 1.9× |
| Incremental rebuild (leaf edit) | < 1 s | 21.57 s (median of 19.71 / 21.57 / 33.32) | over, ~22× |
| Stripped binary | < 10 MB | 10,293,272 B = 10.29 MB (9.82 MiB) | over by 2.9% decimal, under binary |
| Idle RSS | < 40 MB | 39,568 KiB = 38.64 MiB = 40.52 MB | over by 1.3% decimal, under binary |
| Startup to first frame | none declared | 37.22 ms (median of 5) | evidence, no gate |
| Counter example | ~ 30 LOC | 43 code lines | anchor, over |
| Todo example | ~ 70 LOC | 243 code lines | anchor, over |
| W4 input-to-paint p99 | ≤ 16.67 ms | UNMEASURED | no W4 corpus case; M252 owns it |

The MB rows are the honest knife-edge: §13.5 writes `MB`, read decimal both
are a hair over, read binary both are under. The ledger records the decimal
reading (the strict one) and the MiB equivalence in `detail`.

## Consequences

- A budget is now a row: changing one is a diff with a host and a command
  beside it, and a new §13.5 budget is a row the checker requires.
- The cold build and incremental numbers are the first evidence that the
  §13.5 targets do not hold on a fast Apple Silicon host, not just a
  constrained rig: the thin-LTO relink dominates the incremental budget.
  That is a finding for M257/M258 to act on (or to re-declare), never a
  reason to move the target.
- `check_budgets.py` is advisory in CI until the declared rig measures the
  hard rows (the G23 rollout M257 owns); it fails today only with
  `--strict-host`.

## Not done here

- No CI workflow edit: the "budgets (G23, M165)" job is written in the
  milestone report for the maintainer to add (`.github/workflows/ci.yml`
  is out of this milestone's scope).
- No W4 measurement and no startup budget number: both are M252/M256.
- No cold-build or RSS optimization: the numbers are recorded as measured;
  spending them is the follow-up rows' work.
- The probe is the headless software-raster path; a windowed GPU context
  would add its own RSS and startup cost, unmeasured here.
