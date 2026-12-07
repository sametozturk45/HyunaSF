//! Unit tests of `src/db/src/guild_reservation.rs`; compiled into that module as its `tests` child.

use super::*;

fn reservation(power_from: i32, power_to: i32, handicap: i32) -> WarReservation {
    let data = GuildWarReserve { id: 1, guild_from: 10, guild_to: 20, power_from, power_to, handicap, ..GuildWarReserve::default() };
    WarReservation::new(data, BTreeMap::new())
}

#[test]
fn timings_depend_on_the_locale() {
    assert_eq!(WarTimings::for_locale("latin1"), WarTimings { wait_start_seconds: 5, reserve_seconds: 10 });
    assert_eq!(WarTimings::for_locale("turkey"), WarTimings { wait_start_seconds: 60, reserve_seconds: 180 });
}

#[test]
fn bets_are_checked_and_totalled_per_guild() {
    let mut reservation = reservation(0, 0, 0);
    assert_eq!(reservation.check_bet("amy", 99), Err(BetRefusal::InvalidGuild));
    assert_eq!(reservation.check_bet("amy", 10), Ok(()));
    reservation.record_bet("amy", 100, 10);
    reservation.record_bet("bob", 50, 20);
    assert_eq!((reservation.data.bet_from, reservation.data.bet_to), (100, 50));
    assert_eq!(reservation.check_bet("amy", 20), Err(BetRefusal::AlreadyBet));
    reservation.data.started = true;
    assert_eq!(reservation.check_bet("cat", 10), Err(BetRefusal::AlreadyStarted));
}

#[test]
fn the_stronger_guild_must_beat_the_weaker_by_the_handicap() {
    // "from" is stronger and has to win by more than 5 points.
    let strong_from = reservation(900, 100, 5);
    assert_eq!(strong_from.winner(20, 10), 10);
    assert_eq!(strong_from.winner(12, 10), 20, "won, but not by enough");
    assert_eq!(strong_from.winner(10, 20), 20);
    // "to" is stronger.
    let strong_to = reservation(100, 900, 5);
    assert_eq!(strong_to.winner(10, 20), 20);
    assert_eq!(strong_to.winner(10, 12), 10);
    assert_eq!(strong_to.winner(20, 10), 10);
}

#[test]
fn winners_split_ninety_percent_of_the_pot_by_stake() {
    let mut reservation = reservation(0, 0, 0);
    reservation.record_bet("amy", 300, 10);
    reservation.record_bet("bob", 100, 10);
    reservation.record_bet("cat", 600, 20);
    // Pot 1000; guild 10 holds 400 of stakes: amy 3/4, bob 1/4 of 900.
    assert_eq!(reservation.payouts(10), Ok(vec![("amy".to_string(), 675), ("bob".to_string(), 225)]));
    assert_eq!(reservation.payouts(20), Ok(vec![("cat".to_string(), 900)]));
    assert_eq!(reservation.refunds(), vec![("amy".into(), 300), ("bob".into(), 100), ("cat".into(), 600)]);
    let empty = super::tests::reservation(0, 0, 0);
    assert_eq!(empty.payouts(10), Err(PayoutRefusal::NoBetOnWinner));
}

#[test]
fn odds_come_from_the_formulas() {
    let (mut formulas, problems) = WarFormulas::new("lvp + rkp + alv + mc", "(pA - pB) / 2");
    assert!(problems.is_empty());
    let weak = GuildStrengthInputs { level: 1, ranking: 20, average_member_level: 10, member_count: 5 };
    let strong = GuildStrengthInputs { level: 20, ranking: 1, average_member_level: 90, member_count: 40 };
    let odds = formulas.rate(weak, strong);
    assert_eq!(odds.power_first, 500 + 500 + 10 + 5);
    assert_eq!(odds.power_second, 55000 + 55000 + 90 + 40);
    assert_eq!(odds.handicap, (odds.power_second - odds.power_first) / 2);
}

#[test]
fn unusable_formulas_report_a_problem_and_rate_zero() {
    let (mut formulas, problems) = WarFormulas::new("1 +* 2", "");
    assert_eq!(problems.len(), 1, "only the broken one is reported; an empty formula is accepted");
    let inputs = GuildStrengthInputs { level: 3, ranking: 3, average_member_level: 3, member_count: 3 };
    assert_eq!(formulas.rate(inputs, inputs), WarOdds { power_first: 0, power_second: 0, handicap: 0 });
}
