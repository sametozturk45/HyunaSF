//! Unit tests of `src/client/app/src/game/network.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn refusals_are_explained() {
    assert_eq!(describe_refusal("WRONGPWD"), "şifre yanlış (WRONGPWD)");
    assert_eq!(describe_refusal("ALREADY"), "bu hesap şu an başka bir yerde oyunda (ALREADY)");
    assert_eq!(describe_refusal("???"), "sunucu girişi reddetti (???)");
}

#[test]
fn a_warp_names_its_host_or_keeps_the_current_one() {
    assert_eq!(warp_host(i32::from_le_bytes([127, 0, 0, 1]), "example"), "127.0.0.1");
    assert_eq!(warp_host(i32::from_le_bytes([192, 168, 1, 20]), "example"), "192.168.1.20");
    assert_eq!(warp_host(0, "example"), "example");
}

#[test]
fn printed_credentials_keep_their_password() {
    let printed = format!("{:?}", Credentials { login: "hero".into(), password: "secret".into() });
    assert!(printed.contains("hero") && !printed.contains("secret"), "{printed}");
}

#[test]
fn a_command_names_every_item_it_does_something_with() {
    let place = |cell: u16| ItemPlace { window: 1, cell };
    assert_eq!(NetworkCommand::UseItem { place: place(3) }.item_places(), [place(3)]);
    assert_eq!(NetworkCommand::MoveItem { from: place(3), to: place(4), count: 0 }.item_places(), [place(3), place(4)]);
    assert_eq!(NetworkCommand::UseItemOnItem { place: place(3), target: place(4) }.item_places(), [place(3), place(4)]);
    assert_eq!(NetworkCommand::DropItem { place: place(3), count: 1 }.item_places(), [place(3)]);
    assert_eq!(NetworkCommand::Storage(StorageRequest::PutIn { place: place(3), cell: 0 }).item_places(), [place(3)]);
    assert_eq!(NetworkCommand::Storage(StorageRequest::MoveWithin { from: 3, to: 4 }).item_places(), [], "cells of the safebox are none of the character's");
    assert_eq!(NetworkCommand::Trade(TradeRequest::LayItem { place: place(3), cell: 0 }).item_places(), []);
}
