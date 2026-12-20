# ADR-0180: M179 scope — `.alc` versioning, the replay-parser fuzz target, and the bug-report workflow

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M179 (release train R2)
- **Companion suite:** `crates/alacer-testing/tests/m179_exit_criteria.rs`
- **Companion driver:** `crates/alacer-testing/src/alc_replay.rs`
- **Fuzz crate:** `fuzz/` (`fuzz_targets/alc_replay.rs`, `corpus/alc_replay/`)
- **Workflow doc:** `docs/production/bug-report-as-test.md`

## Decision

The `.alc` format is the product sentence of §13.4: a user interaction
recorded to a file is a bug report that runs as a regression test
(ADR-0012, the M6 canon). It has carried a `schema` field since M6, but the
field was checked only *after* the whole recording parsed: a file from a
future writer with a step vocabulary this reader does not know failed as
"malformed .alc", and a file whose steps happened to be forward-compatible
could be read by a reader that did not understand it. Both are the silent
misparse the roadmap row exists to prevent. M179 hardens the format and
fuzzes the parser that reads it.

**The version field and the compatibility rule.** The header's `schema`
field is the format version (`RECORDING_SCHEMA`, v1). A reader speaks
exactly one version: a recording loads iff `schema == RECORDING_SCHEMA`.
The header is parsed *first* (`Header { schema }`), so the version is
decided before the step vocabulary:

- a **newer** file is refused by version, even when its steps are
  unrecognizable;
- an **older/unknown** file is refused too until a reader ships a
  migration for it;
- the refusal is the named `RecordingRefusal::UnsupportedSchema { found,
  supported }`, carried by an `io::ErrorKind::Unsupported` error and
  reachable from it by downcast. A caller distinguishes a version verdict
  from a parse failure without matching prose.
- malformed JSON stays the existing `io::Error` whose `source()` chain
  reaches the `serde_json` cause (ADR-0023). The version refusal is not a
  parse error and does not pretend to be one.

Bumping `RECORDING_SCHEMA` is a breaking change for every committed
recording; the old files then refuse loudly rather than replay wrongly.
`Recording::parse` is the shared door: `load` reads the file and calls it,
the fuzz driver calls it on bytes, so the file path and the fuzz path
cannot drift.

**The value rule.** Fuzzing the parser found a second silent misread:
`serde_json` parses an overflowing `f32` literal into an infinity, and an
infinity re-encodes as `null` — a recording that parsed once could never
parse again. `parse` (and `to_json`, so a bad recording cannot be written)
now refuses every non-finite number as
`RecordingRefusal::NonFiniteFloat { field }` on an `InvalidData` error:
viewport, wheel position and delta, click position. The format is finite
JSON numbers.

**The fuzz target.** `alc_replay` fuzzes the real parser and replay path,
not a lookalike. The input bytes are a candidate `.alc` payload; the shared
driver (`alacer_testing::alc_replay::drive_seed`) asserts:

1. **no panic** on arbitrary bytes (non-UTF-8 is uninteresting, not a
   failure);
2. **unknown versions are refused** — if the header declares any schema
   other than the supported one, the parse error must be `Unsupported` and
   downcast to `RecordingRefusal::UnsupportedSchema`;
3. **a valid recording round-trips** — parse → `to_json` → parse is
   exactly equal, and replay is deterministic: two replays of one
   recording on identically-assembled todo-canons end in the same
   accessibility tree. Replay panics by design when a step no longer
   resolves (a failing regression test), so the driver contains the
   unwind: only the parser and the round-trip are asserted.

The viewport is untrusted fuzz input: a replay runs only for a finite
viewport within `1..=800` per axis, so an input can never ask the harness
to allocate an enormous pixmap.

**The corpus.** Seeds are the `.alc` fixtures and the cases the format
rules name: the committed `todo.alc`, an empty recording, a schema-2 file,
a schema-2 file carrying an unknown step kind, malformed JSON, and a
coordinate-only session. The exit suite walks the corpus: every seed either
round-trips exactly or is refused for the version it declares.

**The workflow doc.** `docs/production/bug-report-as-test.md` is the
human half: reproduce, record through `Session`, trim to a minimal fixture
with `created_unix = 0`, write the replay test (a drifted recording panics
— never wrap it to keep it green), route parser reports to a corpus seed,
and commit the fixture, test and fix together.

**The CI gate (G14 extension).** The existing G14 job grows one run; the
workflow file is edited by the CI owner, not by this milestone:

```yaml
      - run: cargo fuzz run alc_replay -- -max_total_time=60
        working-directory: fuzz
```

## Consequences

- A committed recording is now a versioned artifact with a one-version
  reader contract; a future format change must bump the version and the
  refusal is the migration's starting point.
- Parser regressions (a panic on hostile bytes, a silent schema misread)
  are fuzz-visible and seeded with the cases the format documents.
- The replay semantics are unchanged: the same steps, the same harness
  input methods, the same deliberate panic on drift.
