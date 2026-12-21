#![allow(deprecated)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! The provenance graph's data ask (M276, ADR-0205): the counter runs
//! with the inspector attached, the clicks stream live tagged writes and
//! the edges they activate — and after the window closes, a scripted
//! client connects to the *same* server and asks the wire's provenance
//! control: `{"kind":"provenance"}`. The answer is one event carrying the
//! graph's three columns: the signal writes (signal, sequence, declared
//! origin), the reactive edges (binding, signal, node, queued masks), and
//! the latest frame's pass ledger beside its frame number. The embedded
//! client draws exactly this answer as the provenance graph panel
//! (write → node → pass).
//!
//! Run with `cargo run -p alacer --example inspector_provenance`, click a
//! few times, close the window — the walkthrough prints the answer in
//! the terminal. `ALACER_SOFTWARE=1` forces the softbuffer path (VMs,
//! CI, no-GPU machines).

use alacer::inspect::{InspectorOptions, attach_inspector};
use alacer::pipeline_default;
use alacer::platform::BackendPreference;
use alacer::widgets::{BoxedWidget as _, Button, Column, Label};
use alacer_core::flux::RenderBinding;
use reactive_graph::traits::GetUntracked as _;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::time::Duration;

fn main() {
    let mut pipeline = pipeline_default();
    let root = pipeline.mount_root(Column::new().gap(12.0).padding(16.0).boxed());

    let count = pipeline.flux().signal(0_i32);
    let binding = RenderBinding::new("Clicked 0 times".to_string());
    let label = pipeline.add_child(root, Label::bound(binding.clone()).boxed());
    // The provenance-tagged write handle: the click handler captures
    // this, not the pipeline — every write declares its origin, and the
    // inspector logs it before the edge fires (§13.3 "who wrote this
    // signal"). The graph's first column is these origins.
    let writer = pipeline.flux().writer();
    let _ = pipeline.add_child(
        root,
        Button::new("Increment")
            .on_click(move || {
                alacer_core::flux::Flux::batch_of(|| {
                    let current = count.try_get_untracked().unwrap_or_default();
                    writer.write(&count, current + 1, "user click");
                });
            })
            .boxed(),
    );

    pipeline.flux_mut().bind_value(
        count,
        label,
        &binding,
        alacer_core::Change::LAYOUT.union(alacer_core::Change::PAINT),
        |n: &i32| format!("Clicked {n} times"),
    );

    // Port 0: the provenance walkthrough binds its own port and prints
    // it — the demo canon's 9217 stays free for the other inspector
    // demos.
    let inspector = attach_inspector(
        &mut pipeline,
        InspectorOptions::new()
            .app("the provenance demo")
            .addr("127.0.0.1:0"),
    )
    .expect("the provenance demo's inspector binds");
    let port = inspector.port();
    println!(
        "inspector: {} — click a few times, then close the window",
        inspector.url()
    );

    if let Err(error) = alacer::run_window(
        pipeline,
        "Alacer provenance demo",
        (360.0, 200.0),
        backend_choice(),
    ) {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }

    // The window is closed; the inspector's accept loop still serves.
    // The late panel asks for the graph's data.
    provenance_walkthrough(port);
}

/// Connects to the running inspector, sends the `provenance` control, and
/// prints the answer — the writes, the edges, and the frame's passes.
/// Std-lib only: the protocol is the product, no client crate rides
/// along.
fn provenance_walkthrough(port: u16) {
    let Ok(mut socket) = TcpStream::connect(("127.0.0.1", port)) else {
        eprintln!("provenance walkthrough: the inspector's port went quiet; nothing to ask");
        return;
    };
    // The RFC 6455 handshake with the spec's own sample key.
    socket
        .write_all(
            b"GET /ws HTTP/1.1\r\nHost: localhost\r\n\
Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
        )
        .expect("handshake request");
    let mut reader = BufReader::new(socket.try_clone().expect("socket clone"));
    let mut status = String::new();
    reader.read_line(&mut status).expect("status line");
    assert!(status.starts_with("HTTP/1.1 101"), "upgraded: {status}");
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).expect("response header");
        if header.trim_end().is_empty() {
            break;
        }
    }
    let hello = read_text_frame(&mut reader).expect("hello");
    println!("server: {hello}");

    // The ask.
    let text = br#"{"kind":"provenance"}"#;
    let mut frame = vec![0x81_u8, 0x80 | u8::try_from(text.len()).unwrap_or_default()];
    frame.extend_from_slice(&[0_u8, 0, 0, 0]);
    frame.extend_from_slice(text);
    reader.get_ref().write_all(&frame).expect("provenance ask");

    // The answer: one event — writes → nodes → passes.
    reader
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(700)))
        .expect("read timeout");
    if let Ok(answer) = read_text_frame(&mut reader) {
        println!("provenance: {answer}");
    }
    println!(
        "provenance: each write names its signal and origin, each edge \
         the node it landed on, and the passes are the latest frame's \
         ledger — the graph the client's panel draws."
    );
}

/// Reads one server text frame (unmasked, RFC 6455) from the socket.
fn read_text_frame(reader: &mut BufReader<TcpStream>) -> std::io::Result<String> {
    let mut header = [0_u8; 2];
    reader.read_exact(&mut header)?;
    let length = usize::try_from(u64::from(header[1] & 0x7F)).unwrap_or_default();
    let mut payload = vec![0_u8; length];
    reader.read_exact(&mut payload)?;
    String::from_utf8(payload)
        .map_err(|error| std::io::Error::other(format!("utf-8 payload: {error}")))
}

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}
