# ADR-0204: M273 scope — error boundaries: Result-based view fallibility, and the panic-recovery refusal

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M273 (release train R9)
- **Builds on:** ADR-0179 (M168's error taxonomy and umbrella), ADR-0172 (M167's panic policy), ADR-0011 (the corpus rule)
- **Companion suite:** `crates/alacer-testing/tests/m273_exit_criteria.rs`
- **Companion document:** `docs/production/errors.md`

## Context

M168 gave every core and platform seam one refusal vocabulary: typed
variants, a qualified `species()`, a `thiserror` `Display`, and the
`alacer_core::error::Error` umbrella. ADR-0179 was explicit that the view
and widget refusal vocabularies were **not** covered, and that the
unrecoverable panics stayed under the M167 policy.

The view layer still had three panic-shaped answers and one hidden
`Result`:

- `WidgetRegistry::create` panicked on an unregistered element (an `rsx!`
  typo), and `ViewRoot::mount` inherited that panic.
- `ViewRoot::update` panicked when the root element type changed, and the
  keyed path relied on `reconcile`'s debug assertion for duplicate keys.
- `PassPipeline::tick` already answered `Result<_, LayoutError>` (the
  frame's layout door, `frame.layout_error`), but a view-driven app had no
  view-level door that carried it: mount, reconcile and frame spoke three
  different shapes.

The roadmap row asks for "Result-based widget fallibility where needed"
and for documenting the panic-recovery refusal. The two are one decision:
a boundary that recovers from `Err` must not pretend it recovers from a
panic.

## Decision

### 1. The fallible doors beside the infallible ones

`ViewRoot` gains `try_mount`, `try_update` and `try_tick`, all answering
`Result<_, alacer_core::error::Error>`:

- **`try_mount`** validates the whole view tree read-only (every element
  registered, every sibling key unique) before touching the pipeline,
  then mounts through the existing `mount`.
- **`try_update`** refuses a root element change, validates the new tree
  the same way, then updates through the existing `update` and answers the
  same `PatchReport`.
- **`try_tick`** calls `PassPipeline::tick` and carries its `LayoutError`
  into the umbrella (`Error::Layout`), so the frame's refusal is visible
  through the view.

The infallible `mount` / `update` are unchanged: existing callers keep
their contract and their panics, and the new doors are additive. Because
validation is read-only and runs first, a refused `try_*` call leaves the
mounted tree exactly as it was.

The refusal vocabulary lives in `alacer_core::error::ViewRefusal` (core,
so the umbrella can carry it without inverting the DAG): `UnknownElement`,
`RootElementChanged`, `DuplicateKey`, with species `view.unknown_element`,
`view.root_element_changed`, `view.duplicate_key`. It is documented in its
own table in `errors.md`, apart from the M168 table, because M168's table
is the core/platform audit and the m168 suite parses it as an exact set.

### 2. The boundary pattern

`alacer_view::boundary(build, fallback)` resolves a fallible build into a
renderable tree:

```rust
let view = boundary(
    build_child_view(),           // Result<ViewNode, alacer_core::error::Error>
    |error| ViewNode::element("fallback")
        .prop("text", format!("could not render: {}", error.species())),
);
root.try_update(&view, pipeline)?;
```

On `Ok` the built tree is returned unchanged. On `Err` the fallback
closure renders from the typed refusal, so the fallback and the log can
key on the same `species()` and never disagree about what failed. The
boundary is a view-level pattern, not a new node kind: the fallback is an
ordinary `ViewNode` subtree and reconciles like any other.

### 3. The panic-recovery refusal

**A panic is a bug that aborts the app; the boundary is for `Err`, not
for unwinding.** Rust cannot safely catch every panic:

- `panic = "abort"` never unwinds, so there is nothing to catch;
- a poisoned lock has already lost its invariant, and continuing observes
  broken state;
- FFI frames and allocation failure are not unwind-safe;
- a panic payload may carry state that is not safe to touch after
  unwinding.

A `catch_unwind` that works in a test can therefore miss in production,
and a framework that recovers from *some* panics teaches callers to rely
on a guarantee it cannot keep. Alacer does not add one. The remaining
unrecoverable panics stay reasoned and ratcheted under M167 (ADR-0172).

### 4. The proof

The m273 suite asserts:

- an unregistered element returns `Error::View(ViewRefusal::UnknownElement)`
  with species `view.unknown_element` through `try_update`, and the mounted
  tree is unchanged;
- the `boundary` fallback subtree mounts and renders;
- a valid churn through `try_mount` / `try_update` answers exactly the
  report and tree the infallible doors answer, a duplicate key and a root
  swap refuse by species, and `try_tick` surfaces `frame.layout_error`;
- no `catch_unwind` exists in framework `src` trees (excluding inline test
  modules and the replay fuzz driver, which contains an expected unwind by
  design, M179/ADR-0180).

## Consequences

- A view-driven app now has one error vocabulary for mount, reconcile and
  frame, and a documented fallback pattern instead of a panic at the first
  typo.
- `Widget::paint` and the other widget-level doors stay infallible: this
  cut adds a view/mount door, not a fallible widget trait. The widget
  refusal vocabularies remain outside the M168 taxonomy, as ADR-0179 said.
- The infallible doors keep panicking, so no existing caller changes; the
  `try_*` doors are opt-in. A panic in the middle of an infallible mount
  still aborts the app: the pre-validation only covers the refusals the
  fallible doors name, not every possible panic.
- **Not done here.** No `catch_unwind`; no change to `panic = "abort"` (a
  build-profile decision under M167); no attempt to make `mount` /
  `update` themselves non-panicking; no view rows added to the M168 table
  (the view species are documented separately so the m168 exact-set test
  stays the core/platform audit it was).
- **Compatibility.** Additive: new methods, a new refusal enum and an
  umbrella variant, and one test in `alacer-view` converted from
  `catch_unwind` to `#[should_panic]` with its registry-absence assertion
  kept as its own test.
