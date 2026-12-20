# Mutation sampling (M177)

Mutation testing answers the question coverage cannot: *would the suite
notice if this line changed?* Each mutant is one small source change that
the tests must kill by failing. A survivor is a finding: either the suite
is weak there (add a test), or the mutant is behaviourally equivalent to
the original (argue it), or the code is wrong (fix it).

The lane is scoped, not workspace-wide: mutation testing recompiles and
reruns the suite per mutant. The sample is the three files where a silent
mutant is a semantic defect rather than a missed label.

## The lane

- Configuration: `.cargo/mutants.toml` (scope, exclusions, timeout policy).
- Tool: `cargo-mutants 27.1.0`.
- Exact invocation:

  ```sh
  cargo mutants -p alacer-core -p alacer-view --jobs 6
  ```

- Timeout: `timeout_multiplier = 3.0`, `minimum_test_timeout = 180`,
  `build_timeout_multiplier = 3.0` (the baseline is ~15 s for
  alacer-core, so every cargo command gets `max(3 × baseline, 180 s)`).
- Tests per mutant: the mutated package's own suite (`test_workspace =
  false`).

## The run (2026-12-20)

Recorded on the M177 host against this branch, after the first sample's
survivors were triaged into tests:

```
mutants: 125
caught: 91
unviable: 29
survived: 4
timeout: 1
```

`unviable` mutants did not compile (e.g. a replacement that needs a trait
the type does not have); they say nothing about the tests. The timeout is
the `prefix *= 1` mutant: it never advances the loop index, so the suite
hangs and the 180 s timeout detects it. `cargo-mutants` reports a timeout
as a non-zero exit, so it is excluded from the weekly lane (below) rather
than left to keep the lane permanently red.

The first sample, before triage, generated the same 125 mutants and
missed 28 (19 in `flux.rs`, 1 in `mask.rs`, 8 in `alacer-view/src/lib.rs`).
24 of those are now killed by the tests listed below; the remaining 4 are
the equivalent mutants in the table.

## Survivor triage

Every survivor from the recorded run, with its verdict:

| mutant | verdict | resolution |
|--------|---------|------------|
| `crates/alacer-view/src/lib.rs:89:18: replace < with > in reconcile` | equivalent | The prefix peel is an optimization: prefix keys occupy the first p positions of `new`, so every LIS includes them in order and `apply` returns the same list with or without the peel; only op ordering differs, and the move count is unchanged because LIS length equals p + LIS(rest). |
| `crates/alacer-view/src/lib.rs:89:40: replace < with > in reconcile` | equivalent | Same argument for the `prefix < new.len()` bound: disabling the prefix loop leaves the general keyed diff, whose LIS keeps the prefix run and places moves at their global `new` indices. |
| `crates/alacer-view/src/lib.rs:95:22: replace > with < in reconcile` | equivalent | The suffix peel is an optimization for the same reason: suffix keys hold the largest `new` positions, in order, so their keeps/moves place at the correct final indices either way. |
| `crates/alacer-view/src/lib.rs:95:45: replace > with < in reconcile` | equivalent | Same argument for the `suffix_new > prefix` bound: skipping the suffix shrink only moves the same keys through the middle, with identical final indices. |

The four equivalent mutants are excluded by exact name in `.cargo/mutants.toml`
(one expression can carry several replacement mutants, so the exclusions name
the replacement, not just the line). The `prefix *= 1` timeout is excluded
there too. After the exclusions the lane generates 120 mutants and is green:

```
120 mutants tested in 3m: 91 caught, 29 unviable
```

so the weekly job's exit code (0) stays meaningful.

## Tests added

Each kills at least one mutant from the pre-triage list; none weakens an
existing test.

- `crates/alacer-core/src/mask.rs`:
  `predicates_partition_the_flags` now asserts the predicates are exact
  (`PAINT`/`A11Y`/`FOCUS` do not force layout, `PAINT`/`LAYOUT`/`FOCUS` do
  not force a11y), killing `forces_a11y -> true`.
- `crates/alacer-core/src/flux.rs`:
  - `render_binding_set_overwrites_the_slot` (kills `RenderBinding::set -> ()`;
    the existing test only exercised the effect's direct guard write),
  - `causal_capture_toggles_and_records_nothing_while_off` (kills
    `set_causal_capture -> ()`, `causal_capture_enabled -> true/false`, and the
    `&& -> ||` that would record activations while capture is off),
  - `edge_table_lists_registered_bindings_in_id_order` (kills the `register`
    mutants and `edge_table -> vec![]`),
  - `writer_records_provenance_tagged_writes_in_sequence` (kills
    `FluxWriter::write -> ()`, `Flux::write -> ()`, and the `write_sequence`
    arithmetic),
  - `the_causal_rings_evict_the_oldest_at_capacity` (kills both ring
    `>= -> <` mutants, the `record_* -> ()` mutants and `drain_ring -> vec![]`).
- `crates/alacer-view/src/lib.rs`:
  - `duplicate_keys_violate_the_keyed_contract` (kills `unique -> true`; the
    debug assertion is the keyed contract),
  - `lis_returns_a_maximal_strictly_increasing_run` (exhaustive over short
    sequences: kills the tail-parent `- -> +` / `- -> /` mutants and the
    `pos > 0` mutant by checking maximality and strictness, not just "some
    subsequence"),
  - `peel_around_a_reordered_middle_still_applies_to_the_rebuild` (pins the
    peel's index agreement on cases the random churn test does not reach).

## The weekly lane

The lane is a scheduled workflow, not a per-PR gate: the sample changes
slowly and a full run is minutes of compute. The YAML is delivered with the
milestone report rather than edited into `.github/workflows/ci.yml` (owned
by the CI milestone): a weekly `cron`, the scoped invocation above with
`continue-on-error: false`, and `mutants.out` uploaded as an artifact
(always, so a red lane still ships its report).
