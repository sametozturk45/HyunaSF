//! Unit tests of `src/game/src/block_mode.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn every_choice_survives_in_the_quest_flags() {
    for bits in 0..64 {
        let mut quests = PlayerQuests::default();
        BlockMode(bits).store_in(&mut quests);
        assert_eq!(BlockMode::stored_in(&quests), BlockMode(bits));
    }
}

#[test]
fn a_new_choice_replaces_the_old_one() {
    let mut quests = PlayerQuests::default();
    BlockMode::WHISPER.store_in(&mut quests);
    assert_eq!(quests.flag("game_option.block_whisper"), 1);
    BlockMode::EXCHANGE.store_in(&mut quests);
    assert_eq!((quests.flag("game_option.block_whisper"), quests.flag("game_option.block_exchange")), (0, 1));
}
