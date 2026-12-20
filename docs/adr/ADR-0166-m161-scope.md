# ADR-0166: M161 scope — property tests for the mask algebra and the keyed diff

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M161
- **Companion suite:** `crates/alacer-testing/tests/m161_exit_criteria.rs`
- **Adopted core:** `proptest` 1.12.0 (dev-dependency only)

## Context

Two of the tree's smallest, most load-bearing contracts are algebraic, and
both were only proven by example. `Change` (`alacer-core/src/mask.rs`) is the
one currency of change (axiom A1): every pass combines per-node masks with
union and intersection, and a mistaken law would surface as a missed layout
or a stale a11y node, not as a failed assertion. The keyed diff
(`alacer-view/src/lib.rs`, §6.2) claims a *minimal* move set, but the claim
was checked on rotations and swaps a human thought of; the existing random
churn test checks only that the result equals a rebuild, never that the move
count is minimal.

Hand-picked cases cannot establish "for all masks" or "for all keyed
lists", and when one fails they do not hand back the smallest failing input.
The roadmap's robustness exit (§7) names proptest as the adopted core for
exactly this, and `proptest` is the proven generate-and-shrink engine (A2:
adopt, do not write our own generator). It is a test-only dependency: it
never enters a shipped binary or the crate DAG's runtime edges.

## Decision

Add `proptest = "1.12.0"` to `[workspace.dependencies]` and as a
`[dev-dependencies]` of `alacer-testing` (the only crate that uses it; the
milestone's assigned crates, core and view, are exercised through it, not
modified). One integration suite,
`crates/alacer-testing/tests/m161_exit_criteria.rs`, is both the M161 exit
criterion and the property suite.

**Mask algebra.** The strategy is `any::<u8>()` truncated to the declared
flags, which reaches all 32 valid `Change` values including `empty` and
`ALL`. The laws pinned are the ones consumers actually use:

- `a | b` is a superset of both `a` and `b`; `a & b` is a subset of both.
- Idempotence: `a | a == a` and `a & a == a`.
- Conservation at the bit level: `(a | b).bits() == a.bits() | b.bits()` and
  `(a & b).bits() == a.bits() & b.bits()`; a mask and its complement are
  disjoint (`(a & !a).bits() == 0`).
- Commutativity and associativity of both operations.
- Identities and annihilators: `a | empty == a`, `a & ALL == a`,
  `a | ALL == ALL`, `a & empty == empty`.
- Distributivity (the lattice laws): `a & (b | c) == (a & b) | (a & c)` and
  `a | (b & c) == (a | b) & (a | c)`.

**Keyed-diff minimality.** The strategy generates old and new keyed child
lists independently: unique keys (the keyed contract) drawn from a 16-key
pool, up to 9 long, so the pair naturally exercises inserts, removals,
reorders and untouched runs. For each pair the suite asserts:

- `apply(old, reconcile(old, new).ops) == new` — the ops reach the target
  order;
- the number of `Move` ops equals `retained - LIS`, where `retained` is the
  keys present in both lists (in old order), `LIS` is the length of a longest
  increasing subsequence of those keys' positions in the target, computed by
  a reference O(n²) dynamic program written in the test, independent of the
  crate's patience implementation. Prefix/suffix peeling can only extend the
  LIS (peeled keys sit at the smallest and largest target positions, already
  in order), so the equation holds for the whole diff;
- the number of `Insert` and `Remove` ops equals the key-set difference in
  each direction.

A supporting property checks that the crate's
`longest_increasing_subsequence` returns an actually increasing index
sequence whose length agrees with the reference program on arbitrary
(possibly repeated) values.

**Budget.** 256 cases per property by default, overridable with
`ALACER_PROPTEST_CASES` so CI can deepen a run without an edit. Shrinking is
left on (proptest's default): a failure reports the minimal counterexample,
not the first random one. No benchmark is added, so the corpus pin is
unchanged.

## Consequences

- The mask laws and the diff's minimality equation are now enforced for
  generated inputs; a regression in either is a shrunk counterexample in the
  test output.
- `proptest` is confined to dev-dependencies of `alacer-testing`: the
  shipped graph, the crate DAG and the public API are unchanged.
- Later proptest milestones (M169 geometry guards, M239 bidi) reuse the
  workspace entry and the same suite shape.
- **Not done here.** No property of the widget arena's mount path
  (`ViewRoot`), no proptest of layout or text, and no CI job of its own: the
  suite runs under the existing test gate. No new benchmark, no corpus
  change.
