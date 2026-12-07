//! Unit tests of `src/db/src/repository/player.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn sub_skill_points_follow_level_and_skill_levels() {
    let mut player = PlayerTable { level: 30, ..PlayerTable::default() };
    player.skills[121].level = 25; // capped at 20
    player.skills[131].level = 3;
    player.skills[SKILL_CREATE_INDEX].level = 9; // always reset
    recalculate_sub_skill_points(&mut player);
    assert_eq!(player.sub_skill_point, (30 - 9) - (20 + 3));
    assert_eq!(player.skills[SKILL_CREATE_INDEX].level, 0);

    player.level = 9;
    recalculate_sub_skill_points(&mut player);
    assert_eq!(player.sub_skill_point, 0);
}

#[test]
fn short_blobs_are_zero_padded() {
    let quickslots: [hyunasf_protocol::generated::tables::Quickslot; 36] = decode_raw_blob(&[2, 7]).unwrap();
    assert_eq!((quickslots[0].kind, quickslots[0].pos), (2, 7));
    assert_eq!((quickslots[35].kind, quickslots[35].pos), (0, 0));
}
