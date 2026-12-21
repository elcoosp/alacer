# ADR-0238: M269 scope — the toast region and the busy spinner

- **Status:** Accepted (2026-12-21)
- **Implements:** `docs/roadmap-production.md` §5, row M269
- **Inputs:** ADR-0221 (M287: announcement quality), ADR-0206 (M251: the animation timeline), ADR-0121 (M117: the busy tier), ADR-0124 (M120: the live tier), ADR-0193 (M188: the frozen `Widget` contract)
- **Companion suite:** `crates/alacer-testing/tests/m269_exit_criteria.rs`
- **Companion example:** `crates/alacer/examples/toast.rs`

## Context

Two short-lived states had no widget vocabulary. A transient message
("Saved", "Upload failed") was a painted `Panel` the AT never heard, or an
announcement through the pipeline's reserved region with no visible trace.
An indeterminate wait was a `Progress` with no value to report (a bounded
report that lies) or a bare label saying "Loading…" (the AT reads text,
never the busy fact). M287 had just landed the announcement policy and its
dedup; M251 had landed the timeline every motion must ride.

M269 composes them: `Toast`/`ToastHost`/`ToastHandle` for the message
lifecycle, and `Spinner` for the indeterminate report. Both live in
`alacer-widgets`; neither adds a `Widget` method (the M188 contract stays
frozen).

## Decision

### The toast lifecycle

`Toast` is the message value: a severity (`Info`, `Success`, `Warning`,
`Error`), the text, an optional action word, and a duration (default four
seconds). `ToastHandle` is the shared queue (the `ListHandle` precedent):
`ToastHost` and the app clone one `Arc<Mutex<ToastState>>`, so the queue,
the tree and the AT cannot disagree.

- **Show.** `ToastHandle::show` pushes one message and answers a
  `ToastUpdate`: the id and the mask to request
  (`PAINT | A11Y | LAYOUT`). A message equal in `(text, severity)` to one
  still on screen is the same fact: the existing id comes back with an
  empty mask (the M21 idle-frame property).
- **Age.** Each message owns its own M251 `Timeline` with one opacity tween
  over its duration. `ToastHandle::advance(clock)` ticks every message and
  removes the ones whose tween finished. It answers `PAINT` while a fade
  moved and `PAINT | A11Y | LAYOUT` when a message expired. An empty region
  returns immediately and reads no clock (A7).
- **Dismiss.** `dismiss(id)` removes one message now and answers the mask;
  `dismiss_latest` removes the newest. The focused region's Escape key and
  a pointer release over it do the same through the event doors.
- **Paint.** The host stacks the rows it holds (severity stripe, text,
  action) and sizes itself from the count. The slide-in offset is skipped
  when the paint pass reports reduced motion; the fade and the duration are
  not motion and still run.

### The announcement policy

Showing a message speaks through `alacer_core::announce::announce` — the
M287 route, never a second channel. The severity decides the politeness:

| Severity | Politeness | ARIA word |
| --- | --- | --- |
| `Error` | assertive | an alert, atomic |
| `Info`, `Success`, `Warning` | polite | a status, non-atomic |

`Politeness::atomic` and `Politeness::relevance` are the M287 policy, so the
region's core words follow the same table the reserved node follows. The
source remembers the last spoken `(text, politeness)` pair: the same pair
speaks once, and a different pair replaces it (last write wins). The host
also declares its politeness through `Widget::live`, so the a11y tree
carries the live-region word on the app's region beside the pipeline's
reserved node. The error's assertive word is the alert; the others wait.

### The spinner's idle contract

`Spinner` is `Role::ProgressIndicator` with an accessible name (the busy
word, "Loading"), the busy state (the M117 tier), no value (indeterminate),
and no focus. Its frame door is `Spinner::advance(clock)`:

- it advances one M251 `Timeline` frame and answers `Change::PAINT` only on
  a frame whose angle moved;
- it answers nothing, and reads no clock, while the spinner is hidden, not
  busy, or under reduced motion;
- reduced motion is the OS fact the paint pass resolved
  (`PaintCtx::reduced_motion`), recorded on the last paint: the spinner is
  then static at angle zero, while the busy word stays true.

The app requests the answered mask on the widget's guard. The widget never
touches the pipeline (A1), and a visible, animating spinner is the only
state that asks for a frame.

## Consequences

- A transient message is one lifecycle with one policy: announced once,
  aged by the timeline, dismissible by the user, and painted by the region
  that speaks it.
- The announcement table and the dedup live in M287; M269 consumes them and
  adds no second speech channel. A change to the policy is a change to the
  M287 contract, not a fork here.
- The spinner cannot repaint perpetually: the idle branch is the first
  branch of the frame door, and the reduced-motion branch precedes any
  timeline read.
- **Not done here.** No action button is mounted as a child (the action word
  is painted and carried as the region's description); no toast queue cap
  (the stack is the app's count); no spinner determinate mode (that is
  `Progress`); no new `Widget` method or role; no live screen-reader session
  (the headless proxy is the suite, the live matrix stays separate recorded
  evidence).
