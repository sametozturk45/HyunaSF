//! Effects of a character over logout, warp and death.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use std::time::Duration;

use hyunasf_client::events::ServerEvent;
use hyunasf_game_service::affects::AFFECT_UNIQUE_ABILITY;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::point_types::POINT_ATT_GRADE_BONUS;
use hyunasf_game_service::skill_casting::SkillEffect;
use hyunasf_game_service::world::PlayerEvent;
use hyunasf_protocol::generated::constants::{ITEM_USE, USE_ABILITY_UP};
use hyunasf_protocol::generated::tables::{AdminInfo, ItemTable};

type CoreConnection = hyunasf_client::transport::ServerConnection<DuplexStream>;

/// The item the fake db service's character carries (vnum 11 on cell 6) is a potion of attack speed for ten minutes;
/// the character is a game master.
fn publish_a_speed_potion(context: &ServiceContext) {
    let potion = ItemTable { vnum: 11, size: 1, kind: ITEM_USE as u8, sub_type: USE_ABILITY_UP as u8, values: [7, 600, 10, 0, 0, 0], ..ItemTable::default() };
    let admin = AdminInfo { account: FixedCString::from_text("hero"), name: FixedCString::from_text("hero"), authority: 5, ..AdminInfo::default() };
    context.tables.publish(BootTables { items: [(11, potion)].into(), admins: vec![admin], ..BootTables::default() });
}

/// The seconds the potion has left when the client is told that it runs.
async fn potion_started(connection: &mut CoreConnection) -> i32 {
    wait_for_event(connection, |event| match event {
        ServerEvent::AffectAdded { kind: AFFECT_UNIQUE_ABILITY, apply_value: 10, duration_seconds, .. } => Some(duration_seconds),
        _ => None,
    })
    .await
}

#[tokio::test(start_paused = true)]
async fn an_effect_waits_while_its_character_is_away() {
    let (client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    drop(client);
    publish_a_speed_potion(&context);
    let (mut connection, _) = enter_game_as_core(&context).await;
    connection.send(&item_use(1, 6)).await.unwrap();
    assert_eq!(potion_started(&mut connection).await, 600);
    tokio::time::sleep(Duration::from_secs(100)).await;
    drop(connection);
    tokio::time::sleep(Duration::from_secs(1000)).await;

    let (mut connection, _) = enter_game_as_core(&context).await;
    let left = potion_started(&mut connection).await;
    assert!((495..=501).contains(&left), "{left} seconds");
}

#[tokio::test(start_paused = true)]
async fn an_effect_the_player_ended_does_not_come_back() {
    let (client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    drop(client);
    publish_a_speed_potion(&context);
    let (mut connection, _) = enter_game_as_core(&context).await;
    connection.send(&item_use(1, 6)).await.unwrap();
    potion_started(&mut connection).await;
    end_the_potion(&mut connection).await;
    drop(connection);

    let (mut connection, _) = enter_game_as_core(&context).await;
    let started = tokio::time::timeout(Duration::from_secs(1), potion_started(&mut connection)).await;
    assert!(started.is_err(), "the potion runs again");
}

async fn end_the_potion(connection: &mut CoreConnection) {
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, &format!("/remove_affect {AFFECT_UNIQUE_ABILITY}"))).await.unwrap();
    wait_for_event(connection, |event| matches!(event, ServerEvent::AffectRemoved { kind: AFFECT_UNIQUE_ABILITY, .. }).then_some(())).await;
}

/// The client is back in the game before the connection it warped away from has ended: that one must not bring back
/// what ended in the meantime.
#[tokio::test(start_paused = true)]
async fn the_connection_before_a_warp_stores_the_effects_only_once() {
    let (client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    drop(client);
    publish_a_speed_potion(&context);
    let (mut before, _) = enter_game_as_core(&context).await;
    before.send(&item_use(1, 6)).await.unwrap();
    potion_started(&mut before).await;
    before.send(&chat_request(chat::CHAT_TYPE_TALKING, "/goto 10 10")).await.unwrap();
    wait_for_event(&mut before, |event| matches!(event, ServerEvent::Warped { .. }).then_some(())).await;

    let (mut after, _) = enter_game_as_core(&context).await;
    potion_started(&mut after).await;
    end_the_potion(&mut after).await;
    drop(before);
    tokio::time::sleep(Duration::from_secs(5)).await;
    drop(after);
    let (mut again, _) = enter_game_as_core(&context).await;
    assert!(tokio::time::timeout(Duration::from_secs(1), potion_started(&mut again)).await.is_err(), "the potion runs again");
}

#[tokio::test(start_paused = true)]
async fn a_potion_goes_on_and_a_buff_ends_when_the_character_dies() {
    let (client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    drop(client);
    publish_a_speed_potion(&context);
    let (mut connection, character) = enter_game_as_core(&context).await;
    connection.send(&item_use(1, 6)).await.unwrap();
    potion_started(&mut connection).await;
    let buff = SkillEffect::Timed { apply_on: POINT_ATT_GRADE_BONUS as u8, amount: 30, flag: 0, duration_seconds: 300, sp_cost: 0, replaces: true };
    context.world.notify(character.vid, PlayerEvent::SkillEffects { skill_vnum: 4, effects: vec![buff] });
    wait_for_event(&mut connection, |event| matches!(event, ServerEvent::AffectAdded { kind: 4, .. }).then_some(())).await;

    let snapshot = context.world.player_snapshots().into_iter().find(|player| player.vid == character.vid).expect("in the game");
    snapshot.vitals.take_damage(1_000_000).expect("alive before");
    let ended = wait_for_event(&mut connection, |event| match event {
        ServerEvent::AffectRemoved { kind, .. } => Some(kind),
        _ => None,
    })
    .await;
    assert_eq!(ended, 4);
    drop(connection);
    let (mut connection, _) = enter_game_as_core(&context).await;
    let first_back = wait_for_event(&mut connection, |event| match event {
        ServerEvent::AffectAdded { kind, .. } => Some(kind),
        _ => None,
    })
    .await;
    assert_eq!(first_back, AFFECT_UNIQUE_ABILITY, "the buff is gone for good");
}
