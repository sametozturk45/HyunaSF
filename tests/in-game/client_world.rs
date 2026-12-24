//! Two Rust client cores in one world: seeing each other, walking, speaking, leaving.

#[path = "../common/mod.rs"]
mod common;
use common::*;
use hyunasf_client::events::ServerEvent;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_protocol::generated::constants::{ITEM_PET, PET_PAY};
use hyunasf_protocol::generated::tables::{ItemTable, MobTable};

#[tokio::test]
async fn players_that_enter_in_sight_of_each_other_see_each_other() {
    let (_first_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut first, first_character) = enter_game_as_core(&context).await;
    let (mut second, second_character) = enter_game_as_core(&context).await;
    assert_ne!(first_character.vid, second_character.vid);

    // The first player is told about the newcomer; the newcomer about the first player.
    let seen_by_first = wait_for_event(&mut first, |event| if let ServerEvent::CharacterAdded(add) = event { (add.vid != first_character.vid).then_some(add.vid) } else { None }).await;
    let seen_by_second = wait_for_event(&mut second, |event| if let ServerEvent::CharacterAdded(add) = event { (add.vid != second_character.vid).then_some(add.vid) } else { None }).await;
    assert_eq!((seen_by_first, seen_by_second), (second_character.vid, first_character.vid));
}

#[tokio::test]
async fn a_step_of_one_client_is_shown_to_the_other() {
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut first, first_character) = enter_game_as_core(&context).await;
    let (mut second, _) = enter_game_as_core(&context).await;

    first.send_move(1, 0, 9, 1300, 1000, 5_000).await.unwrap();
    let step = wait_for_event(&mut second, |event| if let ServerEvent::CharacterMoved(step) = event { (step.vid == first_character.vid).then_some(step) } else { None }).await;
    assert_eq!((step.x, step.y, step.rot, step.time, step.duration), (1300, 1000, 9, 5_000, 1_000), "300 units at the default pace of 300 units a second");
}

#[tokio::test]
async fn what_one_client_says_is_heard_by_both() {
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (mut first, first_character) = enter_game_as_core(&context).await;
    let (mut second, _) = enter_game_as_core(&context).await;

    first.send_chat(chat::CHAT_TYPE_TALKING, "hello").await.unwrap();
    for connection in [&mut first, &mut second] {
        let heard = wait_for_event(connection, |event| if let ServerEvent::Chat(message) = event { Some(message) } else { None }).await;
        assert_eq!((heard.speaker_vid, heard.text.as_str()), (first_character.vid, "hero : hello"));
    }
}

#[tokio::test]
async fn a_client_that_disconnects_vanishes_from_the_other_screen() {
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let (first, first_character) = enter_game_as_core(&context).await;
    let (mut second, _) = enter_game_as_core(&context).await;

    drop(first);
    let gone = wait_for_event(&mut second, |event| if let ServerEvent::CharacterRemoved { vid } = event { Some(vid) } else { None }).await;
    assert_eq!(gone, first_character.vid);
}

#[tokio::test]
async fn whom_an_archer_aims_at_is_told_to_the_other_client() {
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    let mut monster = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
    (monster.vnum, monster.max_hp) = (101, 100);
    const MONSTER_VID: u32 = 70_001;
    context.population.lock().unwrap().summon_around(&context.world, 1, (1100, 1000), 101, 1, &[(101, monster)].into(), 0, || MONSTER_VID);
    let (mut archer, archer_character) = enter_game_as_core(&context).await;
    let (mut watcher, _) = enter_game_as_core(&context).await;

    archer.send_fly_targeting(MONSTER_VID, 0, 0).await.unwrap();
    // Nobody has this number: only the place is told.
    archer.send_fly_targeting(999_999, 1200, 1300).await.unwrap();
    let mut next_aim = async || wait_for_event(&mut watcher, |event| if let ServerEvent::FlightAimed { shooter_vid, target_vid, x, y, is_further } = event { Some((shooter_vid, target_vid, x, y, is_further)) } else { None }).await;
    let (shooter_vid, target_vid, _, _, is_further) = next_aim().await;
    assert_eq!((shooter_vid, target_vid, is_further), (archer_character.vid, MONSTER_VID, false));
    assert_eq!(next_aim().await, (archer_character.vid, 0, 1200, 1300, false));
}

#[tokio::test]
async fn a_pet_appears_in_a_puff_and_says_when_it_walks_after_its_owner() {
    const PENGUIN: u32 = 34_437;
    let (_socket, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    // The item the fake db service's character carries (vnum 11 on cell 6) calls a pet.
    let seal = ItemTable { vnum: 11, size: 1, kind: ITEM_PET as u8, sub_type: PET_PAY as u8, values: [PENGUIN as i32, 0, 0, 0, 0, 0], ..ItemTable::default() };
    let mut penguin = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
    (penguin.vnum, penguin.kind, penguin.moving_speed) = (PENGUIN, 1, 100);
    context.tables.publish(BootTables { items: [(11, seal)].into(), mobs: [(PENGUIN, penguin)].into(), ..BootTables::default() });
    let (mut owner, _) = enter_game_as_core(&context).await;
    owner.send(&item_use(1, 6)).await.unwrap();
    let (pet, effect_file) = wait_for_event(&mut owner, |event| if let ServerEvent::EffectFileShown { vid, effect_file } = event { Some((vid, effect_file)) } else { None }).await;
    assert_eq!(effect_file, "d:\\ymir work\\effect\\etc\\appear_die\\npc2_appear.mse");

    // The owner goes six metres away: far enough to follow, not far enough to run (nine metres), wherever within a
    // metre the pet appeared.
    owner.send_move(1, 0, 18, 1600, 1000, 5_000).await.unwrap();
    let walk_mode = async {
        loop {
            if let ServerEvent::WalkModeChanged { vid, walks } = owner.next_event().await.unwrap() {
                return (vid, walks);
            }
        }
    };
    let world_goes_on = async {
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            let players = context.world.player_snapshots();
            context.population.lock().unwrap().tick(&context.world, hyunasf_game_service::connection::now_ms(), || context.next_vid(), &players);
        }
    };
    let told = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::select! {
            told = walk_mode => told,
            () = world_goes_on => unreachable!("the world never stops"),
        }
    });
    assert_eq!(told.await.expect("the pet never set out"), (pet, true));

    // Somebody who enters the game now has missed that word and hears it with the pet.
    let (mut latecomer, _) = enter_game_as_core(&context).await;
    let walks = wait_for_event(&mut latecomer, |event| if let ServerEvent::WalkModeChanged { vid, walks } = event { Some((vid, walks)) } else { None }).await;
    assert_eq!(walks, (pet, true));
}
