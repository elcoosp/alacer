# ADR-0178: M177 scope — mutation sampling: the tests are judged, not the tree

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M177 (mutation sampling)
- **Depends on:** M159 (the coverage baseline, ADR-0155)
- **Companion config:** `.cargo/mutants.toml`
- **Companion log:** `docs/production/mutants.md` (the triage)
- **Companion suite:** `crates/alacer-testing/tests/m177_exit_criteria.rs`
- **Lane:** a weekly scheduled workflow job (the YAML lands with the milestone
  report; `ci.yml` is owned by the CI milestone, never edited here)

## Context

Coverage counts the lines the suite *executes*; it says nothing about
whether executing them would notice a change. A line can run on every
test and still be asserted on by none: the `>=` that becomes `>` in a
ring-eviction branch, the `|=` that becomes `&=` where masks merge, the
`!` deleted from a `contains_key` guard in the keyed diff. Those are the
defects that survive a green suite, and the roadmap's robustness bullet
(§1) asks for mutation sampling beside fuzz, proptest and the coverage
ratchet for exactly that reason.

Mutation testing is also the most expensive gate in the set: each mutant
is a recompile plus a test run. Sampling the whole 172k-line workspace
would be a nightly job measured in hours and would drown the triage in
mutants in code no one is changing. The milestone therefore scopes the
lane to the three files where a silent mutant is a semantic defect rather
than a missed label, and treats the survivor list as a work queue for
tests, not as a scoreboard.

## Decision

- **Scope (`.cargo/mutants.toml`).** `examine_globs` names exactly three
  files: `crates/alacer-core/src/mask.rs` (the one currency of change,
  A1: the propagation table and the layout/a11y predicates every pass
  consumes), `crates/alacer-core/src/flux.rs` (the mask bridge over
  `reactive_graph`: queue merge, counters, causal rings, batch contract)
  and `crates/alacer-view/src/lib.rs` (the keyed diff: peel, key map, LIS,
  apply). `exclude_re` drops the `batch_test_lock` mutants: that helper
  serializes the *suite* against `reactive_graph`'s process-global batch
  state and has no runtime caller, so its mutants are triaged by the tests
  holding the guard, not by its body.
- **Tests per mutant.** `test_workspace = false`: the mutated package's
  own suite judges the mutant. A mask/flux mutant answers to alacer-core,
  a diff mutant to alacer-view.
- **Documented timeout.** `timeout_multiplier = 3.0`,
  `minimum_test_timeout = 180`, `build_timeout_multiplier = 3.0`: the
  baseline suite is ~15 s for alacer-core, so every cargo command gets
  `max(3 × baseline, 180 s)`. A mutant that hangs (an effect that never
  settles) is caught by timeout, never an infinite lane.
- **Honest builds.** `cap_lints = true`: the workspace denies
  `missing_docs` and pedantic clippy warnings, and a mutant failing on a
  warning it introduced is not a meaningful "unviable".
- **The invocation.** `cargo mutants -p alacer-core -p alacer-view
  --jobs 6`. 125 mutants are generated at this cut.
- **Triage is the deliverable.** Every survivor gets one verdict in
  `docs/production/mutants.md`: `killed-by-new-test` (a test was added, in
  the owning crate or in `alacer-testing`), `equivalent` (with the
  argument for why no test can distinguish it), or `unacceptable` (a real
  gap, fixed in the source). A survivor left unlisted is a failing exit
  criterion: the totals line and the table must agree.
- **The weekly lane.** A scheduled workflow runs the same invocation and
  uploads `mutants.out` as an artifact; it is not a per-PR gate (the cost
  would punish every push for a sample that changes slowly).

## Consequences

- A green mutation lane is evidence about the *tests*, which coverage
  cannot give: the suite is sampled where it must notice changes.
- The scope is three files, deliberately. Widening it is a ratchet move:
  add a file to `examine_globs`, triage its survivors in the same commit,
  and let the lane's runtime grow knowingly.
- A survivor is a finding with a forced verdict. `equivalent` verdicts
  carry their argument in the log, so a later reader can disagree with
  the argument instead of re-deriving it.
- **Not done here.** No per-PR mutation gate; no mutation score floor
  (the survivor list is ratcheted by triage, not by a percentage that
  rewards deleting mutants); no HTML report; `mount.rs`'s tree reconciler
  is outside the sample (its keyed children route through the sampled
  `lib.rs` pipeline).
