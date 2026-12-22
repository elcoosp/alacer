//! M221 (ADR-0242), Windows specifics M232 (ADR-0253): the native dialog
//! and tray seams driven from a window.
//!
//! Every button asks the real OS: `rfd`'s file panels and alerts through
//! [`NativeDialogs`], and the tray's status item through [`TrayHost`]. The
//! tray menu's choices are routed back into the app and drained by the
//! *Drain tray events* button (a production app drains on its idle hook).
//!
//! On Windows the panels are `IFileOpenDialog`/`IFileDialog` and the alerts
//! are `TaskDialogIndirect`; the tray is the notification area
//! (`Shell_NotifyIcon`). The dialog handle's owner slot is handed to the
//! app loop ([`AppBuilder::dialog_owner`]), so the panels open owned by the
//! Alacer window instead of the foreground window.
//!
//! Run with:
//! `cargo run -p alacer --example native_dialogs --features dialogs,tray`
//! `ALACER_SOFTWARE=1` forces the softbuffer path (VMs, CI, no-GPU machines).
//!
//! [H] The live leg is human-verified: the panels, alerts and the status item
//! are real OS windows, so a human at the desktop must answer them. The model
//! and its routing are covered headlessly by `m221_exit_criteria.rs` and
//! `m232_exit_criteria.rs`.

use std::cell::RefCell;
use std::rc::Rc;

use alacer::AppBuilder;
use alacer::pipeline_default;
use alacer::platform::{
    BackendPreference, Confirm, DialogRequest, FileFilter, Message, MessageButtons, MessageLevel,
    NativeDialogs, OpenFile, PickFolder, SaveFile, TrayConfig, TrayEvent, TrayHost, TrayIcon,
    TrayItemId, TrayMenu,
};
use alacer::widgets::{BoxedWidget as _, Button, Column, Label};
use alacer_core::Change;
use alacer_core::arena::NodeId;
use alacer_core::flux::RenderBinding;
use alacer_core::passes::PassPipeline;
use reactive_graph::traits::Set as _;

/// The tray entry whose choice toggles the tray's visibility.
const TOGGLE: TrayItemId = TrayItemId::new(2);
/// The tray entry that asks the app to quit.
const QUIT: TrayItemId = TrayItemId::new(3);

/// Prefers the software path when `ALACER_SOFTWARE=1` is set.
fn backend_choice() -> BackendPreference {
    if std::env::var_os("ALACER_SOFTWARE").is_some_and(|v| v == "1") {
        BackendPreference::Softbuffer
    } else {
        BackendPreference::Wgpu
    }
}

/// A 16 × 16 amber disc with a transparent background.
fn amber_icon() -> Vec<u8> {
    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for y in 0..16_i32 {
        for x in 0..16_i32 {
            let dx = x - 8;
            let dy = y - 8;
            if dx * dx + dy * dy <= 49 {
                rgba.extend_from_slice(&[255, 191, 0, 255]);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    rgba
}

/// Adds a button that asks `request` and reports the typed outcome.
fn dialog_button(
    pipeline: &mut PassPipeline,
    root: NodeId,
    label: &str,
    dialogs: &Rc<RefCell<NativeDialogs>>,
    status: impl Fn(String) + 'static,
    request: DialogRequest,
) {
    let dialogs = Rc::clone(dialogs);
    let _ = pipeline.add_child(
        root,
        Button::new(label)
            .on_click(move || {
                let text = match dialogs.borrow_mut().request(&request) {
                    Ok(outcome) => format!("{} → {outcome:?}", request.species()),
                    Err(error) => format!("{} → refused: {error}", request.species()),
                };
                status(text);
            })
            .boxed(),
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "one linear demo of the dialog and tray seams; splitting it would hide the flow"
)]
fn main() {
    let pipeline = pipeline_default();

    // The tray is a process-wide status item: create it on the main thread
    // before the loop, and keep it alive through the closures below.
    let tray = Rc::new(RefCell::new(TrayHost::new()));
    let Ok(icon) = TrayIcon::from_rgba(amber_icon(), 16, 16) else {
        eprintln!("alacer: the tray icon is malformed");
        return;
    };
    let menu = TrayMenu::new()
        .item(TrayItemId::new(1), "Say hello")
        .check(TOGGLE, "Tray visible", true)
        .separator()
        .item(QUIT, "Quit");
    let tray_config = TrayConfig::new(icon, menu)
        .tooltip("Alacer native dialogs")
        .title("Alacer");
    if let Err(error) = tray.borrow_mut().show(&tray_config) {
        eprintln!("alacer: tray unavailable: {error}");
    }

    let dialogs = Rc::new(RefCell::new(NativeDialogs::new()));
    // The app loop owns the window; this slot lets it hand the dialog seam
    // the owner handle once the window exists (M232).
    let dialogs_owner = dialogs.borrow().owner_slot();
    let tray_hide = Rc::clone(&tray);
    let tray_show = Rc::clone(&tray);
    let tray_drain = Rc::clone(&tray);
    let config_for_drain = tray_config.clone();
    let config_for_toggle = tray_config.clone();

    let result = AppBuilder::new(pipeline)
        .dialog_owner(dialogs_owner)
        .mount(move |pipeline| {
            let root = pipeline.mount_root(Column::new().gap(8.0).padding(16.0).boxed());
            let status = pipeline.flux().signal(String::from("ready"));
            let binding = RenderBinding::new(String::from("ready"));
            let label = pipeline.add_child(root, Label::bound(binding.clone()).boxed());
            pipeline.flux_mut().bind_value(
                status,
                label,
                &binding,
                Change::PAINT,
                |text: &String| text.clone(),
            );

            dialog_button(
                pipeline,
                root,
                "Open file…",
                &dialogs,
                move |text| status.set(text),
                OpenFile::new("Open a file")
                    .filter(FileFilter::new("Text", ["txt", "md"]))
                    .filter(FileFilter::new("All files", ["*"]))
                    .multiple()
                    .into(),
            );
            dialog_button(
                pipeline,
                root,
                "Save file…",
                &dialogs,
                move |text| status.set(text),
                SaveFile::new("Save a file")
                    .filter(FileFilter::new("Text", ["txt", "md"]))
                    .suggested_name("notes.txt")
                    .into(),
            );
            dialog_button(
                pipeline,
                root,
                "Pick folder…",
                &dialogs,
                move |text| status.set(text),
                PickFolder::new("Pick a folder").into(),
            );
            dialog_button(
                pipeline,
                root,
                "Info",
                &dialogs,
                move |text| status.set(text),
                Message::new(MessageLevel::Info, "Saved", "The file was written.").into(),
            );
            dialog_button(
                pipeline,
                root,
                "Warning",
                &dialogs,
                move |text| status.set(text),
                Message::new(MessageLevel::Warning, "Overwrite?", "The file exists.")
                    .buttons(MessageButtons::OkCancel)
                    .into(),
            );
            dialog_button(
                pipeline,
                root,
                "Error",
                &dialogs,
                move |text| status.set(text),
                Message::new(MessageLevel::Error, "Failed", "The file could not be read.").into(),
            );
            dialog_button(
                pipeline,
                root,
                "Confirm…",
                &dialogs,
                move |text| status.set(text),
                Confirm::new("Delete the draft?", "This cannot be undone.")
                    .cancellable()
                    .into(),
            );

            let _ = pipeline.add_child(
                root,
                Button::new("Hide tray")
                    .on_click(move || {
                        let text = match tray_hide.borrow_mut().hide() {
                            Ok(()) => String::from("tray hidden"),
                            Err(error) => format!("tray: {error}"),
                        };
                        status.set(text);
                    })
                    .boxed(),
            );
            let _ = pipeline.add_child(
                root,
                Button::new("Show tray")
                    .on_click(move || {
                        let text = match tray_show.borrow_mut().show(&config_for_toggle) {
                            Ok(()) => String::from("tray shown"),
                            Err(error) => format!("tray: {error}"),
                        };
                        status.set(text);
                    })
                    .boxed(),
            );
            let _ = pipeline.add_child(
                root,
                Button::new("Drain tray events")
                    .on_click(move || {
                        let mut seen = Vec::new();
                        loop {
                            let event = tray_drain.borrow_mut().poll_event();
                            let Some(event) = event else { break };
                            match event {
                                TrayEvent::Menu(TOGGLE) => {
                                    match tray_drain.borrow_mut().toggle(&config_for_drain) {
                                        Ok(visible) => {
                                            seen.push(format!("toggled tray → visible {visible}"));
                                        }
                                        Err(error) => seen.push(format!("tray: {error}")),
                                    }
                                }
                                TrayEvent::Menu(QUIT) => {
                                    seen.push(String::from(
                                        "quit asked (close the window to exit)",
                                    ));
                                }
                                TrayEvent::Menu(id) => {
                                    seen.push(format!("menu item {} chosen", id.get()));
                                }
                                event => seen.push(format!("{} {event:?}", event.species())),
                            }
                        }
                        status.set(if seen.is_empty() {
                            String::from("no tray events")
                        } else {
                            seen.join("; ")
                        });
                    })
                    .boxed(),
            );
        })
        .window(
            alacer::platform::WindowConfig::default()
                .with_title("Alacer native dialogs & tray")
                .with_size((560.0, 520.0)),
        )
        .backend(backend_choice())
        .run();

    if let Err(error) = result {
        eprintln!("alacer: {error}");
        std::process::exit(1);
    }
}
