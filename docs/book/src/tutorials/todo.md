# Todo

**Goal:** grow the counter into a list app: a view DSL, keyed reconciliation,
and an accessibility tree that carries the app's state. This chapter is a
compact version of `crates/alacer/examples/todo.rs`; the full example adds
the footer memo, the clear-completed door, and the patch channel that
re-renders in a window.

Run it:

```sh
cargo run -p alacer --example todo
```

## The code

A marked subset of `crates/alacer/examples/todo.rs`: the wake seam, the
delete button, the empty-state branch, the clear-completed door and the
windowed driver are left to the full example (linked above), which is the
same view with every door wired.

```rust
use alacer::core::flux::Flux;
use alacer::core::{FluxRwSignal, RenderBinding};
use alacer::pipeline_default;
use alacer::prelude::*;
use alacer::view::PropValue;
use alacer::widgets::{TodoFilter, TodoItem};
use reactive_graph::traits::{GetUntracked as _, Set as _};
use std::cell::RefCell;
use std::rc::Rc;

fn todo_view(
    todos: &FluxRwSignal<Vec<TodoItem>>,
    filter: &FluxRwSignal<TodoFilter>,
    footer: &RenderBinding<String>,
) -> ViewNode {
    let items = todos.try_get_untracked().unwrap_or_default();
    let filter_state = filter.try_get_untracked().unwrap_or(TodoFilter::All);
    // Key by *original* index so the LIS keeps survivors in place.
    let visible: Vec<(u64, usize, TodoItem)> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| filter_state.shows(item))
        .map(|(index, item)| (u64::try_from(index).unwrap_or(u64::MAX), index, item.clone()))
        .collect();
    let todos_handle = *todos;
    let filter_handle = *filter;

    rsx! {
        column { padding: 16.0, gap: 12.0,
            text_input {
                name: "Add a todo",
                on_submit: PropValue::TextHandler(Rc::new(RefCell::new(move |text: &str| {
                    let label = text.trim();
                    if label.is_empty() {
                        return;
                    }
                    Flux::batch_of(|| {
                        let mut next = todos_handle.try_get_untracked().unwrap_or_default();
                        next.push(TodoItem { done: false, label: label.to_string() });
                        todos_handle.set(next);
                    });
                }))),
            }
            column { gap: 8.0,
                for (key, index, item) in visible.into_iter() {
                    row { key: key, gap: 8.0,
                        checkbox {
                            name: item.label.clone(),
                            checked: item.done,
                            on_toggle: PropValue::FlagHandler({
                                let todos = *todos;
                                Rc::new(RefCell::new(move |checked: bool| {
                                    Flux::batch_of(|| {
                                        let mut next = todos.try_get_untracked().unwrap_or_default();
                                        if let Some(todo) = next.get_mut(index) {
                                            todo.done = checked;
                                        }
                                        todos.set(next);
                                    });
                                }))
                            }),
                        }
                        label { text: item.label.clone() }
                    }
                }
            }
            row { gap: 8.0,
                for word in [TodoFilter::All, TodoFilter::Active, TodoFilter::Completed].into_iter() {
                    button {
                        text: word.name(),
                        on_click: PropValue::Handler(Rc::new(RefCell::new(move || {
                            Flux::batch_of(|| filter_handle.set(word));
                        }))),
                    }
                }
            }
            label { binding: footer.clone() }
        }
    }
}

fn main() {
    let mut pipeline = pipeline_default();
    let todos = pipeline.flux().signal(vec![
        TodoItem { done: false, label: "Learn the pass contract".to_string() },
        TodoItem { done: true, label: "Read the glossary".to_string() },
    ]);
    let filter = pipeline.flux().signal(TodoFilter::All);
    let footer = RenderBinding::new("1 item left".to_string());
    let mut root = alacer::mount_view(&todo_view(&todos, &filter, &footer), &mut pipeline);
    let _ = root.update(&todo_view(&todos, &filter, &footer), &mut pipeline);
    println!("mounted the todo view at {:?}", root.root_id());
}
```

## What happened in the pipeline

- **One write batch per interaction.** Submit, toggle, and filter all wrap
  their writes in `Flux::batch_of`, so each interaction is one scoped
  re-render.
- **Keys are identity.** The rows are keyed by original index, so a filter
  change moves survivors and never rewrites them. The handler carries the
  list index, not the display index.
- **The view is rebuilt, the tree is reconciled.** `todo_view` returns a
  fresh tree from the signal state every time; the reconciler diffs it
  against the mounted tree by key and mounts, moves, or removes exactly the
  difference.
- **The tree is the test API.** Every control is reachable, named, and
  stateful in the a11y tree: the checkbox announces `Toggled`, and the
  filter buttons name themselves.

## Exercise

Give each row a delete button that removes `next[index]` inside a
`batch_of` (the full example does exactly this), then check with a filter
active that deleting a *filtered* row removes the right item. Why does the
handler need the original index?

Next: [Dashboard](dashboard.md), or [views and identity](../concepts/views-and-identity.md)
for the reconciler's contract.
