# ADR-0221: M287 scope — announcement quality: politeness, atomicity, relevance and idempotence

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M287
- **Inputs:** ADR-0024 (the announcement seam), ADR-0039 (the announcement trail), ADR-0124 (declared live regions), ADR-0212 (M283: the scripted AT loop)
- **Companion suite:** `crates/alacer-testing/tests/m287_exit_criteria.rs`
- **Companion scripts:** `alacer_testing::at_loop`
- **Crates:** `alacer-core` (`announce`, `passes`), `alacer-a11y` (the AccessKit mapping)

## Context

The announcement seam has existed since M18 (ADR-0024): a reserved
live-region node in pass 9's snapshot, its name the last announcement's
text, its politeness the node's `aria-live` priority. M120 (ADR-0124)
opened the same `Live` property to app-declared live regions, and M283
(ADR-0212) gave the AT loop a script format where an `Announce` step could
assert the region's text and politeness.

Three quality gaps remained:

- The region carried `Live` and the status/alert role pairing, but never
  `aria-atomic`: an AT had no word for whether an alert is spoken whole or
  piecemeal, and the ARIA default (`false`) is wrong for an interrupting
  alert.
- `aria-relevant` had no word at all: nothing said which region mutations
  are announced.
- Announcing the same text twice re-emitted the region and made the AT
  speak the same fact twice. A region that repeats itself is noise, not a
  status line.

The live screen-reader matrix (`[H]`, roadmap §7) is where these words are
finally heard. It is blocked for this cut: no VoiceOver, NVDA or Orca
session ran. The headless AT loop is the proxy, and the ADR labels the
live leg blocked rather than faking it.

## Decision

### The politeness policy table

The politeness is the announcement's kind, and it decides every ARIA word:

| Act | `aria-live` | ARIA role | `aria-atomic` | `aria-relevant` |
| --- | --- | --- | --- | --- |
| Polite ("Saved", counters, status lines) | `polite` | `status` | `false` | `additions text` |
| Assertive ("Connection lost", destructive confirmations) | `assertive` | `alert` | `true` | `additions text` |

- **Polite is a status.** The AT may read it at the next break and may
  read only the changed part: a counter that changes one digit should not
  re-read its whole line.
- **Assertive is an alert.** It interrupts, so it is spoken as a unit
  (`atomic = true`): a partial alert ("… lost") is worse than none.
- **Relevance is `additions text` for both.** The region's content is
  replaced, never removed by an announcement, so the `removals` token
  would describe a change the seam never makes. The pair is ARIA's own
  default.

The policy lives in core, adapter-free (`check_dag.py`'s rule):
`Politeness::atomic()` and `Politeness::relevance()` answer the table, and
`Announcement::atomic()` / `Announcement::relevance()` expose it for the
act. `Relevance` is the two-token word (`additions`, `text`) with the
`ADDITIONS_TEXT` constant.

### The mapping

`alacer-a11y`'s sink maps the region node as before (`Live` from the
politeness, `Status`/`Alert` from the pairing) and now sets AccessKit's
`LiveAtomic` flag when the policy says atomic. AccessKit 0.25.2 carries
**no `aria-relevant` property**, so the relevance word rides the core
snapshot and the policy alone; the ADR records the gap rather than
inventing a property (a description or role-description would be a lie).
Declared app live regions keep their own role (the M120 rule) and receive
the `Live` word only.

### Idempotence and its lifetime

The dedup key is exactly the pair the region carries: **`(text,
politeness)`**.

- A repeated pair is **accepted but inert**: no a11y delta runs, the
  region is not re-emitted, and the AT is not made to double-speak. No
  second announcement fact streams, because no second change happened.
- The pair is remembered **for the lifetime of the region's content**:
  until a different pair replaces it (last write wins, the existing rule)
  or the app clears the region.
- `PassPipeline::clear_announcement()` removes the content: the node
  stays (the region is always present), its name empties, the next a11y
  delta re-emits it, and the pair is forgotten. A clear with nothing to
  remove is an idle no-op.
- Empty or whitespace text is still **refused**, never a clear: the
  existing refusal contract is unchanged.

The dedup applies at the direct door and at the tick-start drain (the
handler route), so both doors share one rule.

### The AT-loop format extension

The M283 format grows by three step kinds and one richer readback; the
`Facts` vocabulary is unchanged:

- `Announce` now also reads back the AccessKit words (`Live`, the
  status/alert role, `LiveAtomic`) and the core policy (`atomic`,
  `relevant`), and requires the act to re-emit.
- `AnnounceDuplicate { text, politeness }` asserts the region already
  carries the pair, announces it again, and requires **no** new update.
- `AnnounceSequence { acts }` queues several acts before one settle and
  asserts the region ends on the last one (last write wins).
- `ClearAnnouncement` clears through the pipeline and asserts the region
  re-emits empty.

## Consequences

- A polite status is non-atomic and an assertive alert atomic, so an
  interrupting message is never spoken as a fragment.
- Repeating the same fact is free and silent: no delta, no second speech.
  The pair resets on a changed act or a clear.
- `aria-relevant` is carried honestly in core but cannot reach a platform
  AT through AccessKit 0.25.2. That is an AccessKit vocabulary limit, not
  an Alacer choice; it is `UNVERIFIED` at the platform adapter, like every
  other seam the live matrix owns.
- **Not done here.** No new politeness variants, no `removals`-relevant
  mode, no ambient (handler-side) clear route, no new `TreeNode` field (the
  policy is read from the pipeline's announcement, so every existing
  snapshot literal is untouched), and no change to the refusal contract.
- **UNVERIFIED (the `[H]` leg).** No live VoiceOver, NVDA or Orca session
  ran for this cut. The headless AT-loop suite is the proxy; the live
  matrices (M219/M230/M282) remain separate recorded evidence, and the
  roadmap's M287 AT leg is blocked, never faked.
