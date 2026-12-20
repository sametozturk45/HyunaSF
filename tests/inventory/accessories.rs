//! Jewel sockets of accessories: a diamond opens a socket in a bracelet, a jewel of another ore does not fit.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_client::events::ServerEvent;
use hyunasf_game_service::accessory_sockets::{DO_NOT_FIT_LINE, SOCKET_ADDED_LINE};
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_protocol::generated::client_to_game::ItemUseToItem;
use hyunasf_protocol::generated::constants::{ARMOR_WRIST, ITEM_ARMOR, ITEM_FLAG_STACKABLE, ITEM_USE, USE_ADD_ACCESSORY_SOCKET, USE_PUT_INTO_ACCESSORY_SOCKET};
use hyunasf_protocol::generated::tables::{AdminInfo, ItemIDRangeTable, ItemTable};

const BRACELET: u32 = 14000;

/// The fake db service's character carries item 77 (vnum 11, three of them) on cell 6: here a diamond or a jewel (of
/// no ore a bracelet takes: the bracelet wants 50623). The character is a game master, so it can make a bracelet with `/item`.
fn prepare(context: &ServiceContext, scroll_sub_type: u32) {
    let scroll = ItemTable { vnum: 11, size: 1, kind: ITEM_USE as u8, sub_type: scroll_sub_type as u8, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let bracelet = ItemTable { vnum: BRACELET, size: 1, kind: ITEM_ARMOR as u8, sub_type: ARMOR_WRIST as u8, ..ItemTable::default() };
    let admin = AdminInfo { account: FixedCString::from_text("hero"), name: FixedCString::from_text("hero"), authority: 5, ..AdminInfo::default() };
    let range = ItemIDRangeTable { min: 5000, max: 5999, usable_item_id_min: 5000 };
    context.item_ids.set_range(&range);
    context.tables.publish(BootTables { items: [(11, scroll), (BRACELET, bracelet)].into(), admins: vec![admin], item_id_range: Some(range), ..BootTables::default() });
}

/// Makes the bracelet, puts the scroll on it and returns the bracelet's cell and the chat line.
async fn use_scroll_on_a_new_bracelet(connection: &mut hyunasf_client::transport::ServerConnection<DuplexStream>) -> (u16, String) {
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, &format!("/item {BRACELET}"))).await.unwrap();
    let bracelet_cell = wait_for_event(connection, |event| match event {
        ServerEvent::ItemPlaced { place, vnum: BRACELET, .. } => Some(place.cell),
        _ => None,
    })
    .await;
    let use_on = ItemUseToItem { header: client_to_game::ITEM_USE_TO_ITEM, cell: ItemPos { window_type: 1, cell: 6 }, target_cell: ItemPos { window_type: 1, cell: bracelet_cell } };
    connection.send(&use_on.to_wire_bytes()).await.unwrap();
    let line = wait_for_event(connection, |event| match event {
        ServerEvent::Chat(message) if message.kind == chat::CHAT_TYPE_INFO => Some(message.text),
        ServerEvent::ItemChanged { .. } | ServerEvent::ItemRemoved { .. } => Some("an item changed before the line".to_string()),
        _ => None,
    })
    .await;
    (bracelet_cell, line)
}

#[tokio::test]
async fn a_diamond_opens_the_first_jewel_socket_of_a_bracelet() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    prepare(&context, USE_ADD_ACCESSORY_SOCKET);
    let (mut connection, _) = enter_game_as_core(&context).await;
    let (bracelet_cell, line) = use_scroll_on_a_new_bracelet(&mut connection).await;
    assert_eq!(line, SOCKET_ADDED_LINE);
    let sockets = wait_for_event(&mut connection, |event| match event {
        ServerEvent::ItemPlaced { place, vnum: BRACELET, properties, .. } if place.cell == bracelet_cell => Some(properties.sockets),
        _ => None,
    })
    .await;
    assert_eq!(sockets, [0, 1, 0, 0, 0, 0], "no jewel in, one socket open");
}

#[tokio::test]
async fn a_jewel_of_another_ore_does_not_fit_and_stays() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    prepare(&context, USE_PUT_INTO_ACCESSORY_SOCKET);
    let (mut connection, _) = enter_game_as_core(&context).await;
    let (_, line) = use_scroll_on_a_new_bracelet(&mut connection).await;
    assert_eq!(line, DO_NOT_FIT_LINE);
}
