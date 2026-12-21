//! Item bonuses (attributes): an add scroll puts the first bonus on a new weapon, a change scroll needs bonuses to
//! change, and a cleaning scroll frees the sockets a stone remover left broken.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_client::events::ServerEvent;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::item_attributes::{ADDED_LINE, AttributeTable, NO_BONUS_LINE};
use hyunasf_game_service::stone_setting::NO_BROKEN_PIECES_LINE;
use hyunasf_protocol::generated::client_to_game::ItemUseToItem;
use hyunasf_protocol::generated::constants::{APPLY_STR, ATTRIBUTE_SET_WEAPON, ITEM_FLAG_STACKABLE, ITEM_USE, ITEM_WEAPON, USE_ADD_ATTRIBUTE, USE_CHANGE_ATTRIBUTE, USE_CLEAN_SOCKET};
use hyunasf_protocol::generated::tables::{AdminInfo, ItemAttrTable, ItemIDRangeTable, ItemTable};

/// The fake db service's character carries item 77 (vnum 11, three of them) on cell 6: here a scroll of the given
/// sub type. The character is a game master, so it can make a sword (vnum 19, three free sockets) with `/item`.
/// Strength is the one bonus a weapon can get.
fn prepare(context: &ServiceContext, scroll_sub_type: u32) {
    let scroll = ItemTable { vnum: 11, size: 1, kind: ITEM_USE as u8, sub_type: scroll_sub_type as u8, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let sword = ItemTable { vnum: 19, size: 1, kind: ITEM_WEAPON as u8, gain_socket_pct: 3, ..ItemTable::default() };
    let mut max_level_by_set = [0; 15];
    max_level_by_set[ATTRIBUTE_SET_WEAPON as usize] = 5;
    let strength = ItemAttrTable { apply_index: APPLY_STR, prob: 10, values: [2, 4, 6, 8, 12], max_level_by_set, ..ItemAttrTable::default() };
    let admin = AdminInfo { account: FixedCString::from_text("hero"), name: FixedCString::from_text("hero"), authority: 5, ..AdminInfo::default() };
    let range = ItemIDRangeTable { min: 5000, max: 5999, usable_item_id_min: 5000 };
    context.item_ids.set_range(&range);
    context.tables.publish(BootTables {
        items: [(11, scroll), (19, sword)].into(),
        admins: vec![admin],
        item_id_range: Some(range),
        item_attributes: AttributeTable::new([strength]),
        ..BootTables::default()
    });
}

/// Makes the sword, puts the scroll on it and returns the chat line it got.
async fn use_scroll_on_a_new_sword(connection: &mut hyunasf_client::transport::ServerConnection<DuplexStream>) -> (u16, String) {
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, "/item 19")).await.unwrap();
    let sword_cell = wait_for_event(connection, |event| match event {
        ServerEvent::ItemPlaced { place, vnum: 19, .. } => Some(place.cell),
        _ => None,
    })
    .await;
    let use_on = ItemUseToItem { header: client_to_game::ITEM_USE_TO_ITEM, cell: ItemPos { window_type: 1, cell: 6 }, target_cell: ItemPos { window_type: 1, cell: sword_cell } };
    connection.send(&use_on.to_wire_bytes()).await.unwrap();
    let line = wait_for_event(connection, |event| match event {
        ServerEvent::Chat(message) if message.kind == chat::CHAT_TYPE_INFO => Some(message.text),
        ServerEvent::ItemChanged { .. } | ServerEvent::ItemRemoved { .. } => Some("an item changed before the line".to_string()),
        _ => None,
    })
    .await;
    (sword_cell, line)
}

#[tokio::test]
async fn an_add_scroll_puts_the_first_bonus_on_a_new_weapon_and_is_used_up() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    prepare(&context, USE_ADD_ATTRIBUTE);
    let (mut connection, _) = enter_game_as_core(&context).await;
    let (sword_cell, line) = use_scroll_on_a_new_sword(&mut connection).await;
    assert_eq!(line, ADDED_LINE, "the first bonus always works");
    let first_bonus = wait_for_event(&mut connection, |event| match event {
        ServerEvent::ItemPlaced { place, vnum: 19, properties, .. } if place.cell == sword_cell => Some(properties.attributes[0]),
        _ => None,
    })
    .await;
    assert_eq!(u32::from(first_bonus.kind), APPLY_STR);
    assert!([2, 4, 6].contains(&first_bonus.value), "an add scroll gives level 1 to 3: {}", first_bonus.value);
    let scrolls_left = wait_for_event(&mut connection, |event| match event {
        ServerEvent::ItemPlaced { place, vnum: 11, properties, .. } if place.cell == 6 => Some(properties.count),
        _ => None,
    })
    .await;
    assert_eq!(scrolls_left, 2);
}

#[tokio::test]
async fn a_change_scroll_on_a_weapon_without_bonuses_says_so_and_stays() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    prepare(&context, USE_CHANGE_ATTRIBUTE);
    let (mut connection, _) = enter_game_as_core(&context).await;
    let (_, line) = use_scroll_on_a_new_sword(&mut connection).await;
    assert_eq!(line, NO_BONUS_LINE);
}

#[tokio::test]
async fn a_cleaning_scroll_on_a_weapon_without_broken_pieces_says_so_and_stays() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    prepare(&context, USE_CLEAN_SOCKET);
    let (mut connection, _) = enter_game_as_core(&context).await;
    let (_, line) = use_scroll_on_a_new_sword(&mut connection).await;
    assert_eq!(line, NO_BROKEN_PIECES_LINE);
}

#[tokio::test]
async fn a_weapon_with_an_addon_type_made_by_a_game_master_comes_with_its_damage_bonuses() {
    use hyunasf_protocol::generated::constants::{APPLY_NORMAL_HIT_DAMAGE_BONUS, APPLY_SKILL_DAMAGE_BONUS};
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    prepare(&context, USE_ADD_ATTRIBUTE);
    let mut tables = BootTables::default();
    if let Some(current) = context.tables.current() {
        tables.items = current.items.clone();
        tables.admins = current.admins.clone();
        tables.item_id_range = current.item_id_range.clone();
    }
    tables.items.get_mut(&19).expect("the sword is known").addon_type = -1;
    context.tables.publish(tables);
    let (mut connection, _) = enter_game_as_core(&context).await;
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, "/item 19")).await.unwrap();
    let bonuses = wait_for_event(&mut connection, |event| match event {
        ServerEvent::ItemPlaced { vnum: 19, properties, .. } => Some(properties.attributes),
        _ => None,
    })
    .await;
    let kinds: Vec<u32> = bonuses.iter().filter(|bonus| bonus.kind != 0).map(|bonus| u32::from(bonus.kind)).collect();
    assert!(!kinds.is_empty() && kinds.iter().all(|kind| [APPLY_NORMAL_HIT_DAMAGE_BONUS, APPLY_SKILL_DAMAGE_BONUS].contains(kind)), "{kinds:?}");
}
