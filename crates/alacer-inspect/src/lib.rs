// The M167 panic policy (ADR-0172): `unwrap`/`expect`/`panic!` are denied in
// library code, and inline test modules keep them for test ergonomics.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

//! Alacer's Causality inspector (§13.3, ADR-0010): the devtools crate that
//! answers *why*, not just *what*.
//!
//! Three parts, each independently testable:
//!
//! - [`recorder::CausalRecorder`] — the [`alacer_core::InspectObserver`]
//!   implementation the pipeline forwards into: bounded ring buffers of
//!   frames, edges, writes, and inputs (every buffer has an eviction policy
//!   and a test that proves it, §14.3), plus the wire-shaped broadcast queue
//!   the server's sessions drain.
//! - [`server::InspectorServer`] — a dependency-light WebSocket server
//!   (RFC 6455 over `std::net`) serving the embedded single-file HTML client
//!   at `GET /` and streaming the documented protocol at `GET /ws`
//!   (`docs/inspector-protocol.md` is normative).
//! - [`wire`] — the versioned JSON vocabulary clients code against; the core
//!   vocabulary (`alacer_core::inspect`) never leaks onto the wire.
//!
//! The assembly those parts imply ships as one door ([`attach_inspector`],
//! M83): the recorder into the observer slot, the server bound *before*
//! the observer installs (a refused attach changes nothing), and the
//! accept loop on its own named thread. The hand-spelled form stays honest
//! and available (schematic — the facade owns the real pipeline assembly):
//!
//! ```text
//! let recorder = CausalRecorder::new("demo");
//! pipeline.set_observer(Box::new(recorder.clone_handle()));
//! let server = InspectorServer::bind("127.0.0.1:0", recorder.clone(), "demo")?;
//! let url = server.url();                   // http://127.0.0.1:{port}/
//! std::thread::spawn(move || server.serve_forever());
//! // … run the app; open `url` in a browser.
//! ```
//!
//! Overhead is opt-in (§13.3): a pipeline without an observer records
//! nothing, and every buffer is bounded whatever the app does.

pub mod attach;
pub mod recorder;
pub mod server;
pub mod trace;
pub mod wire;

pub use attach::{
    InspectorAttachError, InspectorHandle, InspectorOptions, InspectorProbe, LazyInspector,
    attach_inspector,
};
pub use recorder::{CausalRecorder, RecorderHandle};
pub use server::{InspectorServer, OriginAllowlist};
pub use trace::{TRACE_DISPLAY_TIME_UNIT, TRACE_PROCESS_ID, TRACE_THREAD_ID, chrome_trace};
pub use wire::{PROTOCOL_VERSION, WireEvent};
