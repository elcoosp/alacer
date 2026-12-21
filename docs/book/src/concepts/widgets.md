# Widgets

A widget is a Rust type implementing the `Widget` contract. Two methods are
required and deliberately not defaultable:

```text
fn role(&self) -> Role;
fn label(&self) -> LabelSource;
```

An unnamed widget does not compile. That single rule is most of Alacer's
accessibility story: there is no path to a widget the tree cannot describe.
Everything else has a default: size, paint, state, value, actions,
availability, cursor. A widget overrides exactly the answers it has.

The derive macro generates the boilerplate pair:

```rust,ignore
// ignore: the derive needs a real Widget impl body (measure, paint, ...);
// see docs/production/custom-widgets.md for the complete walkthrough.
#[derive(Widget)]
#[widget(role = "button")]
struct SaveButton;
```

The custom-widget guide is
[`docs/production/custom-widgets.md`](https://github.com/elcoosp/alacer/blob/main/docs/production/custom-widgets.md);
the contract is
[architecture §11.1](https://github.com/elcoosp/alacer/blob/main/docs/architecture.md#111-the-contract-adr-5).
The shipped vocabulary is next in
[the examples gallery](../reference/examples.md).
