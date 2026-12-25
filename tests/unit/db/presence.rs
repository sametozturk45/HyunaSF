//! Unit tests of `src/db/src/presence.rs`; compiled into that module as its `tests` child.

use super::*;

fn in_game(player_id: u32, map_index: i32) -> PresenceChange {
    PresenceChange::InGame { character: CharacterPresence { player_id, map_index, ..CharacterPresence::default() } }
}

fn places(registry: &PresenceRegistry) -> Vec<(PeerId, u32, i32)> {
    registry.all().into_iter().map(|(peer, character)| (peer, character.player_id, character.map_index)).collect()
}

#[test]
fn a_character_is_where_it_was_reported_last() {
    let registry = PresenceRegistry::default();
    registry.apply(1, in_game(7, 21));
    registry.apply(1, in_game(5, 21));
    registry.apply(1, in_game(7, 41));
    assert_eq!(places(&registry), [(1, 5, 21), (1, 7, 41)]);
    registry.apply(1, PresenceChange::Left { player_id: 7 });
    assert!(registry.find(7).is_none());
}

/// The goodbye of the old core may come after the hello of the new one.
#[test]
fn a_core_cannot_take_away_a_character_that_is_on_another_core_by_now() {
    let registry = PresenceRegistry::default();
    registry.apply(1, in_game(7, 21));
    registry.apply(2, in_game(7, 41));
    registry.apply(1, PresenceChange::Left { player_id: 7 });
    assert_eq!(places(&registry), [(2, 7, 41)]);
}

#[test]
fn a_core_that_is_gone_takes_its_characters_with_it() {
    let registry = PresenceRegistry::default();
    registry.apply(1, in_game(7, 21));
    registry.apply(2, in_game(8, 41));
    registry.forget_peer(1);
    assert_eq!(places(&registry), [(2, 8, 41)]);
}
