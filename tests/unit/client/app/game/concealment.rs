//! Unit tests of `src/client/app/src/game/concealment.rs`; compiled into that module as its `tests` child.

use hyunasf_client::events::ServerEvent;
use hyunasf_protocol::generated::constants::{CHAR_TYPE_MONSTER, CHAR_TYPE_PC, CHAR_TYPE_STONE};
use hyunasf_protocol::generated::game_to_client::CharacterAdd;

use super::super::world_state::WorldState;
use super::*;

const ONESELF: Onlooker = Onlooker { is_oneself: true, is_game_master: false };
const SOMEBODY: Onlooker = Onlooker { is_oneself: false, is_game_master: false };
const GAME_MASTER: Onlooker = Onlooker { is_oneself: false, is_game_master: true };
const GAME_MASTER_ITSELF: Onlooker = Onlooker { is_oneself: true, is_game_master: true };

/// An actor of the kind `kind` with the condition `bit` on it.
fn actor(kind: u32, bit: u32) -> Actor {
    let mut world = WorldState::default();
    world.apply(ServerEvent::CharacterAdded(CharacterAdd { header: 1, vid: 5, angle: 0.0, x: 0, y: 0, z: 0, kind: kind as u8, race_num: 1, moving_speed: 100, attack_speed: 100, state_flag: 0, affect_flag: [1 << bit, 0] }), 0.0);
    world.actor(5).unwrap().clone()
}

#[test]
fn a_camouflaged_player_is_half_seen_by_itself_and_by_game_masters_and_unseen_by_others() {
    for bit in [18, 27] {
        let hiding = actor(CHAR_TYPE_PC, bit);
        assert_eq!(Concealment::of(&hiding, false, ONESELF), Concealment { opacity: 0.5, is_drawn: true, hides_lasting_effects: true, hides_name: true });
        assert_eq!(Concealment::of(&hiding, false, SOMEBODY), Concealment { opacity: 0.0, is_drawn: true, hides_lasting_effects: true, hides_name: true });
        for onlooker in [GAME_MASTER, GAME_MASTER_ITSELF] {
            assert_eq!(Concealment::of(&hiding, false, onlooker), Concealment { opacity: 0.5, ..Concealment::NONE });
        }
        assert!(Concealment::of(&hiding, false, SOMEBODY).is_unseen() && !Concealment::of(&hiding, false, ONESELF).is_unseen());
    }
}

#[test]
fn a_wedding_dress_is_never_see_through() {
    let hiding = actor(CHAR_TYPE_PC, 18);
    for onlooker in [ONESELF, SOMEBODY, GAME_MASTER] {
        assert_eq!(Concealment::of(&hiding, true, onlooker).opacity, 1.0);
    }
}

#[test]
fn an_invisible_game_master_is_drawn_for_game_masters_only() {
    let invisible = actor(CHAR_TYPE_PC, 1);
    assert!(Concealment::of(&invisible, false, SOMEBODY).is_unseen());
    let to_game_masters = Concealment::of(&invisible, true, GAME_MASTER);
    assert_eq!((to_game_masters.is_drawn, to_game_masters.opacity), (true, 0.5));
}

#[test]
fn other_conditions_stones_and_the_names_of_monsters_are_not_hidden() {
    assert_eq!(Concealment::of(&actor(CHAR_TYPE_PC, 19), false, SOMEBODY), Concealment::NONE);
    assert_eq!(Concealment::of(&actor(CHAR_TYPE_STONE, 18), false, SOMEBODY), Concealment::NONE);
    assert!(!Concealment::of(&actor(CHAR_TYPE_MONSTER, 18), false, SOMEBODY).hides_name);
}

#[test]
fn a_body_blends_to_what_is_asked_within_a_second_and_back() {
    let mut blend = ConcealmentBlend::settled(1.0);
    blend.advance(0.5, 0.5);
    assert_eq!(blend.opacity(), 0.75);
    blend.advance(0.5, 0.75);
    assert_eq!(blend.opacity(), 0.5, "it does not go past what is asked");
    blend.advance(1.0, 0.5);
    assert_eq!(blend.opacity(), 0.75);
    blend.advance(0.0, 0.5);
    assert_eq!(blend.opacity(), 0.375, "a change on the way starts from where the body is");
    blend.advance(0.0, 1.0);
    assert_eq!(blend.opacity(), 0.0);
}

#[test]
fn whoever_comes_into_sight_hidden_is_not_seen_for_a_moment_first() {
    let mut blend = ConcealmentBlend::settled(0.0);
    blend.advance(0.0, 0.01);
    assert_eq!(blend.opacity(), 0.0);
}
