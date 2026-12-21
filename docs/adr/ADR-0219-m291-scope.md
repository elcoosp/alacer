# ADR-0219: M291 scope — the tutorial series: four chapters, one checked progression

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M291
- **Builds on:** ADR-0214 (M290: the book split)
- **Inputs:** `docs/architecture.md` §13.5 (zero-to-first-pixel budgets), §13.6 (docs and migration), §18; ADR-6 (the scheduling contract); ADR-10 (testing)
- **Companion suite:** `crates/alacer-testing/tests/m291_exit_criteria.rs`
- **Companion gate:** `scripts/check_book_links.py` (+ `scripts/test_check_book_links.py`)

## Context

M290 opened the book with three tutorial chapters beside the concepts, but
they were tours, not a series: each one stood alone, none stated what you
would build or what to try next, and nothing checked that the code in the
prose still matched the examples it described. Two failure modes were
already visible:

- **Drift.** A tutorial that copies an example's code is a second copy of
  it. The example moves, the chapter does not, and the reader compiles
  something that no longer exists.
- **Lying about output.** A chapter that prints `counter: 1` because the
  author saw `1` once is a claim the reader cannot reproduce. A clock, a
  GPU, or a thread order makes most output non-deterministic; asserting all
  of it would be dishonest, asserting none of it leaves the code untested
  at run time.

The chapter also had no ending: the series stopped at the dashboard and
never answered "how do I ship this?". The repository has a real answer
today (a release-profile build) and a lot of future rows (a release
runbook, a macOS bundle, Linux packaging, a Windows installer). A shipping
chapter that invented `cargo bundle` would be worse than no chapter.

## Decision

### The series

Four chapters, in reading order, each one a rung:

```text
counter → todo → dashboard → shipping
```

Every chapter has the same five parts: **Goal** (what you build and why),
**The code**, **What happened in the pipeline** (the pass narrative; the
shipping chapter tells the build/packaging story instead), **Exercise**
(one change the reader makes), and **Next** (the forward link). The chain
is the book's only ordering statement besides `SUMMARY.md`.

### The code is the example

- `counter.md` carries the counter example verbatim except its module doc
  comment, and says so ("a marked subset").
- `todo.md` and `dashboard.md` carry marked subsets of the 299-line and
  564-line examples; the marker names what was left out and links the full
  example. The subset is still real, compiling code, not pseudo-code.
- Every chapter links `crates/alacer/examples/<name>.rs`, and the suite
  checks the file exists.

### Doc-extracted tests

`scripts/check_book_links.py` already compiles every `rust` fence in a
throwaway cargo project. M291 adds one convention on top:

- A line `// => <text>` inside a `rust` fence marks the block **runnable**:
  the block is also written as a binary, run, and `<text>` must match one of
  its stdout lines (trimmed).
- Only deterministic output is marked. Today that is one line, the
  dashboard's `four dashboard frames driven`; the todo chapter's
  `NodeId` debug print is deliberately left unasserted, and anything a
  clock, a GPU, or a thread order decides is not marked.
- The `rust,ignore` rule is unchanged and still requires
  `// ignore: <reason>`; an ignored fence may not carry `// =>` markers.
- The pure planning (`expected_outputs`, unit planning, binary emission)
  is unit-tested in `scripts/test_check_book_links.py`; the cargo run is the
  integration gate.

### Shipping: only what exists

The shipping chapter shows only commands the repository itself uses:
`cargo run -p alacer --example counter` and
`cargo build --release -p alacer --examples` (the release workflow's
command). It quotes the workspace's `[profile.release]`, points at the
§13.5 budgets, and describes packaging as three separate things:

- **crates.io pre-flight:** `scripts/check_publish.py` (exists).
- **The release runbook:** `docs/production/release.md` is roadmap row
  M204 and does not exist yet; the chapter says so and links the roadmap.
- **Per-platform installers:** macOS bundle M224, Linux packaging M216,
  Windows installer M236 — all future rows, each linked to the roadmap,
  each described as "not wired today". No command is invented.

### The suite's five contracts

`crates/alacer-testing/tests/m291_exit_criteria.rs` asserts:

1. the four chapters exist and `SUMMARY.md` lists them in order;
2. each chapter links a real example file;
3. every Rust fence is either compiled or `rust,ignore` with a documented
   reason (and no ignored fence asserts output);
4. the progression is a chain: goal, exercise, pipeline narrative, forward
   link;
5. shipping invents no command: each `cargo <sub>` appears in the
   repository's own command surfaces, each `--example` names a real example,
   each `-p` names a real crate.

## Consequences

- A renamed chapter breaks the SUMMARY test, a moving example breaks the
  grounding test, a stale code block breaks the compile gate, a wrong
  output line breaks the run gate, and a made-up shipping command breaks
  the suite.
- Adding a rung is a two-file act (`SUMMARY.md` + the chapter) plus, if it
  asserts output, one `// =>` line.
- The series stops where the repository stops: terminal binaries today,
  installers when their rows land. The roadmap is the single place the
  promise lives.
- **Not done here.** No per-widget reference (M292), no concept guide
  (M293), no cookbook (M294), no migration refresh (M295), no demo assets
  (M296), no hosted book (M300), no release runbook (M204), no macOS
  bundle (M224), no Linux packaging (M216), no Windows installer (M236).
  The dashboard chapter shows a subset, not the full 564-line demo.
