//! The main-thread contract: which doors belong to the thread that owns the
//! frame loop, and how a debug build proves it (M180, ADR-0181).
//!
//! Alacer's retained tree, its ten passes, and its paint are single-threaded
//! by contract (architecture §14.3): the arena is mutated by the thread that
//! owns the pipeline, the pass pipeline runs on that same thread, and the
//! inspector's session threads read the causal rings it publishes. The
//! contract is documented in `docs/production/threading.md`; this module is
//! its executable half.
//!
//! [`ThreadOwner`] records the thread that built a main-thread-only object
//! and checks, at every covered door, that the caller is still that thread.
//! The check is debug-only: in release builds the type is a zero-sized no-op
//! and each check compiles to nothing (`cfg(debug_assertions)`), so the
//! contract costs the shipped binary no bytes and no branches.
//!
//! A violation is a caller bug, not a runtime condition: the panic names the
//! door, the owning thread, the reaching thread, and the contract document.

/// The thread that owns one main-thread-only object.
///
/// Built beside the object (the [`crate::arena::Arena`] and the
/// [`crate::passes::PassPipeline`] each carry one) and consulted by every
/// door the contract covers. In release builds this is a zero-sized no-op:
/// the recorded id is compiled out with `cfg(debug_assertions)`.
///
/// The type is `Send + Sync` because a [`std::thread::ThreadId`] is; moving
/// it to another thread is exactly how a test proves the check fires.
#[derive(Debug, Clone, Copy)]
pub struct ThreadOwner {
    #[cfg(debug_assertions)]
    thread: std::thread::ThreadId,
}

impl Default for ThreadOwner {
    fn default() -> Self {
        Self::new()
    }
}

impl ThreadOwner {
    /// Records the current thread as the owner.
    ///
    /// In release builds this records nothing and returns the zero-sized
    /// owner.
    #[must_use]
    pub fn new() -> Self {
        Self {
            #[cfg(debug_assertions)]
            thread: std::thread::current().id(),
        }
    }

    /// Asserts that the caller is the owning thread.
    ///
    /// `door` names the checked door (`"Arena::set_root"`,
    /// `"PassPipeline::tick"`) so the panic points at the contract entry.
    ///
    /// # Panics
    ///
    /// In debug builds, when the caller is not the thread that built the
    /// owner: the retained tree and the pass pipeline are main-thread-only
    /// (see `docs/production/threading.md`). In release builds this never
    /// panics and compiles to nothing.
    #[inline]
    pub fn assert_current(&self, door: &str) {
        #[cfg(debug_assertions)]
        self.check_current(door);
        #[cfg(not(debug_assertions))]
        let _ = door;
    }

    #[cfg(debug_assertions)]
    fn check_current(self, door: &str) {
        let current = std::thread::current();
        assert!(
            self.thread == current.id(),
            "{door} is main-thread-only: the object is owned by {:?}, but the door was \
             reached from {:?} ({:?}). Alacer's retained tree, passes, and paint run on \
             the thread that owns the frame loop; see docs/production/threading.md",
            self.thread,
            current.id(),
            current.name().unwrap_or("<unnamed>")
        );
    }
}

#[cfg(test)]
mod tests {
    use super::ThreadOwner;

    #[test]
    fn the_owner_answers_its_own_thread() {
        let owner = ThreadOwner::new();
        owner.assert_current("ThreadOwner::assert_current");
    }

    #[test]
    fn a_worker_thread_is_refused() {
        let owner = ThreadOwner::new();
        let reached = std::thread::spawn(move || {
            std::panic::catch_unwind(move || owner.assert_current("ThreadOwner::assert_current"))
                .is_err()
        })
        .join()
        .expect("the worker only catches the panic");
        #[cfg(debug_assertions)]
        assert!(reached, "the debug check refuses a worker thread");
        #[cfg(not(debug_assertions))]
        assert!(!reached, "the release check is a no-op");
    }
}
