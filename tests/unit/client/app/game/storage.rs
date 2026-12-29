//! Unit tests of `src/client/app/src/game/storage.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn the_servers_command_lines_name_the_storage() {
    let read = StorageCommand::parse;
    assert_eq!(read("ShowMeSafeboxPassword"), Some(StorageCommand::AskForPassword(StorageKind::Safebox)));
    assert_eq!(read("ShowMeMallPassword"), Some(StorageCommand::AskForPassword(StorageKind::Mall)));
    assert_eq!(read("CloseSafebox"), Some(StorageCommand::Close(StorageKind::Safebox)));
    assert_eq!(read("CloseMall"), Some(StorageCommand::Close(StorageKind::Mall)));
    assert_eq!(read("PartyRequest 5"), None);
}

#[test]
fn a_password_is_one_word_of_at_most_six_characters() {
    assert_eq!(password_line(StorageKind::Safebox, "000000").as_deref(), Some("/safebox_password 000000"));
    assert_eq!(password_line(StorageKind::Mall, "a").as_deref(), Some("/mall_password a"));
    for impossible in ["", "1234567", "12 34"] {
        assert_eq!(password_line(StorageKind::Safebox, impossible), None, "{impossible:?}");
    }
}

#[test]
fn a_new_password_is_typed_twice_and_has_letters_and_digits_only() {
    assert_eq!(password_change_line("000000", "Kale7", "Kale7").as_deref(), Ok("/safebox_change_password 000000 Kale7"));
    let refusal = |old, new, again| password_change_line(old, new, again).unwrap_err();
    assert_eq!(refusal("", "abc", "abc"), PasswordRefusal::WrongOld);
    assert_eq!(refusal("000000", "abc", "abd"), PasswordRefusal::Different);
    assert_eq!(refusal("000000", "", ""), PasswordRefusal::TooShort);
    for odd in ["a b", "şifre", "a%s", "1234567"] {
        assert_eq!(refusal("000000", odd, odd), PasswordRefusal::OddCharacters, "{odd:?}");
    }
}

#[test]
fn a_storage_has_a_page_for_every_nine_rows() {
    let pages = |rows: u8| Storage::with_rows(rows).page_count();
    assert_eq!([0, 9, 18, 27, 90].map(pages), [1, 1, 2, 3, 3]);
    assert_eq!(Storage::with_rows(27).cell_count(), 135);
}

#[test]
fn an_item_takes_the_place_of_the_one_known_in_its_cell() {
    let item = |cell: u8, vnum: u32| StoredItem { cell, vnum, properties: ItemProperties::default() };
    let mut storage = Storage::with_rows(9);
    storage.place(item(3, 11));
    storage.place(item(4, 12));
    storage.place(item(3, 13));
    assert_eq!(storage.items(), [item(4, 12), item(3, 13)]);
    storage.remove(4);
    assert!(storage.has_item(3) && !storage.has_item(4));
}
