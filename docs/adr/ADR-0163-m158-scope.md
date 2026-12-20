# ADR-0163: M158 scope — the ratchet: session state as a checked artifact

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §4, row M158 (gate G12)
- **Companion ratchet:** `docs/roadmap-production.toml`
- **Companion checker:** `scripts/check_ratchet.py`
- **Companion log:** `docs/production/STATUS.md`

## Context

`docs/roadmap-production.md` is 165 milestones across 14 release trains,
and a milestone session starts with no memory of the last one. Prose
tables cannot carry that state: nothing prevents two rows from claiming
the same id, a session from starting a row whose dependency is pending,
or a row from flipping to `done` with no evidence at all. The roadmap §4
therefore makes a machine-readable ratchet the single source of session
state, and G12 the gate that keeps it honest.

## Decision

`docs/roadmap-production.toml` holds one `[[milestone]]` table per
roadmap row (id, release, title, crates, deps, agent_days, kind, status,
evidence, corpus_added, adr, block) plus the schema version, the base
commit and the corpus pin. `scripts/check_ratchet.py` enforces:

1. the schema version, `base_commit` and `corpus_pin` are present;
2. ids are unique and match `M###`;
3. dependencies exist, are not self, and form an acyclic graph;
4. a row that is `in_progress` or `done` has every dependency `done`;
5. a `done` row carries non-empty evidence;
6. a `blocked` row carries the exact human/hardware ask in `block`;
7. the milestone id space is contiguous (every id from the first to the
   last row present exactly once), so the next pending block is always a
   contiguous run of rows; `blocked` rows are parked with an ask;
8. `corpus_pin` equals the benchmark corpus total in
   `benchmarks/baselines/baselines.json`.

`scripts/test_check_ratchet.py` is G12's tamper test: a minimal valid
ratchet, then one rule broken at a time, each tamper refused.
`docs/production/STATUS.md` is the append-only handoff log, one line per
landed row.

## Consequences

- A session resumes by reading the ratchet, not by re-auditing the tree.
- Starting work out of order or without evidence fails CI, not a review.
- The corpus pin ties the roadmap to the performance corpus: a new bench
  without a re-agreed pin fails G12 in the same commit.
- `blocked` is a first-class status with an owner-facing ask, so the
  human/hardware legs of the roadmap are visible instead of silently
  pending.
- The TOML was generated from the roadmap tables at the seed commit and is
  authoritative afterwards; the roadmap prose is the plan, the ratchet is
  the state.

## Amendment (2026-12-20): contiguity is the id space, not a status prefix

The first draft also required a status prefix (`done*`, at most one
`in_progress`, `pending*`). Parallel milestone sessions (a swarm on
independent rows, and the roadmap's own parallel R5/R6/R7 trains) make
several `in_progress` rows normal, and the prefix rule would forbid the
parallelism the dependency graph already governs. The rule is therefore:
the id space is contiguous (no missing milestones), and ordering is
enforced by the dependency DAG (a row starts only when every dependency is
`done`, and a chain runs one step at a time). The ratchet's `blocked`
status keeps human/hardware legs visible.
