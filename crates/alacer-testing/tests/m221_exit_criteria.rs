#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]
//! M221 exit criteria (ADR-0242): native dialogs and tray.
//!
//! - the dialog request/response model round-trips: a fake backend receives
//!   exactly the request and the typed outcome is the one it answered;
//! - each request kind keeps its own outcome vocabulary (a save answers a
//!   path, a message answers a button);
//! - a cancelled dialog is a named [`DialogOutcome::Cancelled`], never an
//!   empty path or a collapsed `None`;
//! - a refusal is the typed [`DialogError`] taxonomy, not a panic;
//! - the tray menu model builds in order, validates unique ids and names,
//!   and the host shows, toggles and routes its events.
//!
//! The live leg (a real `NSOpenPanel`/`NSSavePanel`/`NSAlert` and an
//! `NSStatusItem`) is `[H]` and marked UNVERIFIED in ADR-0242: it needs a
//! human at a desktop, so the one test that would open them is ignored.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use alacer_platform::{
    Confirm, DialogAnswer, DialogBackend, DialogError, DialogOutcome, DialogRequest, FileFilter,
    Message, MessageButtons, MessageLevel, NativeDialogs, OpenFile, PickFolder, SaveFile,
    TrayBackend, TrayConfig, TrayEntry, TrayError, TrayEvent, TrayHost, TrayIcon, TrayItemId,
    TrayMenu,
};

/// The requests a fake backend was asked, shared with the test.
type AskLog = Rc<RefCell<Vec<DialogRequest>>>;

/// A backend that answers exactly what it was told, recording the asks.
struct FakeDialogs {
    answer: Result<DialogOutcome, DialogError>,
    seen: AskLog,
}

impl DialogBackend for FakeDialogs {
    fn request(&mut self, request: &DialogRequest) -> Result<DialogOutcome, DialogError> {
        self.seen.borrow_mut().push(request.clone());
        self.answer.clone()
    }

    fn name(&self) -> &'static str {
        "fake"
    }
}

/// A handle over a fake backend answering `answer`, plus the ask log.
fn fake_dialogs(answer: Result<DialogOutcome, DialogError>) -> (NativeDialogs, AskLog) {
    let seen: AskLog = Rc::new(RefCell::new(Vec::new()));
    let dialogs = NativeDialogs::with_backend(FakeDialogs {
        answer,
        seen: Rc::clone(&seen),
    });
    (dialogs, seen)
}

#[test]
fn the_dialog_request_and_outcome_round_trip() {
    let (mut dialogs, seen) = fake_dialogs(Ok(DialogOutcome::PickedMany(vec![
        PathBuf::from("/tmp/a.txt"),
        PathBuf::from("/tmp/b.md"),
    ])));
    let request = DialogRequest::from(
        OpenFile::new("Open")
            .filter(FileFilter::new("Text", ["txt", "md"]))
            .multiple()
            .directory("/tmp"),
    );
    let outcome = dialogs.request(&request).unwrap();

    // The backend saw exactly the request, filters and directory included.
    assert_eq!(seen.borrow().as_slice(), std::slice::from_ref(&request));
    let DialogRequest::OpenFile(open) = &request else {
        panic!("the request is an open-file request");
    };
    assert!(open.is_multiple());
    assert_eq!(open.title(), "Open");
    assert_eq!(open.filters()[0].name(), "Text");
    assert_eq!(open.filters()[0].extensions(), ["txt", "md"]);
    assert_eq!(open.initial_directory(), Some(std::path::Path::new("/tmp")));

    // And the answer is the typed outcome, not a stringly path.
    assert_eq!(
        outcome,
        DialogOutcome::PickedMany(vec![
            PathBuf::from("/tmp/a.txt"),
            PathBuf::from("/tmp/b.md")
        ])
    );
    assert_eq!(outcome.species(), "dialog.picked_many");
    assert!(!outcome.is_cancelled());
}

#[test]
fn each_request_kind_keeps_its_outcome_vocabulary() {
    let (mut dialogs, _) = fake_dialogs(Ok(DialogOutcome::Saved(PathBuf::from("/tmp/x.txt"))));
    let save = DialogRequest::from(SaveFile::new("Save").suggested_name("x.txt"));
    assert_eq!(save.species(), "dialog.save_file");
    assert_eq!(
        dialogs.request(&save).unwrap(),
        DialogOutcome::Saved(PathBuf::from("/tmp/x.txt"))
    );

    let (mut dialogs, _) = fake_dialogs(Ok(DialogOutcome::Picked(PathBuf::from("/tmp"))));
    let folder = DialogRequest::from(PickFolder::new("Folder"));
    assert_eq!(folder.species(), "dialog.pick_folder");
    assert_eq!(
        dialogs.request(&folder).unwrap().selected_path(),
        Some(std::path::Path::new("/tmp"))
    );

    let (mut dialogs, _) = fake_dialogs(Ok(DialogOutcome::Answered(DialogAnswer::No)));
    let message = DialogRequest::from(
        Message::new(MessageLevel::Warning, "Overwrite?", "The file exists.")
            .buttons(MessageButtons::OkCancel),
    );
    assert_eq!(message.species(), "dialog.message");
    let outcome = dialogs.request(&message).unwrap();
    assert_eq!(outcome, DialogOutcome::Answered(DialogAnswer::No));
    assert_eq!(outcome.species(), "dialog.answered.no");
    assert_eq!(outcome.selected_path(), None);

    let (mut dialogs, _) = fake_dialogs(Ok(DialogOutcome::Answered(DialogAnswer::Yes)));
    let confirm = DialogRequest::from(Confirm::new("Delete?", "Cannot be undone").cancellable());
    assert_eq!(confirm.species(), "dialog.confirm");
    assert_eq!(
        dialogs.request(&confirm).unwrap(),
        DialogOutcome::Answered(DialogAnswer::Yes)
    );
}

#[test]
fn a_cancelled_dialog_is_a_named_outcome_not_an_empty_path() {
    let (mut dialogs, _) = fake_dialogs(Ok(DialogOutcome::Cancelled));
    let outcome = dialogs
        .request(&DialogRequest::from(OpenFile::new("Open")))
        .unwrap();

    assert!(outcome.is_cancelled());
    assert_eq!(outcome.species(), "dialog.cancelled");
    assert_eq!(outcome.selected_path(), None);
    // The dishonest shapes this model refuses: an empty path, or `None`.
    assert_ne!(outcome, DialogOutcome::Picked(PathBuf::new()));
    assert_ne!(outcome, DialogOutcome::PickedMany(Vec::new()));

    // A dismissed message is the same named outcome, not a guessed button.
    let (mut dialogs, _) = fake_dialogs(Ok(DialogOutcome::Cancelled));
    let outcome = dialogs
        .request(&DialogRequest::from(Message::new(
            MessageLevel::Info,
            "Info",
            "Nothing to do.",
        )))
        .unwrap();
    assert_eq!(outcome, DialogOutcome::Cancelled);
}

#[test]
fn a_refusal_is_the_typed_taxonomy_not_a_panic() {
    let (mut dialogs, _) = fake_dialogs(Err(DialogError::Unavailable));
    let error = dialogs
        .request(&DialogRequest::from(SaveFile::new("Save")))
        .unwrap_err();
    assert_eq!(error.species(), "platform.dialog.unavailable");

    let (mut dialogs, _) = fake_dialogs(Err(DialogError::Backend {
        message: String::from("no display"),
    }));
    let error = dialogs
        .request(&DialogRequest::from(PickFolder::new("Folder")))
        .unwrap_err();
    assert_eq!(error.species(), "platform.dialog.backend");
}

#[test]
fn the_build_names_its_backend_and_refuses_honestly_without_one() {
    let mut dialogs = NativeDialogs::new();
    // The native backend compiled in is `rfd`; opening it is the [H] leg.
    // Any other name is the honest refusal, and it must refuse.
    if dialogs.backend_name() != "rfd" {
        let error = dialogs
            .request(&DialogRequest::from(OpenFile::new("Open")))
            .unwrap_err();
        assert_eq!(error.species(), "platform.dialog.unavailable");
    }
}

/// The tray model one test builds: two items, a check, a separator.
fn tray_menu() -> TrayMenu {
    TrayMenu::new()
        .item(TrayItemId::new(1), "Open")
        .check(TrayItemId::new(2), "Enabled", true)
        .separator()
        .item(TrayItemId::new(3), "Quit")
}

#[test]
fn the_tray_menu_model_builds() {
    let menu = tray_menu();
    assert_eq!(menu.len(), 4);
    assert!(!menu.is_empty());
    assert_eq!(
        menu.ids().collect::<Vec<_>>(),
        vec![TrayItemId::new(1), TrayItemId::new(2), TrayItemId::new(3)]
    );
    assert_eq!(menu.entries()[0].label(), Some("Open"));
    assert_eq!(menu.entries()[2], TrayEntry::Separator);
    assert_eq!(menu.entries()[2].id(), None);
    assert!(matches!(
        menu.find(TrayItemId::new(2)),
        Some(TrayEntry::Check { checked: true, .. })
    ));
    assert_eq!(menu.find(TrayItemId::new(9)), None);
    menu.validate().unwrap();
}

#[test]
fn the_tray_menu_refuses_duplicate_ids_and_unnamed_items() {
    let duplicate = TrayMenu::new()
        .item(TrayItemId::new(7), "One")
        .item(TrayItemId::new(7), "Two");
    assert_eq!(duplicate.duplicate_id(), Some(TrayItemId::new(7)));
    assert_eq!(
        duplicate.validate(),
        Err(TrayError::DuplicateItem(TrayItemId::new(7)))
    );

    let unnamed = TrayMenu::new().item(TrayItemId::new(1), "   ");
    assert_eq!(
        unnamed.validate(),
        Err(TrayError::EmptyLabel {
            id: TrayItemId::new(1)
        })
    );
}

/// A tray backend that records the shown model and scripts its events.
struct FakeTray {
    shown: Option<TrayConfig>,
    menu: Option<TrayMenu>,
    visible: bool,
    events: VecDeque<TrayEvent>,
}

impl TrayBackend for FakeTray {
    fn show(&mut self, config: &TrayConfig) -> Result<(), TrayError> {
        self.shown = Some(config.clone());
        self.visible = true;
        Ok(())
    }

    fn hide(&mut self) -> Result<(), TrayError> {
        self.visible = false;
        Ok(())
    }

    fn is_visible(&self) -> bool {
        self.visible
    }

    fn set_menu(&mut self, menu: &TrayMenu) -> Result<(), TrayError> {
        self.menu = Some(menu.clone());
        Ok(())
    }

    fn poll_event(&mut self) -> Option<TrayEvent> {
        self.events.pop_front()
    }

    fn name(&self) -> &'static str {
        "fake"
    }
}

fn fake_tray(events: impl IntoIterator<Item = TrayEvent>) -> TrayHost {
    TrayHost::with_backend(FakeTray {
        shown: None,
        menu: None,
        visible: false,
        events: events.into_iter().collect(),
    })
}

fn tray_icon() -> TrayIcon {
    TrayIcon::from_rgba(vec![255; 2 * 2 * 4], 2, 2).unwrap()
}

#[test]
fn the_tray_host_shows_toggles_and_routes_events() {
    let mut host = fake_tray([TrayEvent::Menu(TrayItemId::new(3)), TrayEvent::Click]);
    let config = TrayConfig::new(tray_icon(), tray_menu())
        .tooltip("Alacer")
        .title("Alacer");

    host.show(&config).unwrap();
    assert!(host.is_visible());
    assert_eq!(host.backend_name(), "fake");

    assert!(!host.toggle(&config).unwrap());
    assert!(!host.is_visible());
    assert!(host.toggle(&config).unwrap());
    assert!(host.is_visible());

    host.set_menu(&TrayMenu::new().item(TrayItemId::new(9), "Later"))
        .unwrap();

    assert_eq!(host.poll_event(), Some(TrayEvent::Menu(TrayItemId::new(3))));
    assert_eq!(host.poll_event(), Some(TrayEvent::Click));
    assert_eq!(host.poll_event(), None);
}

#[test]
fn the_tray_host_refuses_an_invalid_menu_before_the_backend() {
    let mut host = fake_tray([]);
    let bad = TrayMenu::new()
        .item(TrayItemId::new(1), "One")
        .item(TrayItemId::new(1), "Again");
    let config = TrayConfig::new(tray_icon(), bad);
    assert!(matches!(
        host.show(&config),
        Err(TrayError::DuplicateItem(id)) if id == TrayItemId::new(1)
    ));
    assert!(!host.is_visible());
}

#[test]
fn the_tray_icon_and_events_are_typed() {
    assert_eq!(
        TrayIcon::from_rgba(vec![0; 15], 2, 2),
        Err(TrayError::InvalidIcon {
            expected: 16,
            actual: 15
        })
    );
    assert_eq!(TrayEvent::Menu(TrayItemId::new(1)).species(), "tray.menu");
    assert_eq!(TrayEvent::Click.species(), "tray.click");
    assert_eq!(TrayEvent::DoubleClick.species(), "tray.double_click");
    assert_eq!(TrayItemId::new(4).to_string(), "tray item 4");
}

/// `[H]` The live leg: a human opens the real panels and clicks the real
/// status item. UNVERIFIED until a recorded session exists (ADR-0242).
#[test]
#[ignore = "[H] UNVERIFIED: needs a human at a desktop to answer the native panels and the tray"]
fn live_native_dialog_and_tray_leg() {
    let mut dialogs = NativeDialogs::new();
    let outcome = dialogs
        .request(&DialogRequest::from(OpenFile::new("Pick any file")))
        .unwrap();
    assert!(matches!(
        outcome,
        DialogOutcome::Picked(_) | DialogOutcome::Cancelled
    ));

    let mut host = TrayHost::new();
    let config = TrayConfig::new(
        TrayIcon::from_rgba(vec![255; 16 * 16 * 4], 16, 16).unwrap(),
        TrayMenu::new().item(TrayItemId::new(1), "Quit"),
    );
    host.show(&config).unwrap();
    assert!(host.is_visible());
    host.hide().unwrap();
}
