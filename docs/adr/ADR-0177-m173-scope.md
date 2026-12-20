# ADR-0177: M173 scope — the `inspect_wire` fuzz target

- **Status:** Accepted (2026-12-20)
- **Implements:** `docs/roadmap-production.md` §5, row M173 (release train R2)
- **Builds on:** ADR-0165 (the M160 cargo-fuzz scaffold), ADR-0010 (the inspector wire)
- **Companion suite:** `crates/alacer-testing/tests/m173_exit_criteria.rs`
- **Companion driver:** `crates/alacer-testing/src/inspect_wire.rs`
- **Fuzz target:** `fuzz/fuzz_targets/inspect_wire.rs`, corpus `fuzz/corpus/inspect_wire/`

## Decision

The inspector's client-facing surface is a byte stream it does not own:
a WebSocket frame parser over TCP and a `serde` parse of whatever JSON a
control frame carries. Both run in the app's own process, on a devtools
socket any local client can reach, so arbitrary and adversarial bytes are
the honest input model, not the polite ones. M173 adds the `inspect_wire`
target that drives both layers with arbitrary bytes and pins the three
invariants the roadmap row names: **no panic**, **no unbounded
allocation**, and **every malformed input a named refusal**.

**The parsing surface is public, the socket is not.** The frame layer was
private to `server.rs` (`ClientFrameReader` over a `BufReader<TcpStream>`),
so a fuzz target could only reach it by opening a socket and racing a
thread. Two pure entry points now carry the same code the session runs:

```
alacer_inspect::server::feed_client_bytes(&mut Vec<u8>, &[u8]) -> io::Result<()>
alacer_inspect::server::parse_client_frame(&mut Vec<u8>) -> io::Result<Option<ClientFrame>>
```

`ClientFrameReader::fill` and `::parse` delegate to them, so the fuzzed
functions and the served functions are the same functions. `ClientFrame`,
`MAX_CLIENT_PAYLOAD` and `MAX_CLIENT_FRAME` are public for the same
reason: a bound a target asserts is a bound the API states. `ClientMessage`
gains `Serialize` (it already had `Deserialize` and `PartialEq`) so the
target's round-trip leg has a real encoder; `finite_asks` is public because
it is the documented post-parse discipline the target drives.

**The bounds, asserted rather than assumed.**

- A declared payload length above `MAX_CLIENT_PAYLOAD` (16 MiB) is refused
  with an `InvalidData` error naming the cap, *before* any payload vector
  is allocated. The old reader's `vec![0_u8; length]` on a client-declared
  64-bit length is the history this bound exists for.
- `feed_client_bytes` checks `buffer.len() + bytes.len() <= MAX_CLIENT_FRAME`
  (payload cap + 14-byte header) *before* appending, so a feed cannot grow
  the buffer past the bound even transiently. The driver asserts the
  buffer never exceeds it.
- Every decoded payload is at most the cap, so the one `to_vec` in the
  parser is bounded by the buffer the feed already bounded.
- Truncated frames are `Ok(None)` (incomplete), never a refusal and never
  a partial allocation: the header parses first, the payload waits for its
  bytes.

**The refusals are named.** The frame layer refuses with
`ErrorKind::InvalidData` and a message that names the cause: the cap, a
length that does not fit `usize`, and a data frame whose payload is not
UTF-8. That last one is a behavior change: the parser used to decode text
frames with `String::from_utf8_lossy`, silently replacing invalid bytes
with U+FFFD before the JSON parse. RFC 6455 §5.6 makes a text frame's
payload UTF-8, and the house rule is named refusals, never silent munges,
so invalid UTF-8 is now a refusal. The control layer refuses through
`serde`'s own named errors (unknown kind, unknown tier name, wrong type,
wrong arity, out-of-range integer, truncated document), and a control that
parses but carries a non-finite ask is refused by `finite_asks` (the
M146/M148 rule: serde's `f64`→`f32` cast lets `1e39` ride as infinity).

**The round-trip leg.** A control that parses and passes the finiteness
check is re-encoded with `serde_json::to_string` and parsed again; the two
values must be equal. This is the positive half of the target: the
refusals prove the parser rejects, the round-trip proves it accepts
exactly what it can re-emit.

**What the frame layer deliberately does not enforce.** It is a session
reader, not a conformance suite: it does not validate RSV bits, FIN and
fragmentation, the 125-byte control-frame limit, mask presence (a client
must mask; the reader accepts either), or close codes. Reserved and
continuation opcodes are consumed as `ClientFrame::Ignored`. These are
observable limits recorded here, not silent behavior: the target asserts
they never panic, and a later conformance milestone can tighten them
without changing this target's contract.

**The seed format and corpus.** A seed is `AIW1`, one mode byte, then the
payload (`alacer_testing::inspect_wire`): mode `0` is one JSON control,
mode `1` is a raw WebSocket stream. The corpus is built from the
documented protocol examples (`docs/inspector-protocol.md`): every control
the client may send, masked text/ping/close frames carrying them, and the
malformed cases the doc's rules name (unknown kind, unknown tier, `null`
point, non-finite point, negative cursor, overflowing node id, wrong rect
arity, truncated JSON, truncated frame, oversized length prefix, invalid
UTF-8, empty text, unknown opcode, two frames in one stream). The M173
suite asserts every committed seed carries the magic and drives non-empty
without panic.

**The CI gate (G14).** The existing fuzz-smoke job runs each target for 60
seconds; M173 extends it to all three targets:

```yaml
  fuzz-smoke:
    name: fuzz smoke (G14, M160)
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@nightly
      - uses: taiki-e/install-action@cargo-fuzz
      - run: cargo fuzz run rsx_reconcile -- -max_total_time=60
        working-directory: fuzz
      - run: cargo fuzz run inspect_wire -- -max_total_time=60
        working-directory: fuzz
```

`.github/workflows/ci.yml` is not edited by this milestone (the roadmap's
CI rows own it); the snippet is the contract.

## Consequences

- The inspector's parser is fuzzable without a socket or a thread: a
  target, a test, or a future sanitizer lane all call the same two
  functions the session calls.
- A new client control or frame shape is a coordinated change by
  construction: the seed corpus, the driver's round-trip leg and the
  parser all see it.
- The 16 MiB cap is a stated public bound, not a private constant: a
  caller can size a buffer against `MAX_CLIENT_FRAME`.
- **Not done here.** No CI workflow edit. No ratchet or status update. No
  RFC 6455 conformance tightening (the limits above are recorded, not
  closed). No HTTP request-head fuzzing: `read_request_head` is a separate
  seam with its own 8 KiB line cap, and this target owns the WS frame and
  control layers.
