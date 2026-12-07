//! Storing the character: where it walked, at the end of the connection and on the timer.

#[path = "../common/mod.rs"]
mod common;
use common::*;

#[tokio::test(start_paused = true)]
async fn leaving_the_game_stores_where_the_character_walked() {
    let (saves, mut saved) = tokio::sync::mpsc::unbounded_channel();
    let (mut client, _task, _requests, _context) = connect_recording(ServiceRole::GameChannelCore, None, Some(saves), None).await;
    enter_game(&mut client).await;
    let walk = ClientMove { header: client_to_game::MOVE, func: 1, arg: 0, rot: 18, x: 1200, y: 1300, time: 0 };
    client.send(&walk.to_wire_bytes()).await;
    client.send(&chat_request(chat::CHAT_TYPE_TALKING, "/phase_select")).await;
    for _ in 0..4 {
        read_chat(&mut client).await;
    }
    let table = saved.recv().await.unwrap();
    assert_eq!((table.x, table.y, table.dir, table.map_index), (1200, 1300, 18, 1));
    assert_eq!(table.name.to_text_lossy(), "hero");
}

#[tokio::test(start_paused = true)]
async fn the_connection_closing_stores_the_character_and_so_does_the_timer() {
    let (saves, mut saved) = tokio::sync::mpsc::unbounded_channel();
    let (mut client, task, _requests, _context) = connect_recording(ServiceRole::GameChannelCore, None, Some(saves), None).await;
    enter_game(&mut client).await;
    // Five quiet minutes later the periodic save has run.
    tokio::time::sleep(SAVE_INTERVAL + std::time::Duration::from_secs(1)).await;
    assert!(saved.recv().await.is_some(), "periodic save");
    // The client going away stores the character once more.
    drop(client);
    task.await.unwrap().unwrap();
    assert!(saved.recv().await.is_some(), "save on disconnect");
}
