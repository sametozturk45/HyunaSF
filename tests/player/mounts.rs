//! Riding a mount costume: `/ride` and `/unmount`, what the others see, and what a rider may not do.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_client::events::ServerEvent;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_protocol::generated::constants::{APPLY_MOUNT, COSTUME_MOUNT, ITEM_COSTUME};
use hyunasf_protocol::generated::tables::{ItemApply, ItemTable};

/// A mob number: the animal of the mount.
const BOAR: u32 = 20_201;

type CoreConnection = hyunasf_client::transport::ServerConnection<DuplexStream>;

/// The item the fake db service's character carries (vnum 11 on cell 6) is a mount.
fn publish_a_mount(context: &ServiceContext) {
    let mount = ItemTable { vnum: 11, size: 1, kind: ITEM_COSTUME as u8, sub_type: COSTUME_MOUNT as u8, applies: [ItemApply { kind: APPLY_MOUNT as u8, value: BOAR as i32 }, ItemApply::default(), ItemApply::default()], ..ItemTable::default() };
    context.tables.publish(BootTables { items: [(11, mount)].into(), ..BootTables::default() });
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
