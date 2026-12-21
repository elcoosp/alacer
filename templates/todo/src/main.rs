//! A todo app: a signal of items, a keyed `rsx!` list, a filter and a bound
//! footer. State lives in the flux; the view is rebuilt from it and the
//! reconciler keeps the rows that survive a filter by key.
//!
//! Run with `cargo run`. `ALACER_SOFTWARE=1` forces the software backend.

use alacer::core::{GetUntracked as _, Set as _};
use alacer::pipeline_default;
use alacer::platform::{AlacerApp, BackendPreference, PatchChannel};
use alacer::prelude::*;
use alacer::view::PropValue;
use alacer::widgets::{TodoFilter, TodoItem};
use std::cell::RefCell;
use std::rc::Rc;

/// The wake seam: fires the patch channel after a write batch, so the window
/// runs exactly one scoped re-render per interaction.
type Wake = Option<Rc<dyn Fn()>>;

fn todo_view(
    todos: &FluxRwSignal<Vec<TodoItem>>,
    filter: &FluxRwSignal<TodoFilter>,
    footer: &RenderBinding<String>,
    wake: Option<&Rc<dyn Fn()>>,
) -> ViewNode {
    let items = todos.try_get_untracked().unwrap_or_default();
    let filter_state = filter.try_get_untracked().unwrap_or(TodoFilter::All);
    // Key by *original* index: the LIS keeps survivors in place, and the
    // handlers carry the list index, not the display one.
    let visible: Vec<(u64, usize, TodoItem)> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| filter_state.shows(item))
        .map(|(index, item)| (u64::try_from(index).unwrap_or(u64::MAX), index, item.clone()))
        .collect();

    let filter_handle = *filter;
    let wake_owned = wake.cloned();
    let wake_submit = wake_owned.clone();
    let submit_todos = *todos;
    let wake_filter = wake_owned.clone();
    let wake_toggle = wake_owned.clone();
    let toggle_todos = *todos;
    let wake_delete = wake_owned;
    let delete_todos = *todos;

    rsx! {
        column { padding: 16.0, gap: 10.0,
            text_input {
                name: "Add a todo",
                placeholder: "What needs doing?",
                on_submit: PropValue::TextHandler(Rc::new(RefCell::new(move |text: &str| {
                    let label = text.trim();
                    if label.is_empty() {
                        return;
                    }
                    Flux::batch_of(|| {
                        let mut next = submit_todos.try_get_untracked().unwrap_or_default();
                        next.push(TodoItem { done: false, label: label.to_string() });
                        submit_todos.set(next);
                    });
                    if let Some(wake) = &wake_submit {
                        wake();
                    }
                }))),
            }
            for (key, index, item) in visible.into_iter() {
                row { key: key, gap: 8.0,
                    checkbox {
                        name: item.label.clone(),
                        checked: item.done,
                        on_toggle: PropValue::FlagHandler({
                            let todos = toggle_todos;
                            let wake = wake_toggle.clone();
                            Rc::new(RefCell::new(move |checked: bool| {
                                Flux::batch_of(|| {
                                    let mut next = todos.try_get_untracked().unwrap_or_default();
                                    if let Some(todo) = next.get_mut(index) {
                                        todo.done = checked;
                                    }
                                    todos.set(next);
                                });
                                if let Some(wake) = &wake {
                                    wake();
                                }
                            }))
                        }),
                    }
                    label { text: item.label.clone() }
                    button {
                        text: "Delete",
                        on_click: PropValue::Handler({
                            let todos = delete_todos;
                            let wake = wake_delete.clone();
                            Rc::new(RefCell::new(move || {
                                Flux::batch_of(|| {
                                    let mut next = todos.try_get_untracked().unwrap_or_default();
                                    if index < next.len() {
                                        next.remove(index);
                                    }
                                    todos.set(next);
                                });
                                if let Some(wake) = &wake {
                                    wake();
                                }
                            }))
                        }),
                    }
                }
            }
            row { gap: 8.0,
                for word in [TodoFilter::All, TodoFilter::Active, TodoFilter::Completed].into_iter() {
                    button {
                        text: word.name(),
                        on_click: PropValue::Handler({
                            let filter = filter_handle;
                            let wake = wake_filter.clone();
                            Rc::new(RefCell::new(move || {
                                Flux::batch_of(|| filter.set(word));
                                if let Some(wake) = &wake {
                                    wake();
                                }
                            }))
                        }),
                    }
                }
            }
            label { binding: footer.clone() }
        }
    }
}

fn main() {
    let mut pipeline = pipeline_default();
    let channel = PatchChannel::new();

    // State outside the view generation: the ADR-7 state-owner contract.
    let wake: Wake = Some(Rc::new({
        let channel = channel.clone();
        move || channel.fire()
    }));
    let todos = pipeline.flux().signal(Vec::<TodoItem>::new());
    let filter = pipeline.flux().signal(TodoFilter::All);
    let footer = RenderBinding::new("0 items left".to_string());

    let mut root = alacer::mount_view(
        &todo_view(&todos, &filter, &footer, wake.as_ref()),
        &mut pipeline,
    );
    let footer_node = *pipeline
        .arena()
        .children(root.root_id())
        .last()
        .expect("the todo view mounts a footer label");
    pipeline.flux_mut().bind_value(
        todos,
        footer_node,
        &footer,
        Change::LAYOUT.union(Change::PAINT),
        |todos: &Vec<TodoItem>| {
            let remaining = todos.iter().filter(|item| !item.done).count();
            format!("{remaining} items left")
        },
    );

    // Seed the demo state, then land it with the same scoped re-render a
    // user interaction fires.
    Flux::batch_of(|| {
        todos.set(vec![
            TodoItem { done: false, label: "Read the pass contract".to_string() },
            TodoItem { done: true, label: "Run the todo template".to_string() },
        ]);
    });
    let _ = root.update(
        &todo_view(&todos, &filter, &footer, wake.as_ref()),
        &mut pipeline,
    );

    let hook_wake = wake;
    let mut app = AlacerApp::new(pipeline, "Alacer todo", (360.0, 520.0), backend_choice());
    app.set_patch_hook(Box::new(move |pipeline| {
        let _ = root.update(
            &todo_view(&todos, &filter, &footer, hook_wake.as_ref()),
            pipeline,
        );
    }));
    if let Err(error) = app.with_patch_channel(channel).run() {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}
