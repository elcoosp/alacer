# ADR-0176: M172 scope — the `edit_canon` target and its reference model

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M172 (release train R2)
- **Builds on:** ADR-0165 (the M160 cargo-fuzz scaffold)
- **Companion suite:** `crates/alacer-testing/tests/m172_exit_criteria.rs`
- **Companion oracle:** `crates/alacer-testing/src/edit_canon.rs`
- **Fuzz crate:** `fuzz/` (`fuzz_targets/edit_canon.rs`)

## Decision

The roadmap's robustness exit names cargo-fuzz targets among the CI-gated
proofs, and G14 is their contract: each target runs 60 seconds, no crash.
M160 landed the scaffold and the view layer's reconcile target; M172 adds
the editing canon's: random edit, selection, word, clipboard, undo and IME
sequences driven against the real `TextInput` and compared after every
step with an independent reference model.

**The decoder.** Input bytes are a total, bounded op stream: one opcode
byte per op (taken modulo the vocabulary size), an optional
length-prefixed payload for text-carrying ops, and a cap of
`MAX_OPS` operations. Running out of bytes simply ends the stream, so
every byte string decodes and no input is a decode error. Text payloads
draw from a fixed alphabet (ASCII letters and separators, `é`, `日`, and
the surrogate-pair `😀`) rather than raw UTF-8: the target still exercises
UTF-16 arithmetic, UAX #29 runs and the paste sanitizer, but it does not
wander the whole system font database, which is what made the sanitizer
run's footprint unbounded.

**The vocabulary.** Insert text (typed character by character, so the
journal's coalescing is exercised), backspace/delete, word
backspace/delete, caret and selection moves by scalar value, Home/End with
and without Shift, word hops with and without Shift, select-all,
copy/cut/paste through the in-memory clipboard seam, a direct clipboard
seed, undo/redo, and IME preedit/commit/cancel. Every op is one the
widget's own doors already accept; the target invents no private entry
point.

**The reference model.** A plain `String` plus an `(anchor, caret)`
selection in UTF-16 units, its own clipboard, its own bounded journal with
the editing contract's documented coalescing rule, and its own word-hop
arithmetic over the seam's UAX #29 segmentation. It never reads the
widget's state: it predicts the next state from the contract, and the
driver compares the widget's a11y report against the prediction. The
segmentation is shared input (the Unicode tables are not reimplemented),
but the hop rule is re-derived in the model rather than called.

**The invariants, after every step.**

- the committed value (the a11y tree's `value`) equals the model's text;
- the reported selection equals the model's normalized range, and drops
  while an IME preedit composes (the widget's documented report);
- every selection endpoint is within bounds and on a scalar-value
  boundary;
- a word hop that actually ran lands on a UAX #29 segment boundary (a
  plain word chord over a live selection collapses to the selection's
  edge instead, which need not be one);
- the clipboard equals the model's clipboard, so a copy or cut carries
  exactly the span it moved and a paste reads what was stored;
- an undo that lands is returned to its post-undo state by redo then undo
  again, and a redo is returned to its post-redo state by undo then redo
  (the selections around an edit differ from where the caret may have
  moved since, so the round trip is stated around the edit, not around
  the pre-chord state).

**The corpus.** Five small op programs drawn from the editing contract's
scenarios: the full editing story, the word hops of `don't stop`, the
clipboard + undo composition, the IME preedit/commit session, and the
preedit gate (every chord inert while composing). The M172 suite asserts
the committed files carry exactly the programs `corpus()` declares;
`ALACER_WRITE_EDIT_CORPUS=1` regenerates them.

**The CI gate (G14).** The existing fuzz-smoke job now runs both targets:

```yaml
  fuzz-smoke:
    name: fuzz smoke (G14, M160/M172)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@nightly
      - uses: taiki-e/install-action@cargo-fuzz
      - run: cargo fuzz run rsx_reconcile -- -max_total_time=60
        working-directory: fuzz
      - run: cargo fuzz run edit_canon -- -max_total_time=60 -rss_limit_mb=8192
        working-directory: fuzz
```

**The RSS limit is a harness fact, not a tolerance.** The headless harness
loads the system font database once (the text context is thread-global;
the font registry plateaus in a plain process, where the probe holds at
~770 MB with the layout cache at its 256-entry cap and three fonts
interned). AddressSanitizer keeps each input's transient allocations
resident, so libFuzzer's default 2 GB `rss_limit_mb` reports out-of-memory
after a few thousand executions even though the target never crashes. The
60-second run at `-rss_limit_mb=8192` completed 53,367 executions with no
crash and the RSS plateaued at ~7.1 GB. The limit is raised; the target's
work is not reduced to game it, and no invariant is weakened.

## Consequences

- The editing canon now has an adversarial, model-checked drive: a
  divergence names the step and the op that caused it, and the same oracle
  runs in the fuzz target and the suite.
- The decoder is total and bounded by construction, so a new op is a
  coordinated change to the vocabulary, the model's `apply`, the key-event
  mapping and the corpus encoder in one module.
- Two invariant false positives were found and corrected while landing the
  target (a copy/cut span check and a hop-boundary check that both ignored
  the IME's inert gate, and a hop check that ignored a collapse); they were
  driver bugs, not widget bugs. No divergence in the widget survived the
  final oracle.
- The font-registry observation is recorded for the text tier: interning is
  keyed by the font blob id, and a fontique reload can present a fresh id
  for the same file. With the bounded alphabet the set plateaus and the
  target is stable; a fully unbounded text source would keep the registry
  growing.
- **Not done here.** No CI workflow edit (`.github/workflows/ci.yml` is
  wired when the gate lands; the snippet above is the contract). No
  ratchet or status update. No pointer-driven selection or drag: the
  target drives the keyboard, clipboard and IME doors, which is the
  editing canon's contract; the pointer gestures are the harness's own
  suites' subject.
