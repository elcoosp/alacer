# From iced

iced is an Elm-style architecture: your app returns a `Message` enum, an
`update` function mutates state, and a `view` function rebuilds the UI. Alacer
keeps the declarative view but replaces the message plumbing with signals.

| iced | Alacer |
| --- | --- |
| `Message` enum | the handler closure, or a signal write |
| `update(&mut self, message)` | a handler that writes a signal |
| `view(&self) -> Element` | a view function (or an `rsx!` tree) |
| `Task` / subscription | an effect, or the async bridge |
| `Command::perform` | an effect that lands in the frame via signals |
| theme | the `ThemeSeam` the paint roles borrow |

The long-form guide is
[`docs/migration/from-iced.md`](https://github.com/elcoosp/alacer/blob/main/docs/migration/from-iced.md).
The mental shift: there is no central `update` funnel. A handler writes the
state it owns, the write queues masks, and only the nodes those masks name
pay for the frame.

Continue with [Flux](../concepts/flux.md) and
[the pass contract](../concepts/pass-contract.md).
