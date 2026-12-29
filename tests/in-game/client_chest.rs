//! Chests as the Rust client core sees them: a look into one, several opened at once, and that the stream stays whole behind
//! the contents.

#[path = "../common/mod.rs"]
mod common;
use common::*;
use hyunasf_client::chest::{ChestContents, ChestItem, ChestRequest, OPEN_AT_ONCE_LIMIT};
use hyunasf_client::events::{ItemPlace, ServerEvent};
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::treasure_chests::{self, TreasureChests};
use hyunasf_protocol::generated::constants::{ITEM_FLAG_STACKABLE, ITEM_GIFTBOX};
use hyunasf_protocol::generated::tables::ItemTable;

/// The item every character of the fake db service carries: three of vnum 11.
const CHEST_PLACE: ItemPlace = ItemPlace { window: 1, cell: 6 };
const CHEST: u32 = 11;
const POTION: u32 = 27_001;

/// Makes the carried item a chest with these rows.
fn publish_chest(context: &ServiceContext, rows: &str) {
    publish_game_master(context, 0);
    let current = context.tables.current().unwrap();
    let mut items = current.items.clone();
    items.insert(CHEST, ItemTable { vnum: CHEST, size: 1, kind: ITEM_GIFTBOX as u8, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() });
    context.tables.publish(BootTables { items, admins: current.admins.clone(), ..BootTables::default() });
    let (chests, problems) = TreasureChests::parse(&format!("Group test\n{{\nVnum {CHEST}\nType pct\n{rows}}}\n"), &|name| name.parse().ok());
    assert!(problems.is_empty() && context.treasure_chests.set(chests).is_ok());
}

#[tokio::test]
async fn a_look_shows_the_contents_and_the_chosen_number_is_opened() {
    let (_socket, context, _frames) = connect_watching_the_db().await;
    publish_chest(&context, "1 27001 2 100\n2 11 1 100\n");
    let (mut hero, _) = enter_game_as_core(&context).await;
    hero.send_chest(ChestRequest::LookInto { cell: CHEST_PLACE.cell }).await.unwrap();
    let contents = wait_for_event(&mut hero, |event| if let ServerEvent::ChestContentsShown(contents) = event { Some(contents) } else { None }).await;
    let item = |cell, vnum, count| ChestItem { page: 0, cell, vnum, count };
    assert_eq!(contents, ChestContents { chest_vnum: CHEST, items: vec![item(0, POTION, 2), item(1, CHEST, 1)] });
    // What comes behind the contents is read as what it is.
    hero.send_chest(ChestRequest::Open { place: CHEST_PLACE, count: 2 }).await.unwrap();
    let potions = wait_for_event(&mut hero, |event| if let ServerEvent::ItemPlaced { vnum: POTION, properties, .. } = event { Some(properties.count) } else { None }).await;
    assert!(potions >= 2, "{potions} potions");
}

#[tokio::test]
async fn a_chest_without_known_contents_is_answered_with_nothing() {
    let (_socket, context, _frames) = connect_watching_the_db().await;
    publish_chest(&context, "");
    let (mut hero, _) = enter_game_as_core(&context).await;
    hero.send_chest(ChestRequest::LookInto { cell: CHEST_PLACE.cell }).await.unwrap();
    let contents = wait_for_event(&mut hero, |event| if let ServerEvent::ChestContentsShown(contents) = event { Some(contents) } else { None }).await;
    assert_eq!(contents, ChestContents { chest_vnum: CHEST, items: vec![] });
}

#[test]
fn client_and_server_agree_on_how_many_are_opened_at_once() {
    assert_eq!(u32::from(OPEN_AT_ONCE_LIMIT), treasure_chests::OPEN_AT_ONCE_LIMIT);
}
