//! Game master level, console and commands (/item, /goto, /warp).

#[path = "../common/mod.rs"]
mod common;
use common::*;

#[tokio::test]
async fn a_game_master_gets_the_console_and_may_create_items() {
    let (item_saves, mut saved_items) = tokio::sync::mpsc::unbounded_channel();
    let (mut client, _task, _requests, context) = connect_recording(ServiceRole::GameChannelCore, None, None, Some(item_saves)).await;
    publish_game_master(&context, 5);
    enter_game(&mut client).await;
    assert_eq!(read_chat(&mut client).await, (chat::CHAT_TYPE_COMMAND, 0, "ConsoleEnable".to_string()));

    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/item 27001 25")).await;
    let created = ItemSet::decode(&mut &client.read(<ItemSet as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((created.vnum, created.count), (27001, 25));
    // The fake db service delivered an item on cell 6; the new one takes the first free cell.
    assert_eq!((created.cell.window_type, created.cell.cell), (1, 0));
    let stored = saved_items.recv().await.unwrap();
    assert_eq!((stored.id, stored.vnum, stored.count, stored.window), (5000, 27001, 25, 1));
}

#[tokio::test]
async fn a_player_gets_no_console_and_no_game_master_commands() {
    let (mut client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_game_master(&context, 0);
    enter_game(&mut client).await;
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/item 27001 25")).await;
    assert_eq!(read_chat(&mut client).await, (chat::CHAT_TYPE_INFO, 0, "There is no such command.".to_string()));
}

#[tokio::test]
async fn a_command_that_is_not_a_known_game_command_gets_the_same_answer_for_everybody() {
    let (mut client, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_game_master(&context, 5);
    enter_game(&mut client).await;
    read_chat(&mut client).await; // the console line
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/dance")).await;
    assert_eq!(read_chat(&mut client).await.2, "There is no such command.");
}

#[tokio::test]
async fn goto_stores_the_new_place_and_sends_the_client_to_the_core_that_hosts_it() {
    let (saves, mut saved) = tokio::sync::mpsc::unbounded_channel();
    let (mut client, _task, _requests, context) = connect_recording(ServiceRole::GameChannelCore, None, Some(saves), None).await;
    publish_game_master(&context, 5);
    enter_game(&mut client).await;
    read_chat(&mut client).await; // the console line

    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/goto 30 40")).await;
    assert_eq!(read_chat(&mut client).await.2, "You goto ( 30, 40 )");
    let warp = Warp::decode(&mut &client.read(<Warp as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    // The test map starts at 0/0, and the core of map 1 is announced as 10.1.2.3:30003.
    assert_eq!((warp.header, warp.x, warp.y), (game_to_client::WARP, 3_000, 4_000));
    assert_eq!((warp.addr, warp.port), (i32::from_le_bytes([10, 1, 2, 3]), 30003));
    // The character is stored at the place it is sent to, so the next login finds it there.
    let table = saved.recv().await.unwrap();
    assert_eq!((table.x, table.y), (3_000, 4_000));
}

#[tokio::test]
async fn the_game_master_level_is_read_when_the_character_loads_not_later() {
    let (mut first, _first_vid, _second, _second_vid, context) = two_players_in_the_game().await;
    // The characters loaded before the tables made anybody a game master, so the level they got is player.
    publish_game_master(&context, 5);
    first.send(&chat_request(chat::CHAT_TYPE_TALKING, "/warp hero")).await;
    assert_eq!(read_chat(&mut first).await.2, "There is no such command.");
}

#[tokio::test]
async fn a_game_master_warps_to_a_player_by_name() {
    let (mut first, _task, _requests, context) = connect_full(ServiceRole::GameChannelCore, None).await;
    publish_game_master(&context, 5);
    enter_game(&mut first).await;
    read_chat(&mut first).await; // the console line
    let (mut second, _second_task) = attach_client(&context);
    enter_game(&mut second).await;
    read_chat(&mut second).await;
    read_appearance(&mut first).await;
    read_appearance(&mut second).await;

    first.send(&chat_request(chat::CHAT_TYPE_TALKING, "/warp Nobody")).await;
    assert_eq!(read_chat(&mut first).await.2, "There is no one by the name of Nobody.");
    first.send(&chat_request(chat::CHAT_TYPE_TALKING, "/warp hero")).await;
    let warp = Warp::decode(&mut &first.read(<Warp as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!((warp.x, warp.y), (1_000, 1_000), "where the other player stands");
    // The one who warped vanishes from the other screen.
    use hyunasf_protocol::generated::game_to_client::CharacterDelete;
    let gone = CharacterDelete::decode(&mut &second.read(<CharacterDelete as WireCodec>::WIRE_SIZE).await[..]).unwrap();
    assert_eq!(gone.header, game_to_client::CHARACTER_DEL);
}
