//! Unit tests of `src/db/src/guild_war.rs`; compiled into that module as its `tests` child.

use super::*;

fn spec(kind: u8, first: u32, second: u32) -> WarSpec {
    WarSpec { kind, guilds: [first, second], reservation: None, max_player: 0, max_score: 0 }
}

fn declaration(from: u32, to: u32) -> Declaration {
    Declaration { kind: 1, from, to, max_player: 10, max_score: 100 }
}

#[test]
fn declarations_are_unique_per_direction_and_removed_both_ways() {
    let mut board = GuildWarBoard::default();
    board.add_declaration(declaration(1, 2));
    board.add_declaration(Declaration { kind: 2, ..declaration(1, 2) });
    board.add_declaration(declaration(2, 1));
    assert_eq!(board.declarations().len(), 2);
    assert_eq!(board.declarations()[0].kind, 1, "the first declaration of a pair is kept");
    board.remove_declaration(2, 1);
    assert!(board.declarations().is_empty());
}

#[test]
fn war_length_depends_on_the_kind_and_scores_follow_the_gaining_side() {
    let mut board = GuildWarBoard::default();
    board.start_war(spec(0, 9, 4), 1000);
    board.start_war(spec(1, 5, 6), 1000);
    assert_eq!(board.war(4, 9).unwrap().end_time, 1000 + 1800);
    assert_eq!(board.war(5, 6).unwrap().end_time, 1000 + 172_800);

    // Guild 9 is the higher id, so it owns the second score slot.
    assert_eq!(board.update_score(9, 4, 3, 7), Some(ScoreUpdate { score: 3, bet_score: 7 }));
    assert_eq!(board.update_score(4, 9, 1, 0), Some(ScoreUpdate { score: 1, bet_score: 0 }));
    assert_eq!(board.update_score(9, 4, -1, 0), Some(ScoreUpdate { score: 2, bet_score: 7 }));
    assert_eq!(board.war(4, 9).unwrap().scores, [1, 2]);
    assert_eq!(board.update_score(1, 2, 1, 1), None, "no war between these guilds");
}

#[test]
fn finished_wars_leave_a_rematch_penalty_for_twelve_hours() {
    let mut board = GuildWarBoard::default();
    board.start_war(spec(0, 1, 2), 0);
    assert!(!board.is_rematch_penalty(1, 2, 10));
    assert!(board.remove_war(2, 1, 100).is_some());
    assert!(board.remove_war(2, 1, 100).is_none());
    assert!(board.is_rematch_penalty(1, 2, 100 + 43_199));
    assert!(!board.is_rematch_penalty(1, 2, 100 + 43_200));
}

#[test]
fn due_wars_and_waiting_wars_come_out_in_time_order() {
    let mut board = GuildWarBoard::default();
    board.start_war(spec(0, 1, 2), 0);
    assert!(board.due_wars(1799).is_empty());
    assert_eq!(board.due_wars(1800), vec![(1, 2)]);

    let waiting = |first: u32| WaitingWar { kind: 1, guilds: [first, 99], war_price: 0, initial_score: 0, reservation: None, max_player: 0, max_score: 0 };
    board.schedule_waiting_war(20, waiting(2));
    board.schedule_waiting_war(10, waiting(1));
    assert!(board.take_due_waiting_wars(9).is_empty());
    assert_eq!(board.take_due_waiting_wars(25).iter().map(|war| war.guilds[0]).collect::<Vec<_>>(), vec![1, 2]);
}
