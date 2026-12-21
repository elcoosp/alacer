# The pass contract

Terms: pass, sink

A frame is not a callback soup. It is a fixed, ordered sequence of ten named
passes, each an explicit tree traversal with its own mask input and its own
output. None of them mutates another's state behind its back, and each can be
traced, timed and skipped on its own.

## The mental model: ten clerks, one ledger

Imagine ten clerks sharing one ledger. Each clerk is allowed to read and
write only the columns they own:

| #  | Pass               | Consumes                    | Produces                                              |
| -- | ------------------ | --------------------------- | ----------------------------------------------------- |
| 1  | `event`            | platform input              | handler calls; masks queued by writes                 |
| 2  | `update_focusable` | `STRUCTURE`                 | the focus-candidate list                              |
| 3  | `update_focus`     | focus diffs                 | the active focus, the IME area                        |
| 4  | `mutate`           | queued mutations            | applied widget changes; masks merged on guard drop     |
| 5  | `style`            | `LAYOUT` / `PAINT`          | resolved style values                                 |
| 6  | `layout`           | `LAYOUT`                    | geometry: absolute bounds per node                     |
| 7  | `compose`          | geometry, scroll offsets    | final rects; translation-only updates                  |
| 8  | `paint`            | `PAINT`                     | re-committed journal layers, replayed clean layers     |
| 9  | `accessibility`    | `A11Y`                      | the node-only `TreeSnapshot` delta and advertised actions |
| 10 | `action`           | an AT `ActionRequest`       | the widget's answer (a side-channel, never masks)      |

`event` and `action` are dispatch-driven: `event` routes the frame's batched
input before the tick, and `action` runs when assistive technology delivers an
ask. The other eight are driven by `PassPipeline::tick`, in the order
`mutate → update_focusable → update_focus → style → layout → compose → paint →
accessibility` (`PassKind::tick_order`). The contract table in the
specification lists `event` first because it describes the *frame*, not the
tick; the event dispatch has already happened by the time the tick starts.

```mermaid
flowchart TB
    E["event (dispatch)"] --> M["mutate"]
    M --> UF["update_focusable"]
    UF --> U["update_focus"]
    U --> S["style"]
    S --> L["layout"]
    L --> C["compose"]
    C --> P["paint"]
    P --> A["accessibility"]
    A -.-> ACT["action (dispatch)"]
```

Two properties fall out of the ordering. First, focus is resolved *after*
structure changed and *before* style and layout read it, so a control that
became unavailable loses focus in the same frame it disappeared. Second,
accessibility runs last, so the snapshot it builds describes the tree the
frame actually produced, not the tree the event handlers thought they had.

## A runnable example

```rust
use alacer::core::passes::PassKind;

let tick = PassKind::tick_order();
assert_eq!(tick.len(), 8);
assert_eq!(tick[0], PassKind::Mutate);
assert_eq!(tick[7], PassKind::Accessibility);

// The two dispatch-driven entry points are passes too, just not tick passes.
assert_eq!(PassKind::Event.name(), "event");
assert_eq!(PassKind::Action.name(), "action");
println!("{} -> {}", tick[0].name(), tick[7].name());
// => mutate -> accessibility
```

## Common mistakes

- **Doing work in the wrong pass.** Measuring in `paint`, mutating in
  `style`, or building a11y nodes in `event` all work until the day the
  ordering changes. Each pass owns a column; a change that needs two passes
  is expressed as masks, not as cross-pass mutation.
- **Reading a mask another pass will drain.** A pass sees what is pending
  when it runs. Saving a mask for later is a bug: the next pass may clear
  the bits, and the ledger is not a mailbox.
- **Skipping the focus passes.** They are cheap and they are the reason a
  disabled control is not a Tab stop. Removing them to save time trades a
  correctness invariant for nanoseconds.
- **Treating `action` as a mask producer.** An AT ask is routed and answered;
  a refusal queues nothing and fires nothing. A widget that answers `true`
  must actually have done the work.
- **Assuming a pass ran because it is in the ledger.** The ledger records
  every tick pass, ran or skipped; `PassRun::ran` is the answer, and the
  idle frame is the case where none of the eight had work.

The contract, the ordering rules and why each pass owns what it owns are
specified in
[architecture §7.2](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#72-the-pass-contract).
The layer that feeds the masks into it is [Flux](flux.md).
