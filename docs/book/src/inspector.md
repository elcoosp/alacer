# The Causality inspector

The **Causality inspector** answers the three questions a UI developer asks
most: *why did this render*, *who wrote this value*, and *who subscribes to
it*. It is a live WebSocket panel over a bounded, secret-free causal log.

What the log carries:

- **Facts per tier**: frames, writes, focus, edits, values, settings, themes,
  announcements, cursor changes, patches, and refusals. One fact per
  change, never per frame.
- **Rings, not streams**: each tier is a bounded ring with a named capacity,
  and a flood evicts rather than grows.
- **Named refusals**: a refused frame, focus move, or value write is a
  record with a species, never a silent `false`.
- **No secrets**: values are described, never carried. A secure field's text
  never reaches the wire.
- **Queries that read without disturbing**: the tree dump, find, hit,
  region, path, siblings, and descendants asks all answer without opening a
  pass.

Run the demo:

```sh
cargo run -p alacer --example inspector_demo
cargo run -p alacer --example inspector_find
cargo run -p alacer --example inspector_provenance
```

The wire protocol, the ask vocabulary, and the version rules are documented in
[`docs/inspector-protocol.md`](https://github.com/elcoosp/alacer/blob/main/docs/inspector-protocol.md);
the design is argued in
[architecture §13.3](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#133-the-causality-inspector).
