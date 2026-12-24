//! Riding a mount costume: `/ride` and `/unmount`, what the others see, the mount that walks beside its owner, and what a
//! rider may not do.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_client::events::ServerEvent;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_protocol::generated::constants::{APPLY_MOUNT, COSTUME_MOUNT, FUNC_MOVE, FUNC_WAIT, ITEM_COSTUME};
use hyunasf_protocol::generated::tables::{ItemApply, ItemTable, MobTable};

/// A mob number: the animal of the mount.
const BOAR: u32 = 20_201;

type CoreConnection = hyunasf_client::transport::ServerConnection<DuplexStream>;

/// The item the fake db service's character carries (vnum 11 on cell 6) is a mount.
fn publish_a_mount(context: &ServiceContext) {
    let mount = ItemTable { vnum: 11, size: 1, kind: ITEM_COSTUME as u8, sub_type: COSTUME_MOUNT as u8, applies: [ItemApply { kind: APPLY_MOUNT as u8, value: BOAR as i32 }, ItemApply::default(), ItemApply::default()], ..ItemTable::default() };
    let mut boar = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
    (boar.vnum, boar.kind, boar.moving_speed) = (BOAR, 1, 100);
    context.tables.publish(BootTables { items: [(11, mount)].into(), mobs: [(BOAR, boar)].into(), ..BootTables::default() });
}

async fn say(connection: &mut CoreConnection, line: &str) {
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, line)).await.unwrap();
}

/// The mount in the next description of the character `vid` (the packet the client reads the mount from).
async fn next_described_mount(connection: &mut CoreConnection, vid: u32) -> u32 {
    wait_for_event(connection, |event| match event {
        ServerEvent::CharacterDescribed(description) if description.vid == vid => Some(description.mount_vnum),
        _ => None,
    })
    .await
}

async fn next_info_line(connection: &mut CoreConnection) -> String {
    wait_for_event(connection, |event| match event {
        ServerEvent::Chat(message) if message.kind == chat::CHAT_TYPE_INFO => Some(message.text),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn everybody_in_sight_sees_a_player_get_on_and_off() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_a_mount(&context);
    let (mut rider, hero) = enter_game_as_core(&context).await;
    let (mut watcher, _) = enter_game_as_core(&context).await;
    assert_eq!(next_described_mount(&mut watcher, hero.vid).await, 0, "it stands there on foot");

    say(&mut rider, "/ride").await;
    assert_eq!(next_described_mount(&mut watcher, hero.vid).await, BOAR);
    // Whoever comes later sees it on the mount too.
    let (mut late, _) = enter_game_as_core(&context).await;
    assert_eq!(next_described_mount(&mut late, hero.vid).await, BOAR);

    say(&mut rider, "/ride").await;
    assert_eq!(next_described_mount(&mut watcher, hero.vid).await, 0);
    say(&mut rider, "/ride").await;
    assert_eq!(next_described_mount(&mut watcher, hero.vid).await, BOAR);
    say(&mut rider, "/unmount").await;
    assert_eq!(next_described_mount(&mut watcher, hero.vid).await, 0);
}

#[tokio::test]
async fn a_rider_shows_no_emotions() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_a_mount(&context);
    let (mut rider, _) = enter_game_as_core(&context).await;
    say(&mut rider, "/ride").await;
    say(&mut rider, "/clap").await;
    assert_eq!(next_info_line(&mut rider).await, "[LS;1043]");
}

#[tokio::test]
async fn without_a_mount_there_is_nothing_to_ride() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_weapons(&context);
    let (mut hero, _) = enter_game_as_core(&context).await;
    say(&mut hero, "/ride").await;
    assert_eq!(next_info_line(&mut hero).await, "[LS;501]");
}

/// The VID of the hero's animal that appears next.
async fn next_walking_mount(connection: &mut CoreConnection) -> u32 {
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
async fn a_mount_walks_beside_whoever_got_off_until_it_is_ridden_again() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_a_mount(&context);
    let (mut rider, hero) = enter_game_as_core(&context).await;
    let (mut watcher, _) = enter_game_as_core(&context).await;
    say(&mut rider, "/ride").await;
    say(&mut rider, "/ride").await;
    let animal = next_walking_mount(&mut watcher).await;
    assert_eq!(next_walking_mount(&mut rider).await, animal);

    say(&mut rider, "/ride").await;
    assert_eq!(next_described_mount(&mut watcher, hero.vid).await, BOAR);
    wait_until_gone(&mut watcher, animal).await;
    wait_until_gone(&mut rider, animal).await;
}

#[tokio::test]
async fn a_walking_mount_leaves_with_its_owner_and_comes_back_with_it() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_a_mount(&context);
    let (mut watcher, _) = enter_game_as_core(&context).await;
    let (mut rider, _) = enter_game_as_core(&context).await;
    say(&mut rider, "/ride").await;
    say(&mut rider, "/unmount").await;
    let animal = next_walking_mount(&mut watcher).await;
    drop(rider);
    wait_until_gone(&mut watcher, animal).await;

    let (mut rider, hero) = enter_game_as_core(&context).await;
    let returned = next_walking_mount(&mut watcher).await;
    assert_ne!(returned, animal);
    say(&mut rider, "/ride").await;
    assert_eq!(next_described_mount(&mut watcher, hero.vid).await, BOAR, "it came back on foot, so this gets on");
    wait_until_gone(&mut watcher, returned).await;
}

/// Whoever gets on or off looks where it looked before, and so does the animal it leaves.
#[tokio::test]
async fn rider_and_mount_keep_looking_where_the_player_looked() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_a_mount(&context);
    let (mut rider, hero) = enter_game_as_core(&context).await;
    let (mut watcher, _) = enter_game_as_core(&context).await;
    let place = context.world.place_of_player(hero.vid).unwrap();
    let turn = hyunasf_protocol::generated::client_to_game::Move { header: hyunasf_protocol::generated::headers::client_to_game::MOVE, func: FUNC_WAIT as u8, arg: 0, rot: 27, x: place.x, y: place.y, time: 1_000 };
    rider.send(&turn.to_wire_bytes()).await.unwrap();
    wait_for_event(&mut watcher, |event| matches!(event, ServerEvent::CharacterMoved(movement) if movement.vid == hero.vid).then_some(())).await;

    for _ in 0..2 {
        say(&mut rider, "/ride").await;
        assert_eq!(next_angle(&mut watcher, |added| added.vid == hero.vid).await, 135.0, "getting on");
        say(&mut rider, "/ride").await;
        assert_eq!(next_angle(&mut watcher, |added| added.vid == hero.vid).await, 135.0, "getting off");
        assert_eq!(next_angle(&mut watcher, |added| added.race_num == BOAR).await, 135.0, "the animal");
    }
}

/// Which way the next one that appears and is `wanted` looks.
async fn next_angle(connection: &mut CoreConnection, wanted: impl Fn(&hyunasf_protocol::generated::game_to_client::CharacterAdd) -> bool) -> f32 {
    wait_for_event(connection, |event| match event {
        ServerEvent::CharacterAdded(added) if wanted(&added) => Some(added.angle),
        _ => None,
    })
    .await
}

/// The walking mount goes to where its owner will be, so the world has to know that a player is on its way.
#[tokio::test]
async fn the_world_knows_the_walk_of_a_player_until_it_stops() {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut hero, me) = enter_game_as_core(&context).await;
    let (mut watcher, _) = enter_game_as_core(&context).await;
    let start = context.world.place_of_player(me.vid).unwrap();
    for (func, is_walking) in [(FUNC_MOVE, true), (FUNC_WAIT, false)] {
        let step = hyunasf_protocol::generated::client_to_game::Move { header: hyunasf_protocol::generated::headers::client_to_game::MOVE, func: func as u8, arg: 0, rot: 0, x: start.x, y: start.y + 90, time: 1_000 };
        hero.send(&step.to_wire_bytes()).await.unwrap();
        wait_for_event(&mut watcher, |event| matches!(event, ServerEvent::CharacterMoved(movement) if movement.vid == me.vid && u32::from(movement.func) == func).then_some(())).await;
        let snapshot = context.world.player_snapshots().into_iter().find(|player| player.vid == me.vid).unwrap();
        assert_eq!((snapshot.x, snapshot.y), (start.x, start.y + 90));
        assert_eq!(snapshot.walk.map(|walk| walk.from), is_walking.then_some((start.x, start.y)));
    }
}
