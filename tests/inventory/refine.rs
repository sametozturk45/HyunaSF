//! Refining at a blacksmith: the item handed over opens the refine window, the answer refines it.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use std::collections::HashMap;

use hyunasf_client::events::ServerEvent;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::refine::BLACKSMITH_NPC;
use hyunasf_protocol::generated::client_to_game::{GiveItem, Refine};
use hyunasf_protocol::generated::constants::{ITEM_WEAPON, REFINE_TYPE_NORMAL};
use hyunasf_protocol::generated::game_to_client::RefineInformation;
use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemTable, MobTable, RefineTable};

/// The fake db service's character carries item 77 (vnum 11) on cell 6. Here 11 is a +0 sword that a free, sure
/// recipe refines into the +1 sword 12; a blacksmith stands next to the character.
fn prepare(context: &ServiceContext) -> u32 {
    let sword = |vnum: u32, name: &str, refined_vnum: u32, refine_set: u16| (vnum, ItemTable { vnum, name: FixedCString::from_text(name), kind: ITEM_WEAPON as u8, size: 1, refined_vnum, refine_set, ..ItemTable::default() });
    let items: HashMap<u32, ItemTable> = [sword(11, "Sword+0", 12, 1), sword(12, "Sword+1", 0, 0)].into();
    let refines = [(1, RefineTable { id: 1, cost: 0, prob: 100, ..RefineTable::default() })].into();
    let mut blacksmith = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
    blacksmith.vnum = BLACKSMITH_NPC;
    let mobs: HashMap<u32, MobTable> = [(BLACKSMITH_NPC, blacksmith)].into();
    let range = ItemIDRangeTable { min: 5000, max: 5999, usable_item_id_min: 5000 };
    context.item_ids.set_range(&range);
    context.tables.publish(BootTables { items, refines, mobs: mobs.clone(), item_id_range: Some(range), ..BootTables::default() });
    let mut population = context.population.lock().unwrap();
    let mut next_vid = 70_000;
    population.summon_around(&context.world, 1, (1000, 1000), BLACKSMITH_NPC, 1, &mobs, 0, || {
        next_vid += 1;
        next_vid
    });
    population.find_by_vnum(BLACKSMITH_NPC, 1).expect("the blacksmith stands there")
}

fn give(target_vid: u32, cell: u16) -> Vec<u8> {
    GiveItem { header: client_to_game::ITEM_GIVE, target_vid, item_pos: ItemPos { window_type: 1, cell }, item_count: 1 }.to_wire_bytes()
}

fn refine(cell: u16, kind: u8) -> Vec<u8> {
    Refine { header: client_to_game::REFINE, pos: cell, kind, low: 0, medium: 0, extra: 0, total: 0, reopen: 0 }.to_wire_bytes()
}

#[tokio::test]
async fn a_sword_handed_to_the_blacksmith_comes_back_one_grade_better() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut connection, _) = enter_game_as_core(&context).await;
    let blacksmith = prepare(&context);

    connection.send(&give(blacksmith, 6)).await.unwrap();
    let offer = wait_for_event(&mut connection, |event| match event {
        ServerEvent::Other { header: game_to_client::REFINE_INFORMATION, bytes } => Some(RefineInformation::decode(&mut &bytes[..]).unwrap()),
        _ => None,
    })
    .await;
    assert_eq!((offer.kind, offer.pos, offer.src_vnum, offer.result_vnum, offer.prob), (REFINE_TYPE_NORMAL as u8, 6, 11, 12, 100));

    // As in the original: the client hears of the success first, then the item changes, then the window closes.
    connection.send(&refine(6, REFINE_TYPE_NORMAL as u8)).await.unwrap();
    wait_for_event(&mut connection, |event| match event {
        ServerEvent::Chat(message) if message.text == "RefineSuceeded" => Some(()),
        _ => None,
    })
    .await;
    let (place, vnum) = wait_for_event(&mut connection, |event| match event {
        ServerEvent::ItemPlaced { place, vnum, .. } => Some((place, vnum)),
        _ => None,
    })
    .await;
    assert_eq!((place.cell, vnum), (6, 12), "the +1 sword takes the place of the +0 one");
    wait_for_event(&mut connection, |event| match event {
        ServerEvent::Other { header: game_to_client::REFINE_CLOSE, .. } => Some(()),
        _ => None,
    })
    .await;
}

#[tokio::test]
async fn an_answer_without_an_offer_refines_nothing() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut connection, _) = enter_game_as_core(&context).await;
    prepare(&context);

    // No item was handed over: the answer is ignored (the original refined anyway).
    connection.send(&refine(6, REFINE_TYPE_NORMAL as u8)).await.unwrap();
    // A chat line sent afterwards comes back first: nothing happened to the sword in between.
    connection.send(&chat_request(0, "still here")).await.unwrap();
    let first = wait_for_event(&mut connection, |event| match event {
        ServerEvent::ItemPlaced { vnum, .. } => Some(format!("item {vnum}")),
        ServerEvent::Chat(message) => Some(message.text),
        _ => None,
    })
    .await;
    assert!(first.ends_with("still here"), "{first}");
}
