//! Unit tests of `src/client/app/src/game/quest_log.rs`; compiled into that module as its `tests` child.

use super::*;

fn begun(index: u16, category: u16, title: &str) -> QuestNotice {
    QuestNotice { index, category, is_begun: Some(true), title: Some(title.to_owned()), ..QuestNotice::default() }
}

fn titles(log: &QuestLog) -> Vec<&str> {
    log.quests().iter().map(|quest| quest.title.as_str()).collect()
}

#[test]
fn quests_come_change_and_go_in_the_order_the_server_tells() {
    let mut log = QuestLog::default();
    log.apply(begun(7, 0, "Kayıp Mektup"), 0.0);
    log.apply(begun(9, 1, "Kurt Avı"), 0.0);
    assert_eq!(titles(&log), ["Kayıp Mektup", "Kurt Avı"]);
    // A change keeps what it does not name; an empty text names nothing.
    log.apply(QuestNotice { index: 7, counter_name: Some("Mektup".to_owned()), counter_value: Some(2), title: Some(String::new()), ..QuestNotice::default() }, 1.0);
    let quest = &log.quests()[0];
    assert_eq!((quest.title.as_str(), quest.counter_name.as_str(), quest.counter_value), ("Kayıp Mektup", "Mektup", 2));
    // A quest that begins anew goes to the end of the list and forgets what it was.
    log.apply(begun(7, 0, "Kayıp Mektup II"), 2.0);
    assert_eq!(titles(&log), ["Kurt Avı", "Kayıp Mektup II"]);
    assert_eq!(log.quests()[1].counter_name, "");
    // A quest that leaves is gone; one that was never there leaves nothing behind.
    log.apply(QuestNotice { index: 9, is_begun: Some(false), ..QuestNotice::default() }, 3.0);
    log.apply(QuestNotice { index: 55, is_begun: Some(false), ..QuestNotice::default() }, 3.0);
    assert_eq!(titles(&log), ["Kayıp Mektup II"]);
    assert_eq!(log.revision(), 6);
}

#[test]
fn a_change_of_an_unknown_quest_puts_it_on_the_list() {
    let mut log = QuestLog::default();
    log.apply(QuestNotice { index: 12, category: 3, title: Some("Bayram".to_owned()), ..QuestNotice::default() }, 5.0);
    assert_eq!((log.quests()[0].index, log.quests()[0].category, log.quests()[0].title.as_str()), (12, 3, "Bayram"));
}

#[test]
fn the_groups_of_the_list_hold_their_quests_and_scripts_name_the_scroll_group_by_another_number() {
    let mut log = QuestLog::default();
    log.apply(begun(1, 0, "Ana"), 0.0);
    log.apply(begun(2, 99, "Parşömen"), 0.0);
    log.apply(begun(3, 6, "Parşömen II"), 0.0);
    assert_eq!(log.quests_in(0).map(|quest| quest.index).collect::<Vec<_>>(), [1]);
    assert_eq!(log.quests_in(6).map(|quest| quest.index).collect::<Vec<_>>(), [2, 3]);
    assert_eq!(log.quests_in(99).count(), 0);
}

#[test]
fn the_clock_runs_down_from_when_it_was_set() {
    let mut log = QuestLog::default();
    log.apply(QuestNotice { clock_name: Some("Kalan süre".to_owned()), clock_value: Some(90), ..begun(4, 0, "Acele") }, 100.0);
    assert_eq!((log.quests()[0].remaining_seconds(100.0), log.quests()[0].remaining_seconds(130.5), log.quests()[0].remaining_seconds(200.0)), (90, 59, -10));
    // Setting the clock anew starts it from then; a negative time is a clock that does not run.
    log.apply(QuestNotice { index: 4, clock_value: Some(30), ..QuestNotice::default() }, 150.0);
    assert_eq!(log.quests()[0].remaining_seconds(160.0), 20);
    log.apply(QuestNotice { index: 4, clock_value: Some(-1), ..QuestNotice::default() }, 160.0);
    assert_eq!(log.quests()[0].remaining_seconds(500.0), 0);
}
