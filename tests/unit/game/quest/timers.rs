//! Unit tests of `src/game/src/quest/timers.rs`; compiled into that module as its `tests` child.

use super::*;

fn link(player_id: u32) -> PlayerLink {
    PlayerLink::new(player_id, tokio::sync::mpsc::unbounded_channel().0)
}

#[test]
fn a_timer_fires_once_when_due_and_a_loop_timer_again_a_cycle_later() {
    let start = Instant::now();
    let mut queue = TimerQueue::default();
    queue.set(link(1), "once", 0, 10.0, false, start);
    queue.set(link(1), "again", 5, 4.0, true, start);
    assert_eq!(queue.wait_until_next(start), Some(Duration::from_secs(4)));
    assert!(queue.take_due(start + Duration::from_secs(3)).is_empty());
    let due = queue.take_due(start + Duration::from_secs(4));
    assert_eq!(due.iter().map(|timer| timer.script_vnum).collect::<Vec<_>>(), [5]);
    assert_eq!(queue.len(), 2, "the loop timer stays");
    assert_eq!(queue.take_due(start + Duration::from_secs(8)).len(), 1, "a cycle later it is due again");
    assert_eq!(queue.take_due(start + Duration::from_secs(10)).len(), 1, "and the one-time timer fires");
    assert_eq!(queue.len(), 1, "only the loop timer is left");
}

#[test]
fn setting_a_timer_of_the_same_name_replaces_it_and_players_do_not_share_names() {
    let start = Instant::now();
    let mut queue = TimerQueue::default();
    queue.set(link(1), "t", 0, 10.0, false, start);
    queue.set(link(2), "t", 0, 10.0, false, start);
    queue.set(link(1), "t", 0, 1.0, false, start);
    assert_eq!(queue.len(), 2);
    assert_eq!(queue.take_due(start + Duration::from_secs(1)).len(), 1);
    queue.clear_player(2);
    assert!(queue.is_empty());
}
