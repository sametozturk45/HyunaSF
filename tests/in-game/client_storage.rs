//! The storages of the account as the Rust client core sees them: what the server opens, fills and moves, and that the
//! stream stays whole behind an item of a storage.

#[path = "../common/mod.rs"]
mod common;
use common::*;
use hyunasf_client::events::{ItemPlace, ServerEvent};
use hyunasf_client::storage::{StorageKind, StorageNotice, StorageRequest};
use hyunasf_client::transport::ServerConnection;
use tokio::io::DuplexStream;

/// The cell of the item every character of the fake db service carries.
const CARRIED_PLACE: ItemPlace = ItemPlace { window: 1, cell: 6 };

async fn next_notice(client: &mut ServerConnection<DuplexStream>) -> StorageNotice {
    wait_for_event(client, |event| if let ServerEvent::StorageNoticed(notice) = event { Some(notice) } else { None }).await
}

async fn next_command(client: &mut ServerConnection<DuplexStream>) -> String {
    wait_for_event(client, |event| if let ServerEvent::Chat(message) = event { (message.kind == chat::CHAT_TYPE_COMMAND).then_some(message.text) } else { None }).await
}

/// The cell, the kind and the number of the item the next notice places.
async fn next_item(client: &mut ServerConnection<DuplexStream>) -> (StorageKind, u8, u32, u16) {
    let StorageNotice::ItemPlaced { kind, cell, vnum, properties } = next_notice(client).await else { panic!("an item is placed") };
    (kind, cell, vnum, properties.count)
}

#[tokio::test]
async fn an_item_goes_into_the_safebox_and_comes_back() {
    let (_socket, context, _frames) = connect_watching_the_db().await;
    publish_game_master(&context, 0);
    let (mut hero, _) = enter_game_as_core(&context).await;
    hero.send_chat(chat::CHAT_TYPE_TALKING, "/safebox_open").await.unwrap();
    assert_eq!(next_notice(&mut hero).await, StorageNotice::Opened { kind: StorageKind::Safebox, rows: 9 });
    hero.send_storage(StorageRequest::PutIn { place: CARRIED_PLACE, cell: 2 }).await.unwrap();
    assert_eq!(next_item(&mut hero).await, (StorageKind::Safebox, 2, 11, 3));
    hero.send_storage(StorageRequest::MoveWithin { from: 2, to: 8 }).await.unwrap();
    assert_eq!(next_notice(&mut hero).await, StorageNotice::ItemRemoved { kind: StorageKind::Safebox, cell: 2 });
    assert_eq!(next_item(&mut hero).await, (StorageKind::Safebox, 8, 11, 3));
    let place = ItemPlace { window: 1, cell: 20 };
    hero.send_storage(StorageRequest::TakeOut { kind: StorageKind::Safebox, cell: 8, place }).await.unwrap();
    assert_eq!(next_notice(&mut hero).await, StorageNotice::ItemRemoved { kind: StorageKind::Safebox, cell: 8 });
    let returned = wait_for_event(&mut hero, |event| if let ServerEvent::ItemPlaced { place, vnum, .. } = event { Some((place, vnum)) } else { None }).await;
    assert_eq!(returned, (place, 11));
    hero.send_chat(chat::CHAT_TYPE_TALKING, "/safebox_close").await.unwrap();
    assert_eq!(next_command(&mut hero).await, "CloseSafebox");
}

#[tokio::test]
async fn the_mall_opens_with_what_waits_in_it() {
    let (_socket, context, _frames) = connect_watching_the_db().await;
    publish_game_master(&context, 0);
    let (mut hero, _) = enter_game_as_core(&context).await;
    hero.send_chat(chat::CHAT_TYPE_TALKING, "/mall_open").await.unwrap();
    assert_eq!(next_notice(&mut hero).await, StorageNotice::Opened { kind: StorageKind::Mall, rows: 27 });
    assert_eq!(next_item(&mut hero).await, (StorageKind::Mall, 0, 27001, 5));
    // What comes behind the item is read as what it is.
    hero.send_storage(StorageRequest::TakeOut { kind: StorageKind::Mall, cell: 0, place: ItemPlace { window: 1, cell: 0 } }).await.unwrap();
    assert_eq!(next_notice(&mut hero).await, StorageNotice::ItemRemoved { kind: StorageKind::Mall, cell: 0 });
    hero.send_chat(chat::CHAT_TYPE_TALKING, "/mall_close").await.unwrap();
    assert_eq!(next_command(&mut hero).await, "CloseMall");
}
