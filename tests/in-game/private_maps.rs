//! Private copies of a map: a game master opens one (`/private`), and what is in it stays apart from the map everybody
//! shares, although the places are the same.

#[path = "../common/mod.rs"]
mod common;
use common::*;

use hyunasf_client::events::ServerEvent;
use hyunasf_client::session::PlayedCharacter;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::connection::now_ms;
use hyunasf_game_service::map_instances::EMPTY_INSTANCE_LIFETIME_MS;
use hyunasf_game_service::world_population::beat;
use hyunasf_protocol::generated::tables::{AdminInfo, ItemTable, MobTable};

type CoreConnection = hyunasf_client::transport::ServerConnection<DuplexStream>;

const WOLF: u32 = 101;
/// The first and the second private copy of the map 1.
const FIRST_COPY: i32 = 10_000;
const SECOND_COPY: i32 = 10_001;

/// `hero` and `neighbour` are game masters of the highest level, and there are wolves.
fn publish_tables(context: &ServiceContext) {
    let item = ItemTable { vnum: 11, size: 1, ..ItemTable::default() };
    let mut wolf = MobTable::decode(&mut &vec![0u8; MobTable::WIRE_SIZE][..]).unwrap();
    (wolf.vnum, wolf.max_hp, wolf.level) = (WOLF, 100, 1);
    let admin = |name: &str| AdminInfo { account: FixedCString::from_text(name), name: FixedCString::from_text(name), authority: 5, ..AdminInfo::default() };
    context.tables.publish(BootTables { items: [(11, item)].into(), mobs: [(WOLF, wolf)].into(), admins: vec![admin("hero"), admin(NEIGHBOUR_NAME)], ..BootTables::default() });
}

async fn service() -> Arc<ServiceContext> {
    let (_client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_tables(&context);
    context
}

async fn say(connection: &mut CoreConnection, line: &str) {
    connection.send(&chat_request(chat::CHAT_TYPE_TALKING, line)).await.unwrap();
}

async fn next_info_line(connection: &mut CoreConnection) -> String {
    wait_for_event(connection, |event| match event {
        ServerEvent::Chat(message) if message.kind == chat::CHAT_TYPE_INFO => Some(message.text),
        _ => None,
    })
    .await
}

async fn next_talk(connection: &mut CoreConnection) -> String {
    wait_for_event(connection, |event| match event {
        ServerEvent::Chat(message) if message.kind == chat::CHAT_TYPE_TALKING => Some(message.text),
        _ => None,
    })
    .await
}

/// Types a command that warps, follows the warp to a new connection and returns that.
async fn warp_with(mut connection: CoreConnection, context: &Arc<ServiceContext>, login: &str, line: &str) -> (CoreConnection, PlayedCharacter) {
    say(&mut connection, line).await;
    wait_for_event(&mut connection, |event| matches!(event, ServerEvent::Warped { .. }).then_some(())).await;
    drop(connection);
    enter_game_as_core_with(context, login).await
}

/// The map the player is on, once it is in the world.
async fn map_of(context: &ServiceContext, vid: u32) -> i32 {
    let entered = async {
        loop {
            if let Some(place) = context.world.place_of_player(vid) {
                return place.map_index;
            }
            tokio::task::yield_now().await;
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), entered).await.expect("the player never came into the world")
}

#[tokio::test]
async fn two_players_on_the_same_place_of_two_copies_know_nothing_of_each_other() {
    let context = service().await;
    let (hero, _) = enter_game_as_core(&context).await;
    let (neighbour, _) = enter_game_as_core_with(&context, NEIGHBOUR_NAME).await;
    let (mut hero, hero_character) = warp_with(hero, &context, "hero", "/private 1").await;
    let (mut neighbour, neighbour_character) = warp_with(neighbour, &context, NEIGHBOUR_NAME, "/private 1").await;
    assert_eq!((map_of(&context, hero_character.vid).await, map_of(&context, neighbour_character.vid).await), (FIRST_COPY, SECOND_COPY));
    assert_eq!((hero_character.x, hero_character.y), (neighbour_character.x, neighbour_character.y), "the coordinates are those of the map");

    // A monster called in one copy, and what is said there, stay there: the first thing each hears is its own voice.
    say(&mut hero, &format!("/mob {WOLF} 1")).await;
    say(&mut hero, "anybody here").await;
    say(&mut neighbour, "hello").await;
    let mut seen_by_neighbour = Vec::new();
    let heard = wait_for_event(&mut neighbour, |event| match event {
        ServerEvent::CharacterAdded(added) if added.vid != neighbour_character.vid => {
            seen_by_neighbour.push(added.vid);
            None
        }
        ServerEvent::Chat(message) if message.kind == chat::CHAT_TYPE_TALKING => Some(message.text),
        _ => None,
    })
    .await;
    assert_eq!((heard.as_str(), seen_by_neighbour), ("neighbour : hello", vec![]));
    assert_eq!(next_talk(&mut hero).await, "hero : anybody here");

    // The wolf of the other copy cannot be attacked either, however near it is.
    let wolf = context.population.lock().unwrap().find_by_vnum(WOLF, FIRST_COPY).unwrap();
    let population = context.population.lock().unwrap();
    assert!(population.attackable_position(wolf, FIRST_COPY).is_some() && population.attackable_position(wolf, SECOND_COPY).is_none());
}

#[tokio::test]
async fn walking_keeps_the_player_in_its_copy_and_the_stored_place_is_outside() {
    let (saves, mut saved) = tokio::sync::mpsc::unbounded_channel();
    let (_client, _task, _requests, context) = connect_recording(ServiceRole::GameChannelCore, None, Some(saves), None).await;
    publish_tables(&context);
    let (hero, _) = enter_game_as_core(&context).await;
    let (mut hero, character) = warp_with(hero, &context, "hero", "/private 1").await;
    assert_eq!(map_of(&context, character.vid).await, FIRST_COPY);
    let on_the_way = saved.recv().await.unwrap();
    assert_eq!((on_the_way.map_index, on_the_way.x, on_the_way.y), (FIRST_COPY, 0, 0), "the warp stores where it goes");

    let step = hyunasf_protocol::generated::client_to_game::Move { header: client_to_game::MOVE, func: 1, x: 400, y: 300, ..Default::default() };
    hero.send(&step.to_wire_bytes()).await.unwrap();
    say(&mut hero, "still here").await;
    next_talk(&mut hero).await;
    let place = context.world.place_of_player(character.vid).unwrap();
    assert_eq!((place.map_index, place.x, place.y), (FIRST_COPY, 400, 300));

    // Whoever leaves the game inside comes back where it was before.
    drop(hero);
    let outside = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let table = saved.recv().await.unwrap();
            if table.map_index != FIRST_COPY {
                return table;
            }
        }
    })
    .await
    .expect("the character was never stored outside");
    assert_eq!((outside.map_index, outside.x, outside.y), (1, 1_000, 1_000));
    let (_hero, character) = enter_game_as_core(&context).await;
    assert_eq!((map_of(&context, character.vid).await, character.x), (1, 1_000));
}

#[tokio::test]
async fn a_game_master_warps_to_a_player_in_a_private_copy_and_moves_about_in_it() {
    let context = service().await;
    let (hero, _) = enter_game_as_core(&context).await;
    let (neighbour, _) = enter_game_as_core_with(&context, NEIGHBOUR_NAME).await;
    let (_hero, hero_character) = warp_with(hero, &context, "hero", "/private 1").await;
    assert_eq!(map_of(&context, hero_character.vid).await, FIRST_COPY);
    let (neighbour, character) = warp_with(neighbour, &context, NEIGHBOUR_NAME, "/warp hero").await;
    assert_eq!(map_of(&context, character.vid).await, FIRST_COPY);
    let (_neighbour, character) = warp_with(neighbour, &context, NEIGHBOUR_NAME, "/goto 3 4").await;
    assert_eq!((map_of(&context, character.vid).await, character.x, character.y), (FIRST_COPY, 300, 400));
}

#[tokio::test]
async fn an_empty_copy_is_cleared_away_after_five_minutes_and_its_number_lets_nobody_in() {
    let context = service().await;
    let (hero, _) = enter_game_as_core(&context).await;
    let (mut hero, character) = warp_with(hero, &context, "hero", "/private 1").await;
    assert_eq!(map_of(&context, character.vid).await, FIRST_COPY);
    say(&mut hero, &format!("/mob {WOLF} 2")).await;
    say(&mut hero, "now").await;
    next_talk(&mut hero).await;
    let monsters = || context.population.lock().unwrap().len();
    let copies = || context.map_instances.lock().unwrap().count_of(1);
    assert_eq!((monsters(), copies()), (2, 1));

    // With somebody inside it stays, however long that takes.
    let start = now_ms();
    beat(&context, start.wrapping_add(10 * EMPTY_INSTANCE_LIFETIME_MS));
    assert_eq!((monsters(), copies()), (2, 1));

    // The hero is on its way to the place it stands on when the copy goes: it comes out on the shared map.
    say(&mut hero, "/goto 5 5").await;
    wait_for_event(&mut hero, |event| matches!(event, ServerEvent::Warped { .. }).then_some(())).await;
    drop(hero);
    while context.world.place_of_player(character.vid).is_some() {
        tokio::task::yield_now().await;
    }
    beat(&context, start);
    beat(&context, start.wrapping_add(EMPTY_INSTANCE_LIFETIME_MS - 1));
    assert_eq!((monsters(), copies()), (2, 1), "it waits for somebody to come back");
    beat(&context, start.wrapping_add(EMPTY_INSTANCE_LIFETIME_MS));
    assert_eq!((monsters(), copies()), (0, 0));
    let (_hero, character) = enter_game_as_core(&context).await;
    assert_eq!((map_of(&context, character.vid).await, character.x), (1, 500));
}

#[tokio::test]
async fn a_map_of_another_core_is_not_copied() {
    let context = service().await;
    let (mut hero, _) = enter_game_as_core(&context).await;
    say(&mut hero, "/private 351").await;
    assert_eq!(next_info_line(&mut hero).await, "Can't find map by index 351");
    say(&mut hero, "/private").await;
    assert_eq!(next_info_line(&mut hero).await, "Usage: private <map index>");
}
