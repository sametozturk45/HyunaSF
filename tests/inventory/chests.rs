//! Opening chests with a double click.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use std::time::Duration;

use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::treasure_chests::TreasureChests;
use hyunasf_protocol::game_events::{GameEventKind, LogRecord, headers::GAME_TO_DB_LOG};
use hyunasf_protocol::generated::client_to_game::{ChestDropInfo, ChestOpen};
use hyunasf_protocol::generated::constants::{ITEM_FLAG_STACKABLE, ITEM_GIFTBOX};
use hyunasf_protocol::generated::tables::{ItemTable, MobTable};
use hyunasf_protocol::message_codec::MessageCodec;

const POTION: u32 = 27_001;
const WOLF: u32 = 101;

/// The item the fake db service delivers (three of vnum 11 on carried cell 6) is a chest with these rows.
fn publish_chest(context: &ServiceContext, rows: &str) {
    publish_game_master(context, 0);
    let current = context.tables.current().unwrap();
    let mut items = current.items.clone();
    items.insert(11, ItemTable { vnum: 11, size: 1, kind: ITEM_GIFTBOX as u8, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() });
    let mut wolf = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
    (wolf.vnum, wolf.level, wolf.max_hp) = (WOLF, 1, 100);
    context.tables.publish(BootTables { items, mobs: [(WOLF, wolf)].into(), admins: current.admins.clone(), ..BootTables::default() });
    let (chests, problems) = TreasureChests::parse(&format!("Group test\n{{\nVnum 11\nType pct\n{rows}}}\n"), &|name| name.parse().ok());
    assert!(problems.is_empty() && context.treasure_chests.set(chests).is_ok());
}

async fn read_item(client: &mut TestClient) -> ItemSet {
    ItemSet::decode(&mut &client.read(<ItemSet as WireCodec>::WIRE_SIZE).await[..]).unwrap()
}

#[tokio::test]
async fn an_opened_chest_gives_its_items_lets_its_monster_out_and_is_on_record() {
    let (mut client, context, mut frames) = connect_watching_the_db().await;
    publish_chest(&context, "1 27001 2 100\n2 mob 101 100\n");
    enter_game(&mut client).await;
    client.send(&item_use(1, 6)).await;

    let potions = read_item(&mut client).await;
    assert_eq!((potions.vnum, potions.count), (POTION, 2));
    assert_eq!(read_chat(&mut client).await, (chat::CHAT_TYPE_COMMAND, 0, "DropInfo 27001 2".to_string()));
    let chest = read_item(&mut client).await;
    assert_eq!((chest.cell.cell, chest.vnum, chest.count), (6, 11, 2), "one of three is opened");
    assert_eq!(read_chat(&mut client).await, (chat::CHAT_TYPE_INFO, 0, "[LS;204;;2]".to_string()));
    assert_eq!(read_chat(&mut client).await, (chat::CHAT_TYPE_INFO, 0, "[LS;1299]".to_string()));
    assert_eq!(context.population.lock().unwrap().len(), 1);

    let opened = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let frame = frames.recv().await.unwrap();
            if frame.header != GAME_TO_DB_LOG {
                continue;
            }
            for record in Vec::<LogRecord>::from_message_bytes(&frame.payload).unwrap() {
                if let LogRecord::Event { event } = record && event.kind == GameEventKind::ItemUse {
                    return event;
                }
            }
        }
    });
    let opened = opened.await.expect("the opening is on record");
    assert_eq!((opened.item.map(|item| (item.vnum, item.count)), opened.detail.as_deref()), (Some((11, 1)), Some("-> 27001 x2, mob 101 x1")));
}

#[tokio::test]
async fn an_empty_chest_stays() {
    let (mut client, context, _frames) = connect_watching_the_db().await;
    publish_chest(&context, "");
    enter_game(&mut client).await;
    client.send(&item_use(1, 6)).await;
    assert_eq!(read_chat(&mut client).await, (chat::CHAT_TYPE_TALKING, 0, "[LS;56]".to_string()));
}

#[tokio::test]
async fn several_chests_are_opened_at_once() {
    let (mut client, context, _frames) = connect_watching_the_db().await;
    publish_chest(&context, "1 27001 2 100\n");
    enter_game(&mut client).await;
    let request = |count| ChestOpen { header: client_to_game::OPEN_CHEST, pos: ItemPos { window_type: 1, cell: 6 }, count }.to_wire_bytes();
    // More than there are, none and a nonsense number: nothing happens.
    for count in [4, 0, -1] {
        client.send(&request(count)).await;
    }
    client.send(&request(2)).await;
    let chest = read_item(&mut client).await;
    assert_eq!((chest.cell.cell, chest.vnum, chest.count), (6, 11, 1));
    let potions = read_item(&mut client).await;
    assert_eq!((potions.vnum, potions.count), (POTION, 2));
}

#[tokio::test]
async fn the_contents_of_a_chest_are_shown() {
    let (mut client, context, _frames) = connect_watching_the_db().await;
    publish_chest(&context, "1 27001 2 100\n2 mob 101 100\n3 11 1 100\n");
    enter_game(&mut client).await;
    // The monster is not shown. An empty cell and a worn one are not answered.
    for cell in [7, 1_080, 6] {
        client.send(&ChestDropInfo { header: client_to_game::CHEST_DROP_INFO, inventory_cell: cell }.to_wire_bytes()).await;
    }
    let packet = client.read(21).await;
    assert_eq!(packet, [&[222, 21, 0][..], &11u32.to_le_bytes(), &[1, 0], &POTION.to_le_bytes(), &[2], &[1, 1], &11u32.to_le_bytes(), &[1]].concat());
}
