//! The async bridge (M272, ADR-0235): spawn futures on the app's executor.
//!
//! The facade re-exports core's bridge here, so an app writes
//! `alacer::task::{Executor, spawn, spawn_local}` and never names
//! `any_spawner` itself. The executor contract - one global executor per
//! process, `spawn` for `Send` futures, `spawn_local` for UI-thread ones, the
//! tokio/async-std wiring - is documented on [`alacer_core::task`].
//!
//! The flux half rides the signal methods: `Flux::spawn_into_signal` and
//! `Flux::spawn_local_into_signal` run a future and land its output in a
//! signal inside one batch, waking the bound views exactly once.

pub use alacer_core::task::{
    CustomExecutor, Executor, ExecutorError, PinnedFuture, PinnedLocalFuture, spawn, spawn_local,
};
