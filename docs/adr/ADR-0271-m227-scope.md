# ADR-0271: M227 scope — a suspension is a gap, not a slow frame

- **Status:** Accepted (2026-12-23)
- **Implements:** `docs/roadmap-production.md` §5, row M227
- **Companion suite:** `crates/alacer-testing/tests/m227_exit_criteria.rs`

## Context

macOS App Nap, a closed laptop lid and a stopped debugger all freeze the process without telling the frame clock. When it resumes, the next `now` is minutes after the last one. The animation timeline advanced by the raw delta, so a tween jumped to its end and a spring got one enormous step (where a critically damped spring can overshoot or produce a non-finite intermediate). The idle half of the problem was already solved: an occluded or minimized window requests no frames (`ControlFlow::Wait`, M214), and there are no OS timers to coalesce - the app wakes per frame only while animating.

## Decision

- One frame advances animations by at most `MAX_FRAME_DELTA_NANOS` (250 ms, a documented constant): a longer gap is a suspension, and the animation resumes from where it was.
- The clamp is the whole mechanism: the timeline needs no suspend/resume event, and the first tick after any gap is naturally bounded. The idle contract is re-asserted (an empty timeline reports nothing).
- The record documents what is and is not proven: the timeline behavior is tested; the macOS App Nap policy itself (which the OS decides) is not something the framework controls, and the live suspension was not observed in this session.

## Consequences

- A 10-minute freeze costs one frame of animation progress, never a jump.
- A frame that is genuinely slow (> 250 ms) is also clamped - animations lag rather than skip - which is the honest choice: the process was not keeping up anyway.
- The clamp is public, so an app that wants a different bound can reason about it.
