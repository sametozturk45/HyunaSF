//! The hit points and spell points that come back on their own while the character is in the game.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use std::time::Duration;

use hyunasf_client::events::ServerEvent;
use hyunasf_client::transport::ServerConnection;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::point_types::{POINT_HP, POINT_SP};
use hyunasf_game_service::skill_casting::{ATTRIBUTE_NORMAL, FLAG_SELF_ONLY};
use hyunasf_protocol::generated::constants::FUNC_COMBO;
use hyunasf_protocol::generated::tables::{AdminInfo, SkillTable};

/// A buff of the ninja that costs 100 spell points here.
const BUFF: u32 = 33;

/// The next value the client hears of one of its points.
async fn next_value(connection: &mut ServerConnection<DuplexStream>, own_vid: u32, point: usize) -> i64 {
    wait_for_event(connection, |event| match event {
        ServerEvent::PointChanged { vid, kind, value } if vid == own_vid && usize::from(kind) == point => Some(value),
        _ => None,
    })
    .await
}

#[tokio::test(start_paused = true)]
async fn the_client_learns_every_three_seconds_what_came_back_less_after_an_attack() {
    let (_unused, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let buff = SkillTable {
        vnum: BUFF,
        kind: 2,
        max_level: 1,
        flag: FLAG_SELF_ONLY,
        skill_attr_type: ATTRIBUTE_NORMAL,
        point_on: FixedCString::from_text("NONE"),
        duration_poly: FixedCString::from_text("60"),
        sp_cost_poly: FixedCString::from_text("100"),
        ..SkillTable::default()
    };
    let admin = AdminInfo { account: FixedCString::from_text("cutthroat"), name: FixedCString::from_text("hero"), authority: 5, ..AdminInfo::default() };
    context.tables.publish(BootTables { skills: [(BUFF, buff)].into(), admins: vec![admin], ..BootTables::default() });
    let (mut ninja, played) = enter_game_as_core_with(&context, "cutthroat").await;
    ninja.send_chat(chat::CHAT_TYPE_TALKING, &format!("/setskill {BUFF} 1")).await.unwrap();
    ninja.send_use_skill(BUFF, 0).await.unwrap();
    let paid = next_value(&mut ninja, played.vid, POINT_SP).await;

    // A swing in the second before the recovery, then nothing any more.
    tokio::time::sleep(Duration::from_secs(1)).await;
    ninja.send_move(FUNC_COMBO as u8, 0, 0, 1000, 1000, 1).await.unwrap();
    let started = tokio::time::Instant::now();
    let after_the_swing = next_value(&mut ninja, played.vid, POINT_SP).await;
    let healed_after_the_swing = next_value(&mut ninja, played.vid, POINT_HP).await;
    assert_eq!(started.elapsed().as_secs(), 2, "three seconds after the character entered the game");
    let rested = next_value(&mut ninja, played.vid, POINT_SP).await;
    let healed_at_rest = next_value(&mut ninja, played.vid, POINT_HP).await;
    assert_eq!(started.elapsed().as_secs(), 5);
    // The ninja has at most 260 spell points: 2 and a 200th right after the swing; later 2 and a 100th, for it is wounded.
    assert_eq!((after_the_swing - paid, rested - after_the_swing), (3, 4));
    // It came with 760 of 810 hit points: 15 and a 100th in motion; at rest 15 and a 20th would be more than it lacks.
    assert_eq!((healed_after_the_swing, healed_at_rest), (760 + 23, 810));
}
