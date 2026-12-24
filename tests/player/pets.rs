//! Pets: calling one with its item, what the others see, and when it goes and comes back.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_client::events::ServerEvent;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_protocol::generated::client_to_game::ItemDestroy;
use hyunasf_protocol::generated::constants::{ITEM_PET, PET_PAY};
use hyunasf_protocol::generated::tables::{ItemTable, MobTable};

const PENGUIN: u32 = 34_437;

type CoreConnection = hyunasf_client::transport::ServerConnection<DuplexStream>;

/// The item the fake db service's character carries (vnum 11 on cell 6) calls a pet.
fn publish_a_pet(context: &ServiceContext) {
    let seal = ItemTable { vnum: 11, size: 1, kind: ITEM_PET as u8, sub_type: PET_PAY as u8, values: [PENGUIN as i32, 0, 0, 0, 0, 0], ..ItemTable::default() };
    let mut penguin = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
    (penguin.vnum, penguin.kind, penguin.moving_speed) = (PENGUIN, 1, 100);
    context.tables.publish(BootTables { items: [(11, seal)].into(), mobs: [(PENGUIN, penguin)].into(), ..BootTables::default() });
}

/// The VID of the pet that appears next.
async fn next_pet(connection: &mut CoreConnection) -> u32 {
    wait_for_event(connection, |event| match event {
        ServerEvent::CharacterDescribed(description) if description.name.to_text_lossy() == "hero - @NPCNAME@" => Some(description.vid),
        _ => None,
    })
    .await
}

async fn wait_until_gone(connection: &mut CoreConnection, vid: u32) {
    wait_for_event(connection, |event| matches!(event, ServerEvent::CharacterRemoved { vid: gone } if gone == vid).then_some(())).await;
}

#[tokio::test]
async fn everybody_in_sight_sees_a_pet_come_and_go() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_a_pet(&context);
    let (mut watcher, _) = enter_game_as_core(&context).await;
    let (mut owner, _) = enter_game_as_core(&context).await;
    owner.send(&item_use(1, 6)).await.unwrap();
    let pet = next_pet(&mut owner).await;
    assert_eq!(next_pet(&mut watcher).await, pet);
    owner.send(&item_use(1, 6)).await.unwrap();
    wait_until_gone(&mut watcher, pet).await;
    wait_until_gone(&mut owner, pet).await;
}

#[tokio::test]
async fn a_pet_leaves_with_its_owner_and_comes_back_with_it() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_a_pet(&context);
    let (mut watcher, _) = enter_game_as_core(&context).await;
    let (mut owner, _) = enter_game_as_core(&context).await;
    owner.send(&item_use(1, 6)).await.unwrap();
    let pet = next_pet(&mut watcher).await;
    drop(owner);
    wait_until_gone(&mut watcher, pet).await;
    let (mut owner, _) = enter_game_as_core(&context).await;
    let returned = next_pet(&mut owner).await;
    assert_ne!(returned, pet);
    assert_eq!(next_pet(&mut watcher).await, returned);
}

#[tokio::test]
async fn a_pet_goes_with_its_item() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_a_pet(&context);
    let (mut owner, _) = enter_game_as_core(&context).await;
    owner.send(&item_use(1, 6)).await.unwrap();
    let pet = next_pet(&mut owner).await;
    owner.send(&ItemDestroy { header: client_to_game::ITEM_DESTROY, cell: ItemPos { window_type: 1, cell: 6 } }.to_wire_bytes()).await.unwrap();
    wait_until_gone(&mut owner, pet).await;
}
