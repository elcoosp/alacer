# ADR-0184: M174 scope — `rsx_reconcile` hardened: random keyed trees against the rebuild oracle

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M174 (release train R0)
- **Builds on:** ADR-0165 (the M160 fuzz scaffold and the `rsx_reconcile` target)
- **Companion suite:** `crates/alacer-testing/tests/m174_exit_criteria.rs`
- **Companion oracle:** `crates/alacer-testing/src/rsx_seed.rs`
- **Fuzz crate:** `fuzz/` (`fuzz_targets/rsx_reconcile.rs`)

## Decision

M160 landed the target over a churn script whose children were all keyed and
unique, one nesting level deep (`row` grandchildren). That shape exercised the
LIS path but not the tree the reconciler actually owns: arbitrary keyed
nesting, duplicate keys, empty and one-element lists, and mutations that
interleave inserts, removes, moves, reorders, element swaps and text changes at
any depth. M174 hardens the decoder and the oracle; the target keeps its name
and G14 keeps running it.

**The decoder** (`alacer_testing::rsx_seed`) now builds bounded random keyed
trees:

- the opening list recursively decodes keyed elements, each with its own kind,
  text and keyed children, up to `MAX_DEPTH` (4), `MAX_NODES` (24) and
  `MAX_CHILDREN` (12) per list;
- keys are assigned densely, so sibling lists are unique by construction;
- each following four-byte step reaches a sibling list up to three keyed
  levels down and applies one of eight operations: insert, remove, move,
  replace the element, rewrite the text, rotate, deliberately duplicate a key,
  or swap two elements;
- frames are capped at `MAX_FRAMES` (10), the node budget is re-checked on
  every insert, and the byte reader never runs past its payload, so a short or
  adversarial input decodes a smaller program instead of looping.

**The oracle** asserts, on every accepted frame, that the incrementally
patched tree equals a full rebuild of the same view: the canonicalized a11y
snapshot (structure, order, identity, props and the words they carry;
geometry excluded as in ADR-0165) is identical, and
`apply(old, reconcile(old, new)) == new` holds at every nested sibling list,
including the lists of inserted children (a reconcile from the empty list).
The keyed sibling order is the `apply` result itself, so a reorder that the
patch fails to follow is a divergence, not a tolerance.

**The documented refusal.** A repeated key in one sibling list is the keyed
contract's one ill-formed shape. `alacer_view::reconcile_checked` is the new
non-panicking door beside `reconcile`: it returns
`ReconcileRefusal::DuplicateKey { key, first, second }` instead of tripping
the debug assertion the infallible door keeps (and the existing
`duplicate_keys_violate_the_keyed_contract` test still pins). The oracle walks
every sibling list through that door; a refused frame is recorded in
`ReconcileEvidence::refused`, its named path is checked, and it is skipped
without patching. It is never silently dropped, and the fuzz target never
reaches a panic for it. Empty and one-element lists are asserted to reconcile
exactly, both at the keyed-ops level and through the real pipeline.

**The corpus** keeps its provenance: one `ARX1` seed per blessed M1 scenario,
the scenario name folded by FNV-1a (M160's rule). The same bytes now decode
into richer programs, so the corpus exercises the hardened decoder without a
new naming scheme.

**The CI gate (G14).** The target keeps its name (`rsx_reconcile`) and the
existing G14 job already runs it; no workflow file changes. The job's contract
is unchanged: 60 seconds, no crash.

## Consequences

- A duplicate key is now a first-class, named outcome: the fuzz target treats
  it as a refusal, and the exit suite asserts the name and the path at the
  root, nested and deeply nested lists.
- The decoder's bounds are one place (`MAX_DEPTH`, `MAX_NODES`,
  `MAX_CHILDREN`, `MAX_FRAMES`), so extending the shape is a constant change
  the oracle immediately covers.
- A new step operation is a coordinated change by construction: the decoder's
  `apply_step` arm and the keyed contract in the same module must agree.
- **Not done here.** No CI workflow edit. No ratchet or status update. No
  geometry oracle (M170 owns bounds). No change to the infallible
  `reconcile` contract: the debug assertion stays, and `ViewRoot::update`
  keeps its documented panic for a caller that hands it a duplicate-key list;
  this milestone's decoder and oracle simply never do.
