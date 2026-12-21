# Accessibility by construction

Accessibility is not a feature tier in Alacer; it is the type contract.

- **Required at the type level.** `role()` and `label()` have no defaults, so
  an unnamed or unroled widget cannot exist. The derive generates them, and
  the generated pair is the only thing it generates.
- **One snapshot, incremental.** Pass 9 builds a `TreeSnapshot` of every
  node (role, name, bounds, value, state, actions) plus a node-only
  `A11yDelta`. The sink maps that onto AccessKit, and only dirty nodes are
  sent.
- **Actions are a vocabulary.** The AT's asks (`DefaultPress`, `Increment`,
  `SetValue`, `ScrollDown`, ...) map onto widget doors that answer or refuse
  with a named reason. Refusal is data, never a collapsed `false`.
- **The word is advertised.** Each widget declares which asks it answers
  (`A11yActions`), and an unavailable control advertises nothing. An AT
  reads the capability before it tries the door.
- **Tests query the tree.** The testing harness's only official query API is
  the a11y tree: `find`, `find_all`, `by_role`, `by_name`, and the action
  route. Tests never reach into widget internals.

Read
[architecture §11 (accessibility: a type-level contract)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#11-accessibility--a-type-level-contract)
and
[§11.1 (the contract, ADR-5)](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#111-the-contract-adr-5).
The platform mapping is the adapter's job, not core's; the DAG checker
enforces that `alacer-core` never learns the word "accesskit".

## Try it

```sh
cargo run -p alacer --example descriptions
cargo run -p alacer --example at_horizontal
cargo run -p alacer --example tri_state
```
