//! Unit tests of `src/db/src/marriage.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn engagements_exclude_further_ones_and_names_follow_their_player() {
    let mut book = MarriageBook::default();
    assert_eq!(book.check_add(9, 4), Ok(()));
    let marriage = book.add(9, 4, "nine", "four", 100);
    assert_eq!((marriage.pid1, marriage.pid2, marriage.name1.as_str(), marriage.name2.as_str()), (4, 9, "four", "nine"));
    assert_eq!(book.check_add(4, 7), Err(MarriageError::AlreadyMarried { pid1: 4, pid2: 7 }));
    assert_eq!(book.get(9).unwrap().other(9), Some(4));
    assert!(book.get(5).is_none());
}

#[test]
fn updates_need_the_right_couple_and_ignore_no_ops() {
    let mut book = MarriageBook::default();
    book.add(1, 2, "a", "b", 0);
    assert_eq!(book.update_changes(1, 3, 5, 0), Err(MarriageError::NotUnderMarriage { pid1: 1, pid2: 3 }));
    assert_eq!(book.update_changes(2, 1, 0, 0), Ok(false), "nothing would change");
    assert_eq!(book.update_changes(2, 1, 50, 0), Ok(true));
    let updated = book.update(2, 1, 50, 1).unwrap();
    assert_eq!((updated.love_point, updated.is_married), (50, 1));
    assert!(book.remove(2, 1).is_some());
    assert!(book.remove(2, 1).is_none());
}

#[test]
fn a_wedding_starts_after_five_seconds_and_ends_an_hour_later() {
    let mut board = WeddingBoard::default();
    board.ready(1000, 7, 1, 2);
    assert!(board.take_due_starts(1004).is_empty());
    let started = board.take_due_starts(1005);
    assert_eq!(started, vec![Wedding { time: 1005, map_index: 7, pid1: 1, pid2: 2 }]);
    assert_eq!(board.running().len(), 1);
    assert!(board.take_due_ends(1005 + 3599).is_empty());
    assert_eq!(board.take_due_ends(1005 + 3600).len(), 1);
    assert!(board.running().is_empty());
}

#[test]
fn a_wedding_ended_by_a_core_is_not_ended_again_by_the_timer() {
    let mut board = WeddingBoard::default();
    board.ready(0, 1, 5, 6);
    board.take_due_starts(10);
    assert!(board.end_running(6, 5).is_none(), "the couple is looked up in the order the cores gave it");
    assert!(board.end_running(5, 6).is_some());
    assert!(board.take_due_ends(100_000).is_empty());
}
