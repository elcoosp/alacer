//! The async bridge driven from the consumer side (M272, ADR-0235): a
//! simulated fetch yields a few times, lands its rows in a signal, and the
//! bound label re-renders once with the list.
//!
//! The beat the example shows: a future is not a second update path. It runs
//! on the app's one executor, and its result enters the UI through the same
//! flux batch a click's write does:
//!
//! - a tiny manual executor implements [`CustomExecutor`]: local tasks queue
//!   in a thread-local and complete only when the demo polls them, so the
//!   run is deterministic and there is no runtime or wall clock;
//! - [`FetchRows`] is the simulated network read - pending `TICKS` times,
//!   then the rows;
//! - `Flux::spawn_local_into_signal` spawns it and hands back a signal that is
//!   `None` until the fetch completes, then `Some(rows)`;
//! - `bind_value` maps that signal into the label's [`RenderBinding`], so the
//!   landing write queues `LAYOUT | PAINT` once and the view shows the list.
//!
//! Run with `cargo run -p alacer --example async_fetch`. The example is
//! headless - the real pass pipeline with the software raster, no window
//! (A4) - and its assertions run on every CI test pass.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use alacer_core::Change;
use alacer_core::flux::RenderBinding;
use alacer_core::task::{CustomExecutor, Executor, PinnedFuture, PinnedLocalFuture};
use alacer_testing::TestHarness;
use alacer_widgets::{BoxedWidget as _, Column, Label};

/// How many polls the simulated fetch stays pending: the fake latency.
const TICKS: u8 = 3;

type LocalTask = Pin<Box<dyn Future<Output = ()>>>;

thread_local! {
    /// The demo's local queue: what `spawn_local` hands the executor.
    static QUEUE: RefCell<Vec<LocalTask>> = const { RefCell::new(Vec::new()) };
}

/// A single-threaded manual executor: it never runs a task on its own, the
/// demo's `poll_local` loop is the only clock.
#[derive(Clone, Copy, Default)]
struct DemoExecutor;

impl CustomExecutor for DemoExecutor {
    fn spawn(&self, future: PinnedFuture<()>) {
        // The demo has one thread, so a `Send` task rides the same queue.
        QUEUE.with(|queue| queue.borrow_mut().push(future));
    }

    fn spawn_local(&self, future: PinnedLocalFuture<()>) {
        QUEUE.with(|queue| queue.borrow_mut().push(future));
    }

    fn poll_local(&self) {
        let tasks = QUEUE.with(|queue| std::mem::take(&mut *queue.borrow_mut()));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        let mut pending = Vec::new();
        for mut task in tasks {
            if task.as_mut().poll(&mut cx).is_pending() {
                pending.push(task);
            }
        }
        QUEUE.with(|queue| queue.borrow_mut().extend(pending));
    }
}

fn noop_waker() -> std::task::Waker {
    std::task::Waker::noop().clone()
}

/// The simulated fetch: pending [`TICKS`] polls, then the rows.
struct FetchRows {
    remaining: u8,
}

impl FetchRows {
    const fn new() -> Self {
        Self { remaining: TICKS }
    }

    const fn rows() -> [&'static str; 3] {
        ["alpha", "beta", "gamma"]
    }
}

impl Future for FetchRows {
    type Output = Vec<String>;

    fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
        if self.remaining == 0 {
            Poll::Ready(Self::rows().iter().map(|row| (*row).to_string()).collect())
        } else {
            self.remaining -= 1;
            Poll::Pending
        }
    }
}

fn main() {
    // The app plugs its executor once; the demo's manual one is deterministic.
    let _ = Executor::init_custom_executor(DemoExecutor);

    let mut harness = TestHarness::new(360.0, 220.0);
    let root = harness.mount(Column::new().gap(4.0).padding(12.0).boxed());

    // The label is mounted once and tracks the binding - the fetch never
    // rebuilds the view, it writes a value.
    let summary = RenderBinding::new(String::from("fetching..."));
    let label = harness.add_child(root, Label::bound(summary.clone()).boxed());

    let fetched = harness
        .pipeline()
        .flux()
        .spawn_local_into_signal(FetchRows::new());
    harness.pipeline_mut().flux_mut().bind_value(
        fetched,
        label,
        &summary,
        Change::LAYOUT.union(Change::PAINT),
        |rows: &Option<Vec<String>>| match rows {
            None => String::from("fetching..."),
            Some(rows) => rows.join("\n"),
        },
    );
    harness.settle();

    assert_eq!(&*summary.read(), "fetching...", "nothing landed yet");

    // Drive the executor one poll per simulated tick, then let the frame
    // pipeline consume the masks the landing write queued.
    for _ in 0..=TICKS {
        Executor::poll_local();
    }
    harness.settle();

    assert_eq!(
        &*summary.read(),
        "alpha\nbeta\ngamma",
        "the fetch's rows landed and the label re-rendered"
    );
    let pixmap = harness.pixels();
    assert!(
        pixmap.width() > 0 && pixmap.height() > 0,
        "the list painted"
    );

    println!("async fetch landed:");
    for row in FetchRows::rows() {
        println!("  - {row}");
    }
}
