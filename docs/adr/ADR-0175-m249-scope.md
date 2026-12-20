# ADR-0175: M249 scope — snapshot tolerances are per OS, the corpus has a size cap

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M249
- **Companion suite:** `crates/alacer-testing/tests/m249_exit_criteria.rs`

## Context

The headless harness compares every frame against a blessed PNG with a
fixed 2% pixel tolerance. The corpus is blessed on the declared Linux rig,
but the same frames rasterize differently on macOS and Windows font
stacks: measured on this Apple Silicon host, `counter_clicked_once` drifted
2.66%, `m1_01_styled_label` 3.56%, `tri_state_group` 4.12% and
`m1_02_long_wrapped_label` 6.83% — all with identical layout and widget
geometry. A fixed 2% makes every foreign OS red for a reason that is not a
regression, and the usual response to that is re-blessing, which destroys
the shared baseline. The corpus also had no size discipline: a blessed PNG
can grow without limit.

## Decision

- `snapshot_tolerance()` returns the per-OS default: 2% on Linux (the host
  that owns the pixels, unchanged), 10% on macOS and Windows (foreign font
  stacks; the measured worst case is 6.83%, and a real layout regression
  moves whole regions, far above 10%). `ALACER_SNAPSHOT_TOLERANCE` (a
  fraction in `0..=1`) overrides it for a one-off investigation; an invalid
  value is ignored, not an error.
- The pure function `tolerance_from(env, os)` is unit-tested on every OS
  string, so the policy is verified on one host and applies to all three.
- `MAX_BLESSED_PNG_BYTES` caps a blessed snapshot at 512 KiB: blessing
  refuses to write an oversized image, and comparison refuses to read one.
  The corpus is compressed (oxipng in the blessing workflow), not bloated.
- The exit suite pins the Linux contract, the override knob, the cap and
  the corpus's compliance.

## Consequences

- Foreign-OS runs are meaningful again: a red snapshot now means the frame
  moved beyond font-stack noise.
- The 10% headroom is honest but not free: a subtle paint regression under
  ~10% of pixels could still pass on macOS/Windows. Linux stays the exact
  gate, and R5's full macOS suite (M217) is where the headroom gets
  re-examined against real hardware.
- **Known residual:** on this macOS host `m1_31_input_storm` still drifts
  13.82%, past even the 10% default. It is recorded here rather than hidden
  under a laxer threshold: it is a foreign-host rendering difference to
  settle in M217, not a reason to loosen the gate further.
- A re-blessed image that bloats fails at bless time, before the commit.
