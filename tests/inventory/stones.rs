//! Stones in items: a new weapon comes with its free sockets and takes a stone; a stone remover takes them out.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_client::events::ServerEvent;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::stone_setting::{BROKEN_LINE, NO_STONES_LINE, SET_LINE};
use hyunasf_protocol::generated::client_to_game::ItemUseToItem;
use hyunasf_protocol::generated::constants::{ITEM_FLAG_REFINEABLE, ITEM_FLAG_STACKABLE, ITEM_METIN, ITEM_USE, ITEM_WEAPON, USE_DETACHMENT, WEARABLE_WEAPON};
use hyunasf_protocol::generated::tables::{AdminInfo, ItemIDRangeTable, ItemTable};

/// The fake db service's character carries item 77 (vnum 11, three of them) on cell 6: here a stone remover. The
/// character is a game master, so it can make a sword (vnum 19) with `/item`.
fn prepare(context: &ServiceContext) {
    let remover = ItemTable { vnum: 11, size: 1, kind: ITEM_USE as u8, sub_type: USE_DETACHMENT as u8, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let sword = ItemTable { vnum: 19, size: 1, kind: ITEM_WEAPON as u8, flags: ITEM_FLAG_REFINEABLE, ..ItemTable::default() };
    let admin = AdminInfo { account: FixedCString::from_text("hero"), name: FixedCString::from_text("hero"), authority: 5, ..AdminInfo::default() };
    let range = ItemIDRangeTable { min: 5000, max: 5999, usable_item_id_min: 5000 };
    context.item_ids.set_range(&range);
    context.tables.publish(BootTables { items: [(11, remover), (19, sword)].into(), admins: vec![admin], item_id_range: Some(range), ..BootTables::default() });
}

#[tokio::test]
async fn a_remover_used_on_an_item_without_stones_says_so_and_stays() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    prepare(&context);
    let (mut connection, _) = enter_game_as_core(&context).await;
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, "/item 19")).await.unwrap();
    let sword_cell = wait_for_event(&mut connection, |event| match event {
        ServerEvent::ItemPlaced { place, vnum: 19, .. } => Some(place.cell),
        _ => None,
    })
    .await;

    let use_on = ItemUseToItem { header: client_to_game::ITEM_USE_TO_ITEM, cell: ItemPos { window_type: 1, cell: 6 }, target_cell: ItemPos { window_type: 1, cell: sword_cell } };
    connection.send(&use_on.to_wire_bytes()).await.unwrap();
    let line = wait_for_event(&mut connection, |event| match event {
        ServerEvent::Chat(message) if message.kind == chat::CHAT_TYPE_INFO => Some(message.text),
        ServerEvent::ItemChanged { .. } | ServerEvent::ItemRemoved { .. } => Some("an item changed".to_string()),
        _ => None,
    })
    .await;
    assert_eq!(line, NO_STONES_LINE);
}

#[tokio::test]
async fn a_weapon_made_by_a_game_master_has_free_sockets_and_takes_a_stone() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    // Here vnum 11 (three on cell 6) is a weapon stone; the sword opens three sockets.
    let stone = ItemTable { vnum: 11, size: 1, kind: ITEM_METIN as u8, wear_flags: WEARABLE_WEAPON, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let sword = ItemTable { vnum: 19, size: 1, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, gain_socket_pct: 3, ..ItemTable::default() };
    let admin = AdminInfo { account: FixedCString::from_text("hero"), name: FixedCString::from_text("hero"), authority: 5, ..AdminInfo::default() };
    let range = ItemIDRangeTable { min: 5000, max: 5999, usable_item_id_min: 5000 };
    context.item_ids.set_range(&range);
    context.tables.publish(BootTables { items: [(11, stone), (19, sword)].into(), admins: vec![admin], item_id_range: Some(range), ..BootTables::default() });
    let (mut connection, _) = enter_game_as_core(&context).await;
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, "/item 19")).await.unwrap();
    let (sword_cell, sockets) = wait_for_event(&mut connection, |event| match event {
        ServerEvent::ItemPlaced { place, vnum: 19, properties, .. } => Some((place.cell, properties.sockets)),
        _ => None,
    })
    .await;
    assert_eq!(sockets, [1, 1, 1, 0, 0, 0], "three free sockets, as its table says");

    let use_on = ItemUseToItem { header: client_to_game::ITEM_USE_TO_ITEM, cell: ItemPos { window_type: 1, cell: 6 }, target_cell: ItemPos { window_type: 1, cell: sword_cell } };
    connection.send(&use_on.to_wire_bytes()).await.unwrap();
    let line = wait_for_event(&mut connection, |event| match event {
        ServerEvent::Chat(message) if message.kind == chat::CHAT_TYPE_INFO => Some(message.text),
        _ => None,
    })
    .await;
    assert!(line == SET_LINE || line == BROKEN_LINE, "the stone is set or breaks, it is not refused: {line}");
}
