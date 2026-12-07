//! Test support of `src/game/src/quest/player_link.rs`: stands in for the connection that serves a player link.

use super::*;

/// Runs the tasks of a player on this thread until the link is dropped; for tests that stand in for a connection.
pub fn serve_for_tests(mut character: PlayerCharacter, mut tasks: tokio::sync::mpsc::UnboundedReceiver<PlayerTask>, sent: std::sync::mpsc::Sender<Vec<u8>>) -> PlayerCharacter {
    while let Some(task) = tasks.blocking_recv() {
        let mut access = PlayerAccess::new(&mut character, Arc::default(), None, Arc::default());
        task(&mut access);
        for packet in access.packets {
            let _ = sent.send(packet);
        }
    }
    character
}
