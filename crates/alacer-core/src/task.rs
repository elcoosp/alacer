//! The async bridge (M272, ADR-0235): spawn futures on the app's executor and
//! land their results in flux signals.
//!
//! # The executor contract
//!
//! `any_spawner` owns **one global executor per process**, installed once by
//! the app (not by the framework) and never replaced:
//!
//! - [`Executor::spawn`] takes a `Send` future and may run it on any thread.
//! - [`Executor::spawn_local`] takes a `!Send` future and runs it on the
//!   thread that installed the executor - the UI thread for a GUI app.
//! - [`Executor::poll_local`] lets a polling executor make local progress; an
//!   executor that runs local tasks itself answers it as a no-op.
//!
//! Installation is a one-time global action returning
//! [`ExecutorError::AlreadySet`] on the second attempt. With no executor
//! installed, `spawn`/`spawn_local` panic in debug builds (the location is
//! reported) and are no-ops in release - so an app installs its executor
//! before it spawns anything.
//!
//! The two flux helpers below take the same split: [`Flux::spawn_into_signal`]
//! requires a `Send` future, [`Flux::spawn_local_into_signal`] does not but
//! must run where the local executor is polled (the UI thread). Both write
//! the completed value inside `reactive_graph`'s `batch`, so the write is one
//! coalesced flux batch and the bound views re-render exactly once.
//!
//! # Plugging in an executor
//!
//! Tokio (with `any_spawner`'s `tokio` feature enabled by the app):
//!
//! ```text
//! let runtime = tokio::runtime::Builder::new_multi_thread()
//!     .enable_all()
//!     .build()?;
//! runtime.block_on(async {
//!     Executor::init_tokio().expect("the executor is installed once");
//!     let flux = Flux::new();
//!     let rows = flux.spawn_into_signal(fetch_rows());
//!     // `spawn` lands on tokio's worker pool; read `rows` where the UI
//!     // binds it. `spawn_local` additionally needs a
//!     // `tokio::task::LocalSet` on the current thread - tokio's local
//!     // queue is per-LocalSet.
//! });
//! ```
//!
//! `async-std` has no built-in initializer in `any_spawner` 0.3; install a
//! [`CustomExecutor`] over it instead (the same shape the deterministic
//! example and tests use):
//!
//! ```text
//! thread_local! {
//!     static LOCAL_POOL: RefCell<LocalPool> = RefCell::new(LocalPool::new());
//! }
//!
//! struct AsyncStd;
//!
//! impl CustomExecutor for AsyncStd {
//!     fn spawn(&self, future: PinnedFuture<()>) { async_std::task::spawn(future); }
//!     fn spawn_local(&self, future: PinnedLocalFuture<()>) {
//!         // async-std's executor is a thread pool: local futures ride a
//!         // single-threaded LocalPool driven on the UI thread.
//!         LOCAL_POOL.with(|pool| pool.borrow().spawner().spawn_local(future));
//!     }
//!     fn poll_local(&self) {
//!         LOCAL_POOL.with(|pool| pool.borrow_mut().run_until_stalled());
//!     }
//! }
//!
//! Executor::init_custom_executor(AsyncStd).expect("the executor is installed once");
//! ```
//!
//! A test that needs a deterministic executor installs a thread-local one
//! with [`Executor::init_local_custom_executor`] and drives it with
//! [`Executor::poll_local`] - no real runtime, no wall clock.

use std::future::Future;

use reactive_graph::effect::batch;
use reactive_graph::traits::Set;

use crate::flux::{Flux, FluxRwSignal};

pub use any_spawner::{CustomExecutor, Executor, ExecutorError, PinnedFuture, PinnedLocalFuture};

/// Spawns a `Send` future on the app's global executor.
///
/// # Panics
///
/// If no executor has been installed, in debug builds (see the module docs).
pub fn spawn(future: impl Future<Output = ()> + Send + 'static) {
    Executor::spawn(future);
}

/// Spawns a `!Send` future on the app's global executor's local queue.
///
/// # Panics
///
/// If no executor has been installed, in debug builds (see the module docs).
pub fn spawn_local(future: impl Future<Output = ()> + 'static) {
    Executor::spawn_local(future);
}

impl Flux {
    /// Spawns `future` on the app's global executor and lands its output in a
    /// new signal: [`None`] until the future completes, then [`Some`] of the
    /// value, written inside one `batch`.
    ///
    /// The future must be `Send` because [`Executor::spawn`] may run it on a
    /// worker thread; the signal is `Send + Sync`, so the write is safe from
    /// there and the ordinary flux batch wakes the bound views.
    ///
    /// # Panics
    ///
    /// If no executor has been installed, when the spawn happens (debug
    /// builds; see the module docs).
    #[must_use]
    pub fn spawn_into_signal<T, F>(&self, future: F) -> FluxRwSignal<Option<T>>
    where
        T: Send + Sync + 'static,
        F: Future<Output = T> + Send + 'static,
    {
        let signal = self.signal(None::<T>);
        Executor::spawn(async move {
            let value = future.await;
            batch(|| signal.set(Some(value)));
        });
        signal
    }

    /// The local twin of [`Flux::spawn_into_signal`]: `future` need not be
    /// `Send`, but the local executor must be polled on the thread that
    /// installed it (the UI thread) - [`Executor::poll_local`] for a polling
    /// executor.
    ///
    /// # Panics
    ///
    /// If no executor has been installed, when the spawn happens (debug
    /// builds; see the module docs).
    #[must_use]
    pub fn spawn_local_into_signal<T, F>(&self, future: F) -> FluxRwSignal<Option<T>>
    where
        T: Send + Sync + 'static,
        F: Future<Output = T> + 'static,
    {
        let signal = self.signal(None::<T>);
        Executor::spawn_local(async move {
            let value = future.await;
            batch(|| signal.set(Some(value)));
        });
        signal
    }
}
