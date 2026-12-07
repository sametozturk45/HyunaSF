//! Unit tests of `src/db/src/guild.rs`; compiled into that module as its `tests` child.

use super::*;

fn registry_with(guild: u32, gold: i32, ladder_point: i32) -> GuildRegistry {
    let mut registry = GuildRegistry::default();
    registry.set_loaded(guild, GuildStats { gold, ladder_point, win: 2, draw: 1, loss: 3, ..GuildStats::default() });
    registry
}

#[test]
fn ladder_points_never_go_negative_and_unknown_guilds_are_ignored() {
    let mut registry = registry_with(1, 0, 10);
    assert_eq!(registry.change_ladder_point(1, 5).unwrap().ladder_point, 15);
    let snapshot = registry.change_ladder_point(1, -100).unwrap();
    assert_eq!((snapshot.ladder_point, snapshot.win, snapshot.draw, snapshot.loss), (0, 2, 1, 3));
    assert_eq!(registry.change_ladder_point(9, 1), None);
}

#[test]
fn war_results_count_up_per_guild() {
    let mut registry = registry_with(1, 0, 40);
    assert_eq!(registry.record_war_result(1, WarResult::Win), Some(3));
    assert_eq!(registry.record_war_result(1, WarResult::Draw), Some(2));
    assert_eq!(registry.record_war_result(1, WarResult::Loss), Some(4));
    assert_eq!(registry.record_war_result(2, WarResult::Win), None);
    assert_eq!((registry.ladder_point_of(1), registry.ladder_point_of(2)), (40, 0));
}

#[test]
fn the_entry_fee_is_taken_from_both_guilds_or_from_none() {
    let mut registry = registry_with(1, 100, 0);
    registry.set_loaded(2, GuildStats { gold: 50, ..GuildStats::default() });
    assert_eq!(registry.take_entry_fee(1, 3, 10), Err(EntryFeeRefusal::UnknownGuild));
    assert_eq!(registry.take_entry_fee(1, 2, 60), Err(EntryFeeRefusal::NotEnoughGold));
    assert_eq!((registry.get(1).unwrap().gold, registry.get(2).unwrap().gold), (100, 50));
    assert_eq!(registry.take_entry_fee(1, 2, 20), Ok((80, 30)));
}

#[test]
fn deposits_only_count_for_known_guilds_and_positive_amounts() {
    let mut registry = registry_with(1, 100, 0);
    assert_eq!(registry.deposit(1, 50), Some(150));
    assert_eq!(registry.deposit(1, 0), None);
    assert_eq!(registry.deposit(1, -5), None);
    assert_eq!(registry.deposit(2, 5), None);
}

#[test]
fn a_withdrawal_reserves_the_gold_until_the_core_confirms() {
    let mut registry = registry_with(1, 100, 0);
    assert_eq!(registry.begin_withdraw(1, 150), WithdrawDecision::Insufficient);
    assert_eq!(registry.begin_withdraw(2, 1), WithdrawDecision::UnknownGuild);
    assert_eq!(registry.begin_withdraw(1, 60), WithdrawDecision::Granted);
    assert_eq!(registry.get(1).unwrap().gold, 40);
    // Success announces the (already reduced) total; failure refunds without an announcement.
    assert_eq!(registry.settle_withdraw(1, true, 60), Some(40));
    assert_eq!(registry.settle_withdraw(1, false, 60), None);
    assert_eq!(registry.get(1).unwrap().gold, 100);
    assert_eq!(registry.settle_withdraw(2, true, 1), None);
}

#[test]
fn negative_withdrawals_are_refused_and_never_refund_negative_gold() {
    let mut registry = registry_with(1, 100, 0);
    assert_eq!(registry.begin_withdraw(1, -50), WithdrawDecision::NegativeAmount);
    assert_eq!(registry.get(1).unwrap().gold, 100);
    assert_eq!(registry.settle_withdraw(1, false, -50), None);
    assert_eq!(registry.get(1).unwrap().gold, 100);
}

#[test]
fn a_removed_guild_loses_stats_ranking_and_cooldowns() {
    let mut registry = registry_with(1, 100, 0);
    registry.set_ranking(&[1]);
    registry.start_skill_cooldown(0, 10, 1, 5);
    registry.start_skill_cooldown(0, 10, 2, 6);
    assert!(registry.remove(1));
    assert!(!registry.remove(1));
    assert!(registry.get(1).is_none());
    assert_eq!(registry.ranking_of(1), GUILD_RANK_MAX_NUM);
    assert_eq!(registry.take_ready_skills(100), vec![(2, 6)]);
}

#[test]
fn ranking_counts_every_row_and_defaults_to_the_last_place() {
    let mut registry = GuildRegistry::default();
    registry.set_ranking(&[7, 8, 9]);
    assert_eq!((registry.ranking_of(7), registry.ranking_of(9), registry.ranking_of(1)), (1, 3, GUILD_RANK_MAX_NUM));
}

#[test]
fn skill_cooldowns_end_in_order() {
    let mut registry = GuildRegistry::default();
    registry.start_skill_cooldown(100, 30, 1, 10);
    registry.start_skill_cooldown(100, 10, 2, 20);
    assert!(registry.take_ready_skills(105).is_empty());
    assert_eq!(registry.take_ready_skills(110), vec![(2, 20)]);
    assert_eq!(registry.take_ready_skills(200), vec![(1, 10)]);
    assert!(registry.take_ready_skills(300).is_empty());
}
