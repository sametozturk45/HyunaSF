//! Unit tests of `src/db/src/monarch.rs`; compiled into that module as its `tests` child.

use super::*;

fn crowned(empire: usize, pid: u32, money: i64) -> MonarchBook {
    let mut book = MonarchBook::default();
    book.crown(empire, pid, b"king", money);
    book
}

#[test]
fn everybody_votes_once() {
    let mut book = MonarchBook::default();
    assert!(book.vote(1, 10));
    assert!(!book.vote(1, 11));
    assert!(book.vote(2, 10));
}

#[test]
fn candidates_are_unique_per_player_and_removed_by_name() {
    let mut book = MonarchBook::default();
    assert!(book.add_candidate(5, b"queen"));
    assert!(!book.add_candidate(5, b"other"));
    assert!(book.add_candidate(6, b"duke"));
    assert_eq!(book.remove_candidate(b"queen"), Some(5));
    assert_eq!(book.remove_candidate(b"queen"), None);
    assert_eq!(book.candidates().len(), 1);
}

#[test]
fn the_treasury_has_a_ceiling_and_never_goes_negative() {
    let mut book = crowned(1, 7, 1_999_999_990);
    assert_eq!(book.add_money(1, 5), Deposit::Stored(1_999_999_995));
    assert_eq!(book.add_money(1, 10), Deposit::OverLimit, "would pass two billion");
    assert_eq!(book.info().money[1], 1_999_999_995);
    assert_eq!(book.add_money(9, 1), Deposit::UnknownEmpire);
    assert_eq!(book.dec_money(1, 2_000_000_000), None);
    assert_eq!(book.dec_money(1, 995), Some(1_999_999_000));
}

#[test]
fn only_the_monarch_can_take_money() {
    let mut book = crowned(2, 7, 100);
    assert_eq!(book.take_money(2, 8, 10), None);
    assert_eq!(book.take_money(2, 7, 101), None);
    assert_eq!(book.take_money(2, 7, 40), Some(60));
    assert!(book.is_monarch(2, 7) && !book.is_monarch(1, 7) && !book.is_monarch(-1, 7));
}

#[test]
fn dethroning_clears_the_empire_and_loading_keeps_other_empires() {
    let mut book = crowned(3, 9, 50);
    assert_eq!(book.empire_of_monarch(b"king"), Some(3));
    book.dethrone(3);
    assert_eq!((book.info().pid[3], book.info().money[3], book.empire_of_monarch(b"king")), (0, 0, None));

    let mut loaded = MonarchInfo::default();
    loaded.pid[1] = 4;
    loaded.money[1] = 12;
    let mut book = crowned(2, 8, 5);
    book.merge_loaded(&loaded);
    assert_eq!((book.info().pid[1], book.info().money[1], book.info().pid[2]), (4, 12, 8));
}
