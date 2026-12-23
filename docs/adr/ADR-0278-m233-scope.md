# ADR-0278: M233 scope — the Windows clipboard speaks CRLF; the canon does not

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M233
- **Companion suite:** `crates/alacer-testing/tests/m233_exit_criteria.rs`

## Context

Windows stores clipboard text as `CF_UNICODE` (UTF-16 with CRLF line
endings) and images as `CF_DIBV5`; arboard maps both (the image half is
M222). A paste that brings CRLF into the editing canon violates its LF
contract (caret offsets, line metrics, undo runs), and a copy back out is
expected to be CRLF for other Windows apps.

## Decision

- The text read door on Windows normalizes CRLF (and a lone CR) to LF, in a
  pure public function `normalize_clipboard_text`, so the rule is tested on
  every host even though only the Windows arm applies it.
- The image formats stay arboard's mapping (no parallel type).
- The write side is left as the OS expects (arboard writes `CF_UNICODE`
  from the UTF-16 string; CRLF conversion on copy is not applied because
  Windows apps accept LF and a double conversion mangles text - documented
  rather than guessed).
- The live Windows paste/copy is `[H]`, **UNVERIFIED** on this macOS host.

## Consequences

- A Windows paste enters the canon with the right offsets.
- The normalizer is a one-liner with an exact contract (and a test that the
  non-Windows arm leaves text untouched).
- The remaining Windows uncertainty is the OS round-trip, recorded.
