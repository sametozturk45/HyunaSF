//! Several players in one world: seeing each other, walking, speaking, leaving.

#[path = "../common/mod.rs"]
mod common;
use common::*;

#[tokio::test]
async fn players_that_enter_in_sight_of_each_other_appear_on_each_others_screen() {
    two_players_in_the_game().await;
}

#[tokio::test]
async fn a_step_of_one_player_is_shown_to_the_other() {
    use hyunasf_protocol::generated::game_to_client::Move as StepOfAnother;
    let (mut first, first_vid, mut second, _, _) = two_players_in_the_game().await;
    let walk = ClientMove { header: client_to_game::MOVE, func: 1, arg: 0, rot: 9, x: 1300, y: 1000, time: 5_000 };
    first.send(&walk.to_wire_bytes()).await;
    let step = StepOfAnother::decode(&mut &second.read(<StepOfAnother as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((step.header, step.vid, step.x, step.y, step.rot, step.time), (game_to_client::MOVE, first_vid, 1300, 1000, 9, 5_000));
    assert_eq!(step.duration, 1_000, "300 units at the default pace of 300 units a second");
}

#[tokio::test]
async fn what_one_player_says_is_heard_by_both() {
    let (mut first, first_vid, mut second, _, _) = two_players_in_the_game().await;
    first.send(&chat_request(chat::CHAT_TYPE_TALKING, "hello")).await;
    assert_eq!(read_chat(&mut second).await, (chat::CHAT_TYPE_TALKING, first_vid, "hero : hello".to_string()));
    assert_eq!(read_chat(&mut first).await, (chat::CHAT_TYPE_TALKING, first_vid, "hero : hello".to_string()));
}

#[tokio::test(start_paused = true)]
async fn a_player_who_leaves_vanishes_from_the_other_screen() {
    use hyunasf_protocol::generated::game_to_client::CharacterDelete;
    let (mut first, first_vid, mut second, _, _) = two_players_in_the_game().await;
    first.send(&chat_request(chat::CHAT_TYPE_TALKING, "/phase_select")).await;
    for _ in 0..4 {
        read_chat(&mut first).await;
    }
    // The exit countdown the first player sees also reaches the second as nothing: only the removal does.
    let gone = CharacterDelete::decode(&mut &second.read(<CharacterDelete as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((gone.header, gone.id), (game_to_client::CHARACTER_DEL, first_vid));
}

#[tokio::test]
async fn a_new_weapon_shows_on_the_other_screen() {
    use hyunasf_protocol::generated::game_to_client::{CharacterUpdate, ItemDelDeprecated};
    let (mut first, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    // The item table knows the weapon the fake db service delivers (vnum 11), so it is in the inventory.
    publish_weapons(&context);
    let first_vid = enter_game(&mut first).await;
    let (mut second, _second_task) = attach_client(&context);
    enter_game(&mut second).await;
    assert_ne!(read_appearance(&mut first).await.0, first_vid);
    read_appearance(&mut second).await;

    first.send(&item_use(1, 6)).await;
    first.read(<ItemDelDeprecated as WireCodec>::WIRE_SIZE).await;
    first.read(<ItemSet as WireCodec>::WIRE_SIZE).await;
    first.read(<CharacterUpdate as WireCodec>::WIRE_SIZE).await;
    let seen = CharacterUpdate::decode(&mut &second.read(<CharacterUpdate as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((seen.vid, seen.part[1]), (first_vid, 11), "the other player sees the weapon");
}

#[tokio::test]
async fn quests_can_find_a_player_who_entered_the_game() {
    let (mut client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let vid = enter_game(&mut client).await;
    let newcomers = hyunasf_game_service::world::PlayerSearch { except_vid: 0, map_index: 1, minimum_level: 1, maximum_level: 1, job_conditions: 0 };
    assert_eq!(context.world.find_player(&newcomers, &mut fastrand::Rng::new()), Some(vid));
    let veterans = hyunasf_game_service::world::PlayerSearch { minimum_level: 2, maximum_level: 100, ..newcomers };
    assert_eq!(context.world.find_player(&veterans, &mut fastrand::Rng::new()), None);
}
