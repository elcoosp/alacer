#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M161 exit-criteria integration tests (§7, ADR-0166): property tests.
//!
//! The hand-picked case proves a fact once; a property proves it for every
//! input a generator can reach, and shrinks a failure to the smallest input
//! that still fails. Two contracts are load-bearing enough to deserve that
//! treatment, and both are already decided in the tree:
//!
//! 1. **The mask algebra** (`alacer_core::mask::Change`, axiom A1). `Change`
//!    is a `bitflags` set, so its union/intersection are set operations by
//!    construction; the properties here pin the laws every consumer relies
//!    on when it combines invalidation masks: union is a superset of both
//!    operands, intersection a subset of both, both are idempotent,
//!    commutative and associative, `empty` and `ALL` are the identities and
//!    annihilators they should be, and the bit-level result is conserved
//!    (`(a | b).bits() == a.bits() | b.bits()`, `(a & b).bits() ==
//!    a.bits() & b.bits()`), so a disjoint pair intersects to no bits.
//!
//! 2. **Keyed-diff minimality** (`alacer_view::{reconcile, apply}`). The
//!    keyed pipeline peels the common prefix/suffix, maps the remaining keys
//!    and keeps a longest increasing subsequence of the survivors' target
//!    positions stable; every other survivor moves. "Minimal" is therefore
//!    not a vibe but an equation: the number of `Move` ops equals the number
//!    of retained keys minus the length of a longest increasing subsequence
//!    of their positions in the target (computed here by a reference
//!    implementation, independent of the crate's patience algorithm), and
//!    applying the ops reproduces the target exactly. Prefix/suffix peeling
//!    can only extend that LIS (peeled keys sit at the smallest and largest
//!    target positions, already in order), so the equation holds for the
//!    whole diff, not just the unpeeled middle.
//!
//! The strategies stay small on purpose: a `u8` already covers all 32 valid
//! `Change` masks, and short keyed lists (≤ 9 keys drawn from a 16-key pool)
//! reach every insert/remove/move shape while keeping 256 cases per property
//! fast. `ALACER_PROPTEST_CASES` deepens the run without a code change;
//! shrinking is left at proptest's default (on).

use alacer_core::mask::Change;
use alacer_view::{DiffOp, apply, longest_increasing_subsequence, reconcile};
use proptest::prelude::*;

/// The suite's case budget: 256 by default (proptest's own default), with a
/// harness knob so a deeper run is an environment variable, not an edit.
fn config() -> ProptestConfig {
    let cases = std::env::var("ALACER_PROPTEST_CASES")
        .ok()
        .and_then(|raw| raw.parse::<u32>().ok())
        .unwrap_or(256);
    ProptestConfig::with_cases(cases)
}

/// Every valid `Change` mask: a byte truncated to the five declared flags
/// covers all 32 combinations, including `empty` and `ALL`.
fn change() -> impl Strategy<Value = Change> {
    any::<u8>().prop_map(Change::from_bits_truncate)
}

/// A keyed child list: unique keys (the keyed contract, §6.2) drawn from a
/// small pool so independent old/new lists overlap, insert and remove.
fn keyed_list() -> impl Strategy<Value = Vec<u64>> {
    prop::collection::vec(0_u64..16, 0..10).prop_map(|keys| {
        let mut seen = std::collections::HashSet::new();
        keys.into_iter().filter(|key| seen.insert(*key)).collect()
    })
}

/// Reference longest strictly-increasing subsequence length: the O(n²)
/// definition itself (best run ending at each index), independent of the
/// crate's patience implementation.
fn reference_lis_len(values: &[usize]) -> usize {
    let mut best: Vec<usize> = Vec::with_capacity(values.len());
    for (index, &value) in values.iter().enumerate() {
        let run = values[..index]
            .iter()
            .zip(&best)
            .filter(|&(&earlier, _)| earlier < value)
            .map(|(_, &length)| length + 1)
            .max()
            .unwrap_or(1);
        best.push(run);
    }
    best.iter().copied().max().unwrap_or(0)
}

proptest! {
    #![proptest_config(config())]

    // --- The mask algebra (Change) ---------------------------------------

    /// A union carries every bit of either operand.
    #[test]
    fn union_is_a_superset_of_both(a in change(), b in change()) {
        let union = a | b;
        prop_assert!(union.contains(a), "{union:?} must contain {a:?}");
        prop_assert!(union.contains(b), "{union:?} must contain {b:?}");
    }

    /// An intersection carries only bits both operands carry.
    #[test]
    fn intersection_is_a_subset_of_both(a in change(), b in change()) {
        let intersection = a & b;
        prop_assert!(a.contains(intersection), "{a:?} must contain {intersection:?}");
        prop_assert!(b.contains(intersection), "{b:?} must contain {intersection:?}");
    }

    /// Combining a mask with itself changes nothing.
    #[test]
    fn union_and_intersection_are_idempotent(a in change()) {
        prop_assert_eq!(a | a, a);
        prop_assert_eq!(a & a, a);
    }

    /// The bit-level result is exactly the bit-level operation, and a mask
    /// disjoint from another shares no bits with it.
    #[test]
    fn bits_are_conserved(a in change(), b in change()) {
        prop_assert_eq!((a | b).bits(), a.bits() | b.bits());
        prop_assert_eq!((a & b).bits(), a.bits() & b.bits());
        prop_assert_eq!((a & !a).bits(), 0, "a mask and its complement are disjoint");
    }

    /// Order of operands never matters.
    #[test]
    fn union_and_intersection_commute(a in change(), b in change()) {
        prop_assert_eq!(a | b, b | a);
        prop_assert_eq!(a & b, b & a);
    }

    /// Grouping never matters.
    #[test]
    fn union_and_intersection_associate(a in change(), b in change(), c in change()) {
        prop_assert_eq!((a | b) | c, a | (b | c));
        prop_assert_eq!((a & b) & c, a & (b & c));
    }

    /// `empty` is the union identity and the intersection annihilator;
    /// `ALL` is the intersection identity and the union annihilator.
    #[test]
    fn empty_and_all_are_the_identities(a in change()) {
        prop_assert_eq!(a | Change::empty(), a);
        prop_assert_eq!(a & Change::ALL, a);
        prop_assert_eq!(a | Change::ALL, Change::ALL);
        prop_assert_eq!(a & Change::empty(), Change::empty());
    }

    /// The two operations distribute over each other (the lattice laws).
    #[test]
    fn union_and_intersection_distribute(a in change(), b in change(), c in change()) {
        prop_assert_eq!(a & (b | c), (a & b) | (a & c));
        prop_assert_eq!(a | (b & c), (a | b) & (a | c));
    }

    // --- The keyed diff (reconcile/apply) ---------------------------------

    /// The crate's patience LIS agrees with the definition on length, for
    /// arbitrary (possibly repeated) values.
    #[test]
    fn crate_lis_matches_the_reference(values in prop::collection::vec(0_usize..12, 0..24)) {
        let indices = longest_increasing_subsequence(&values);
        prop_assert_eq!(indices.len(), reference_lis_len(&values));
        // The returned indices really are an increasing subsequence.
        for pair in indices.windows(2) {
            prop_assert!(pair[0] < pair[1], "indices ascend: {indices:?}");
            prop_assert!(values[pair[0]] < values[pair[1]], "values ascend: {values:?}");
        }
    }

    /// The ops transform `old` into `new`, and the move count is exactly the
    /// complement of the retained keys' LIS.
    #[test]
    fn keyed_diff_moves_the_complement_of_the_lis(old in keyed_list(), new in keyed_list()) {
        let result = reconcile(&old, &new);
        prop_assert_eq!(apply(&old, &result.ops), new.clone(), "ops must reach the target");

        // Retained keys in old order, then their positions in the target.
        let positions: Vec<usize> = old
            .iter()
            .filter_map(|key| new.iter().position(|candidate| candidate == key))
            .collect();
        let stable = reference_lis_len(&positions);
        let moves = result
            .ops
            .iter()
            .filter(|op| matches!(op, DiffOp::Move { .. }))
            .count();
        prop_assert_eq!(
            moves,
            positions.len() - stable,
            "moves == retained - LIS (old={:?} new={:?} ops={:?})",
            old,
            new,
            result.ops
        );

        // Inserts and removes are exactly the key-set difference.
        let inserts = result
            .ops
            .iter()
            .filter(|op| matches!(op, DiffOp::Insert { .. }))
            .count();
        let removes = result
            .ops
            .iter()
            .filter(|op| matches!(op, DiffOp::Remove { .. }))
            .count();
        prop_assert_eq!(inserts, new.iter().filter(|key| !old.contains(key)).count());
        prop_assert_eq!(removes, old.iter().filter(|key| !new.contains(key)).count());
    }
}
