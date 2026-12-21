//! Random base bonuses (`APPLY_RANDOM`, `docs/plans/apply-random.md`): a new serpent weapon rolls its bonus, the
//! item saved to the db service carries it (AR3 / AR4), and the character gets it when the weapon is worn.
//! The item packet carrying it is pinned in the unit tests of `inventory`; the db side in `tests/database/item_flow.rs`.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use std::sync::Arc;

use hyunasf_client::events::ServerEvent;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::item_apply_random::ItemApplyRandomTable;
use hyunasf_game_service::point_types::POINT_ATTBONUS_STONE;
use hyunasf_protocol::apply_types::{APPLY_ATTBONUS_STONE, APPLY_RANDOM};
use hyunasf_protocol::generated::client_to_game::ItemUse;
use hyunasf_protocol::generated::constants::{ITEM_WEAPON, WEARABLE_WEAPON};
use hyunasf_protocol::generated::tables::{AdminInfo, ItemApply, ItemIDRangeTable, ItemTable, PlayerItemApplyRandom};

const SERPENT_SWORD: u32 = 363;

/// A +3 serpent sword whose second apply rolls from group 20, and a group 20 with one type and one path: the roll is
/// always "strong against metin stones" with the fourth value of the path. The character is a game master, so it
/// can make the sword with `/item`.
fn prepare(context: &ServiceContext) {
    let mut sword = ItemTable { vnum: SERPENT_SWORD, name: FixedCString::from_text("Serpent Sword+3"), size: 2, kind: ITEM_WEAPON as u8, wear_flags: WEARABLE_WEAPON, values: [0, 0, 0, 13, 15, 0], ..ItemTable::default() };
    sword.applies[1] = ItemApply { kind: APPLY_RANDOM as u8, value: 20 };
    let values: Vec<String> = [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18].iter().map(i32::to_string).collect();
    let random_table = ItemApplyRandomTable::parse(&format!("20\tAPPLY_ATTBONUS_STONE\t1\t{}", values.join("\t"))).unwrap();
    let admin = AdminInfo { account: FixedCString::from_text("hero"), name: FixedCString::from_text("hero"), authority: 5, ..AdminInfo::default() };
    let range = ItemIDRangeTable { min: 5000, max: 5999, usable_item_id_min: 5000 };
    context.item_ids.set_range(&range);
    context.tables.publish(BootTables { items: [(SERPENT_SWORD, sword)].into(), admins: vec![admin], item_id_range: Some(range), item_apply_random: Arc::new(random_table), ..BootTables::default() });
}

#[tokio::test]
async fn a_new_serpent_sword_is_saved_with_its_roll_and_gives_it_when_worn() {
    let (item_saves, mut saved_items) = tokio::sync::mpsc::unbounded_channel();
    let (_client, _task, _requests, context) = connect_recording(ServiceRole::GameChannelCore, None, None, Some(item_saves)).await;
    prepare(&context);
    let (mut connection, _) = enter_game_as_core(&context).await;

    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, &format!("/item {SERPENT_SWORD}"))).await.unwrap();
    let cell = wait_for_event(&mut connection, |event| match event {
        ServerEvent::ItemPlaced { place, vnum: SERPENT_SWORD, .. } => Some(place.cell),
        _ => None,
    })
    .await;
    let saved = loop {
        let item = tokio::time::timeout(std::time::Duration::from_secs(5), saved_items.recv()).await.expect("the sword is saved").unwrap();
        if item.vnum == SERPENT_SWORD {
            break item;
        }
    };
    assert_eq!(saved.apply_random[1], PlayerItemApplyRandom { kind: APPLY_ATTBONUS_STONE as u8, value: 6, path: 1 }, "the second slot rolls");
    assert_eq!(saved.apply_random[0], PlayerItemApplyRandom::default());
    connection.send(&ItemUse { header: client_to_game::ITEM_USE, cell: ItemPos { window_type: 1, cell } }.to_wire_bytes()).await.unwrap();
    let strong_against_stones = wait_for_event(&mut connection, |event| match event {
        ServerEvent::PlayerPoints(points) => Some(points.points[POINT_ATTBONUS_STONE]),
        _ => None,
    })
    .await;
    assert_eq!(strong_against_stones, 6, "path 1 of group 20 at +3");
}
