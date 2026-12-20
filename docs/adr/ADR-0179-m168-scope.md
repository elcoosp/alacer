# ADR-0179: M168 scope — one error taxonomy: every seam refusal named, qualified, and documented

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M168
- **Companion suite:** `crates/alacer-testing/tests/m168_exit_criteria.rs`
- **Companion document:** `docs/production/errors.md`
- **Companion vocabulary:** `crates/alacer-core/src/error.rs`

## Context

Every seam already refused as data. The focus walk answered
`FocusRefusal`, the scroll tier `ScrollRefusal`, the clipboard round trip
`ClipboardRefusal`, the value, text-write, key-edit, action, announce and
frame tiers their own enums, and the platform answered `PlatformError`.
Each carried a `name()` returning its wire tag. What the tree did not have
was a statement of how those vocabularies relate:

- The wire tags were **unqualified**. `unavailable` was the name of a
  value refusal, an action refusal, a text-write refusal and a key-edit
  refusal at once. A consumer keying one log field could not tell which
  seam had spoken without also carrying the event kind.
- Only three types had a `Display`. The rest were `Debug`-only, so
  `Result<T, E>` ergonomics and `anyhow`-style chains stopped at the seam.
- `PlatformError` was a hand-written `Display`/`Error` pair, and its
  variants had no machine-readable names at all.
- No document listed the vocabulary, so a new refusal was added by
  reading the source of the seam next door.

The roadmap's premise is that this is a *taxonomy* gap, not a
missing-refusal gap: the doors already refuse honestly. M168 names what
exists, qualifies it, types the Display, and makes the document and the
code check each other.

## Decision

Four layers, each one making the next checkable:

1. **A qualified species per variant.** Each refusal enum gains
   `species()` returning `<seam>.<variant>` (with an optional sub-seam:
   `clipboard.write.unnamed`). The species is globally unique, dotted
   lowercase `snake_case`. The existing `name()` wire tags are untouched:
   `name()` is the protocol's unqualified tag, `species()` the taxonomy's
   qualified one. The naming rules are in `docs/production/errors.md`.
2. **A `thiserror` Display per variant.** Every refusal enum derives
   `thiserror::Error` with an `#[error("…")]` message; `PlatformError` and
   `BackendError` replace their hand-written `Display`/`Error` impls with
   derives, keeping every wrapped failure reachable through `#[source]`.
   `LayoutError` keeps its hand-written `Display` (its message is already
   the engine's own prose) and gains a species.
3. **An umbrella.** `alacer_core::error::Error` nests one variant per seam,
   each `#[error(transparent)]` over the inner refusal, each `#[from]`. It
   forwards `Display` and `source` unchanged and its `species()` returns
   exactly the inner species. A door that wants one error type does not
   lose precision by using it.
4. **A platform mirror, because of the DAG.** Core cannot depend on
   platform. `alacer_core::error::PlatformRefusal` (and `BackendRefusal`)
   mirror `PlatformError`'s variants without their payloads;
   `PlatformError::refusal()` maps onto the mirror with an exhaustive
   `match`, and `From<PlatformError> for alacer_core::error::Error` is
   implemented. `PlatformError` itself keeps its payloads and chain: the
   mirror is a naming layer, never a replacement.

The machine list is each enum's `ALL` (`&[Self]`, one representative value
per variant). The suite walks `ALL` for every enum, asserts each variant's
`Display` is non-empty and its species follows the rules, asserts each
enum's own list is unique, and parses the table in
`docs/production/errors.md` to assert the documented set and the declared
set are **equal in both directions**. The document is not prose that
describes the code; it is a second copy of the list that the test keeps
honest.

The `Readback(String)` and `LayoutError { message: String }` payloads stay:
they are a human-readable detail inside a typed, specied error, not a
`Result<_, String>` door. No public door returns a bare string.

## Consequences

- A consumer can key on one qualified string across every seam, and the
  wire protocol it already reads is unchanged.
- A new refusal cannot land half-documented: add the variant, its `ALL`
  entry, its species arm, its table row, and the suite passes; skip one
  and it fails.
- A new platform variant fails to compile until the core mirror names it,
  because the mapping is exhaustive.
- `PlatformError` is not deprecated: it is the platform's real error, and
  the umbrella is an additional conversion. No existing variant was
  removed or re-typed.
- **Not done here.** No unification of widget- or view-level refusal
  vocabularies outside core/platform; no change to the inspector protocol
  tags; no `panic = "abort"` decision (the M167 policy, ADR-0172, still
  governs the unrecoverable panics); no attempt to turn lock-poisoning or
  arena-invariant panics into typed refusals, which the M167 classification
  deliberately keeps as reasoned seam panics.
- **Compatibility.** Additive except for the `PlatformError`/`BackendError`
  `Display`/`Error` impls moving from hand-written to derived: the rendered
  messages are preserved verbatim, and the source chain keeps every wrapped
  failure.
- **The limit of the proof.** Rust has no reflection: `ALL` is a hand-written
  list, so the suite proves the document matches `ALL` and that each listed
  variant is typed and named, not that `ALL` contains every variant. The
  exhaustive `species()` match forces a new variant to be named, and a
  reviewer must add it to `ALL` and the table; the suite catches the drift
  the moment either is updated without the other.
