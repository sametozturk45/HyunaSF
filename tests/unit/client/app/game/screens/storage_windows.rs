//! Unit tests of `src/client/app/src/game/screens/storage_windows.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::interface_texts::InterfaceTexts;

use super::*;
use crate::interface_theme::ThemeLibrary;

fn windows() -> (InterfaceHost, StorageWindows) {
    let mut host = InterfaceHost::new(ThemeLibrary::discover().unwrap().theme_directory("modern"), InterfaceTexts::default());
    let windows = StorageWindows::open(&mut host).unwrap();
    (host, windows)
}

fn open(host: &mut InterfaceHost, windows: &mut StorageWindows, kind: StorageKind) {
    assert_eq!(windows.notice(host, &StorageNotice::Opened { kind, rows: 9 }, Vec2::ZERO), None);
}

fn say(line: &str) -> StorageOrder {
    StorageOrder::Say(line.to_owned())
}

#[test]
fn an_opened_storage_ends_the_question_for_its_password() {
    let (mut host, mut windows) = windows();
    windows.obey(&mut host, StorageCommand::AskForPassword(StorageKind::Safebox));
    assert_eq!(windows.password_dialog.asked_kind(), Some(StorageKind::Safebox));
    open(&mut host, &mut windows, StorageKind::Safebox);
    assert_eq!(windows.password_dialog.asked_kind(), None);
    windows.obey(&mut host, StorageCommand::AskForPassword(StorageKind::Safebox));
    assert_eq!(windows.password_dialog.asked_kind(), None, "it is open already");
}

#[test]
fn the_mall_button_opens_and_closes_the_mall() {
    let (mut host, mut windows) = windows();
    assert_eq!(windows.toggle(&mut host, StorageKind::Mall), say("/mall_open"));
    assert!(!windows.is_open(StorageKind::Mall), "the server opens it");
    open(&mut host, &mut windows, StorageKind::Mall);
    assert_eq!(windows.toggle(&mut host, StorageKind::Mall), say("/mall_close"));
    assert!(!windows.is_open(StorageKind::Mall));
}

#[test]
fn the_server_closes_one_storage_and_a_long_walk_both() {
    let (mut host, mut windows) = windows();
    open(&mut host, &mut windows, StorageKind::Safebox);
    open(&mut host, &mut windows, StorageKind::Mall);
    windows.obey(&mut host, StorageCommand::Close(StorageKind::Safebox));
    assert!(!windows.is_open(StorageKind::Safebox) && windows.is_open(StorageKind::Mall));
    open(&mut host, &mut windows, StorageKind::Safebox);
    assert_eq!(windows.character_is_at(&mut host, Vec2::new(1000.0, 0.0)), []);
    assert_eq!(windows.character_is_at(&mut host, Vec2::new(1001.0, 0.0)), [say("/safebox_close"), say("/mall_close")]);
    assert_eq!(windows.character_is_at(&mut host, Vec2::new(5000.0, 0.0)), [], "the server is told once");
}

#[test]
fn a_wrong_password_is_told_in_a_popup() {
    let (mut host, mut windows) = windows();
    assert_eq!(windows.notice(&mut host, &StorageNotice::WrongPassword, Vec2::ZERO), Some(StorageOrder::Warn("SAFEBOX_ERROR".to_owned())));
}
