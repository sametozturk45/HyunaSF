//! What a killed monster leaves behind: gold and items on the ground that the killer takes.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_game_service::drop_tables::DropTables;
use hyunasf_game_service::point_types::POINT_GOLD;
use hyunasf_game_service::population::KillReport;
use hyunasf_game_service::world::PlayerEvent;
use hyunasf_protocol::generated::client_to_game::ItemPickup;
use hyunasf_protocol::generated::game_to_client::{ItemGroundAdd, ItemGroundDel, Points};
use hyunasf_protocol::generated::tables::MobTable;

/// A king (rank 5) that always drops gold: a thousand gold, spilled in 25 to 35 piles.
fn king() -> MobTable {
    let mut table = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
    (table.vnum, table.level, table.rank, table.gold_min, table.gold_max) = (2001, 1, 5, 1_000, 1_000);
    table
}

fn kill_report(killer_vid: u32) -> KillReport {
    KillReport { vid: 60_000, vnum: 2001, level: 1, experience: 0, gold_minimum: 1_000, gold_maximum: 1_000, drop_item_vnum: 0, x: 1000, y: 1000, damage_by_player: vec![(killer_vid, 10)], map_index: 1, table: king() }
}

#[tokio::test]
async fn gold_spilled_by_a_killed_monster_is_picked_up_by_the_killer() {
    let (mut client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_game_master(&context, 0);
    assert!(context.drop_tables.set(DropTables::default()).is_ok());
    let vid = enter_game(&mut client).await;

    // The monster dies: its drops fall to the ground around the place where it stood.
    context.world.notify(vid, PlayerEvent::Loot { kill: Box::new(kill_report(vid)) });
    let first = ItemGroundAdd::decode(&mut &client.read(<ItemGroundAdd as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((first.header, first.vnum), (game_to_client::ITEM_GROUND_ADD, 1), "a pile of gold");
    let piles = context.ground_items.lock().unwrap().len();
    assert!((25..=35).contains(&piles), "a king spills 25 to 35 piles, got {piles}");
    for _ in 1..piles {
        client.read(<ItemGroundAdd as WireCodec>::WIRE_SIZE).await;
    }

    // The killer takes a pile: the purse grows and the pile disappears.
    let pile = context.ground_items.lock().unwrap().get(first.vid).expect("the first pile lies there").count;
    client.send(&ItemPickup { header: client_to_game::ITEM_PICKUP, vid: first.vid }.to_wire_bytes()).await;
    let points = Points::decode(&mut &client.read(<Points as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!(points.points[POINT_GOLD], i64::from(pile));
    let gone = ItemGroundDel::decode(&mut &client.read(<ItemGroundDel as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((gone.header, gone.vid), (game_to_client::ITEM_GROUND_DEL, first.vid));
    assert_eq!(context.ground_items.lock().unwrap().len(), piles - 1);
}
