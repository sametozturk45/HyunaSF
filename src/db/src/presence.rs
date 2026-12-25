//! Who is in the game, and on which core (HyunaSF). The original kept no such list in its db process; a core asked
//! the others over P2P. The cores report every character that enters, changes its map or level, and leaves
//! ([`PresenceChange`]); a core that disconnects takes its characters with it.

use std::collections::BTreeMap;
use std::sync::Mutex;

use futures::future::BoxFuture;
use hyunasf_protocol::game_events::{CharacterPresence, PresenceChange};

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

    pub fn apply(&self, peer: PeerId, change: PresenceChange) {
        let mut characters = self.lock();
        match change {
            PresenceChange::InGame { character } => {
                characters.insert(character.player_id, (peer, character));
            }
            // A character that moved to another core is announced there; the old core has no say any more.
            PresenceChange::Left { player_id } => {
                if characters.get(&player_id).is_some_and(|(owner, _)| *owner == peer) {
                    characters.remove(&player_id);
                }
            }
        }
    }

    pub fn forget_peer(&self, peer: PeerId) {
        self.lock().retain(|_, (owner, _)| *owner != peer);
    }

    pub fn find(&self, player_id: u32) -> Option<(PeerId, CharacterPresence)> {
        self.lock().get(&player_id).cloned()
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
            state.presence.forget_peer(peer.id());
            state.core_orders.forget_peer(peer.id());
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/presence.rs"]
mod tests;
