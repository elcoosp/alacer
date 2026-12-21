#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M272 exit-criteria integration tests (ADR-0235): the async bridge.
//!
//! Four contracts, each checked here:
//!
//! - **spawn runs to completion** - a future spawned on the executor is
//!   polled until it finishes, and the signal receives its value;
//! - **the write is one batch** - the landed value reruns a bound effect
//!   exactly once (the M0 kill-switch reaching the async seam);
//! - **a dropped future never writes** - dropping the queued task leaves the
//!   signal untouched;
//! - **a panic does not corrupt the signal** - a panicking future unwinds
//!   through the executor, the signal keeps its old value, and it stays
//!   writable.
//!
//! The executor is a deterministic manual one: spawned tasks sit in queues
//! and complete only when the test polls them - no runtime, no wall clock.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

use alacer_core::arena::NodeId;
use alacer_core::flux::{Flux, batch_test_lock};
use alacer_core::mask::Change;
use alacer_core::task::{CustomExecutor, Executor, PinnedFuture, PinnedLocalFuture};
use alacer_core::{Get, Set};

type LocalTask = Pin<Box<dyn Future<Output = ()>>>;
type SendTask = Pin<Box<dyn Future<Output = ()> + Send>>;

thread_local! {
    /// The current thread's local queue: `spawn_local` pushes, `poll_local`
    /// drains and re-queues whatever is still pending.
    static LOCAL: RefCell<Vec<LocalTask>> = const { RefCell::new(Vec::new()) };
}

/// The process-wide `Send` queue: `spawn` pushes, whichever thread polls
/// drains. Empty between tests because the batch lock serializes them.
static SHARED: Mutex<Vec<SendTask>> = Mutex::new(Vec::new());

/// The manual executor: queues tasks, polls them exactly when asked.
#[derive(Clone, Copy, Default)]
struct ManualExecutor;

impl CustomExecutor for ManualExecutor {
    fn spawn(&self, future: PinnedFuture<()>) {
        SHARED.lock().unwrap().push(future);
    }

    fn spawn_local(&self, future: PinnedLocalFuture<()>) {
        LOCAL.with(|queue| queue.borrow_mut().push(future));
    }

    fn poll_local(&self) {
        poll_once();
    }
}

/// Installs the manual executor once per process. A second install answers
/// `AlreadySet` and is ignored: the one executor's queues are thread-local
/// where they must be, so every test thread sees its own.
fn install() {
    let _ = Executor::init_custom_executor(ManualExecutor);
}

/// A future that is pending `remaining` times before it answers - the
/// deterministic stand-in for a delay.
struct Yield {
    remaining: u8,
}

impl Yield {
    const fn new(remaining: u8) -> Self {
        Self { remaining }
    }
}

impl Future for Yield {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
        if self.remaining == 0 {
            Poll::Ready(())
        } else {
            self.remaining -= 1;
            Poll::Pending
        }
    }
}

fn noop_waker() -> Waker {
    Waker::noop().clone()
}

/// Polls every queued task exactly once, keeping the pending ones.
fn poll_once() {
    let waker = noop_waker();
    let mut cx = Context::from_waker(&waker);

    let tasks = LOCAL.with(|queue| std::mem::take(&mut *queue.borrow_mut()));
    let mut pending = Vec::new();
    for mut task in tasks {
        if task.as_mut().poll(&mut cx).is_pending() {
            pending.push(task);
        }
    }
    LOCAL.with(|queue| queue.borrow_mut().extend(pending));

    let tasks = {
        let mut queue = SHARED.lock().unwrap();
        std::mem::take(&mut *queue)
    };
    let mut pending = Vec::new();
    for mut task in tasks {
        if task.as_mut().poll(&mut cx).is_pending() {
            pending.push(task);
        }
    }
    SHARED.lock().unwrap().extend(pending);
}

/// Polls until both queues are empty (bounded: a task that never completes is
/// a test bug).
fn run_until_stalled() {
    for _ in 0..64 {
        let idle =
            LOCAL.with(|queue| queue.borrow().is_empty()) && SHARED.lock().unwrap().is_empty();
        if idle {
            return;
        }
        poll_once();
    }
    panic!("the executor did not stall within 64 polls");
}

#[test]
fn spawn_local_runs_a_future_to_completion_and_lands_the_value() {
    let _guard = batch_test_lock();
    install();
    let flux = Flux::new();
    let signal = flux.spawn_local_into_signal(async {
        Yield::new(2).await;
        vec![String::from("alpha"), String::from("beta")]
    });

    assert_eq!(signal.get(), None, "nothing lands before the future runs");
    run_until_stalled();
    assert_eq!(
        signal.get(),
        Some(vec![String::from("alpha"), String::from("beta")]),
        "the completed future's output is in the signal"
    );
}

#[test]
fn spawn_runs_on_the_global_executor_and_lands_the_value() {
    let _guard = batch_test_lock();
    install();
    let flux = Flux::new();
    let signal = flux.spawn_into_signal(async {
        Yield::new(1).await;
        40_u32 + 2
    });

    run_until_stalled();
    assert_eq!(signal.get(), Some(42));
}

#[test]
fn the_landed_write_is_one_batch() {
    let _guard = batch_test_lock();
    install();
    let mut flux = Flux::new();
    let node = NodeId::INVALID;
    let landed = flux.spawn_local_into_signal(async {
        Yield::new(1).await;
        5_i32
    });
    flux.bind(landed, node, |value: &Option<i32>| {
        if value.is_some() {
            Change::PAINT
        } else {
            Change::empty()
        }
    });
    flux.counters().reset();

    run_until_stalled();

    assert_eq!(landed.get(), Some(5));
    assert_eq!(
        flux.counters().effect_reruns(),
        1,
        "one batch: the spawn write reruns the effect exactly once"
    );
    assert_eq!(
        flux.take_pending_masks().get(&node),
        Some(&Change::PAINT),
        "the bound node is woken"
    );
}

#[test]
fn a_dropped_future_never_writes() {
    let _guard = batch_test_lock();
    install();
    let flux = Flux::new();
    let signal = flux.spawn_local_into_signal(async {
        Yield::new(1).await;
        9_i32
    });

    // Drop the queued task before it is ever polled.
    LOCAL.with(|queue| queue.borrow_mut().clear());
    run_until_stalled();

    assert_eq!(signal.get(), None, "a dropped future writes nothing");
}

#[test]
fn a_panicking_future_does_not_corrupt_the_signal() {
    let _guard = batch_test_lock();
    install();
    let flux = Flux::new();
    let signal = flux.spawn_local_into_signal(async {
        Yield::new(1).await;
        panic!("the future's own failure");
    });

    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run_until_stalled));
    assert!(caught.is_err(), "the panic propagated out of the executor");
    assert_eq!(signal.get(), None, "the write after the panic never ran");
    signal.set(Some(7));
    assert_eq!(signal.get(), Some(7), "the signal is still usable");
}
