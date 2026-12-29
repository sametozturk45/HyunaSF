//! Who is in the game, and on which core (HyunaSF). The original kept no such list in its db process; a core asked
//! the others over P2P. The cores report every character that enters, changes its map or level, and leaves
//! ([`PresenceChange`]); a core that disconnects takes its characters with it.

use std::collections::BTreeMap;
use std::sync::Mutex;

use futures::future::BoxFuture;
use hyunasf_protocol::game_events::{CharacterPresence, PresenceChange};

use crate::handlers;
use crate::peer::{PeerHandle, PeerId};
use crate::state::{DbState, PeerLifecycleListener};

#[derive(Default)]
pub struct PresenceRegistry {
    characters: Mutex<BTreeMap<u32, (PeerId, CharacterPresence)>>,
}

impl PresenceRegistry {
    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<u32, (PeerId, CharacterPresence)>> {
        self.characters.lock().expect("presence registry poisoned")
    }

    /// The answer tells whether somebody came to this core or left the game; another map or level of somebody who was there
    /// is no news.
    pub fn apply(&self, peer: PeerId, change: PresenceChange) -> bool {
        let mut characters = self.lock();
        match change {
            PresenceChange::InGame { character } => {
                let before = characters.insert(character.player_id, (peer, character));
                before.is_none_or(|(owner, _)| owner != peer)
            }
            // A character that moved to another core is announced there; the old core has no say any more.
            PresenceChange::Left { player_id } => {
                let is_here = characters.get(&player_id).is_some_and(|(owner, _)| *owner == peer);
                if is_here {
                    characters.remove(&player_id);
                }
                is_here
            }
        }
    }

    /// The characters that went with the core.
    pub fn forget_peer(&self, peer: PeerId) -> Vec<u32> {
        let mut characters = self.lock();
        let gone = characters.iter().filter(|(_, (owner, _))| *owner == peer).map(|(player_id, _)| *player_id).collect();
        characters.retain(|_, (owner, _)| *owner != peer);
        gone
    }

    pub fn find(&self, player_id: u32) -> Option<(PeerId, CharacterPresence)> {
        self.lock().get(&player_id).cloned()
    }

    /// The character of this name; upper and lower case do not matter, as in the game.
    pub fn find_by_name(&self, name: &str) -> Option<(PeerId, CharacterPresence)> {
        self.lock().values().find(|(_, character)| character.character_name.eq_ignore_ascii_case(name)).cloned()
    }

    /// Everybody in the game, by character id.
    pub fn all(&self) -> Vec<(PeerId, CharacterPresence)> {
        self.lock().values().cloned().collect()
    }
}

/// The characters of a core that is gone are not in the game any more, and it answers no orders.
pub struct PresenceListener;

impl PeerLifecycleListener for PresenceListener {
    fn on_peer_disconnected<'a>(&'a self, state: &'a DbState, peer: &'a PeerHandle) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            for player_id in state.presence.forget_peer(peer.id()) {
                handlers::party::announce_member(state, player_id);
            }
            state.core_orders.forget_peer(peer.id());
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/presence.rs"]
mod tests;
