//! Unit tests of `src/db/src/event_manager.rs`; compiled into that module as its `tests` child.

use super::*;

/// 2024-03-10 12:00:00 UTC.
const NOW: i64 = 1_710_072_000;
const DAY: i64 = 86_400;

fn event(id: u32, kind: u32, start: i64, end: i64) -> Event {
    Event { id, event_idx: kind as u8, start_time: start as i32, end_time: end as i32, ..Event::default() }
}

#[test]
fn events_of_this_month_are_filed_by_day_and_old_ones_are_dropped() {
    let rows = vec![
        event(1, 1, NOW + 2 * DAY, NOW + 3 * DAY),   // Mar 12 -> Mar 13
        event(2, 1, NOW - 5 * DAY, NOW + 20 * DAY),  // Mar 5 -> Mar 30, running
        event(3, 1, NOW - 40 * DAY, NOW - 35 * DAY), // ended in an earlier month
        event(4, 1, NOW + 40 * DAY, NOW + 45 * DAY), // starts in a later month
        event(5, 1, NOW + 2 * DAY, 0),               // no end
    ];
    let calendar = EventCalendar::build(rows, NOW);
    let ids: Vec<u32> = calendar.events().iter().map(|event| event.id).collect();
    assert_eq!(ids, vec![2, 1, 5], "day 5, then day 12 (events 1 and 5 keep start order and insertion order)");
    let running = calendar.events()[0];
    assert!(running.status);
    assert_eq!(running.start_time_text.to_text_lossy(), "2024-03-05 12:00:00");
    assert_eq!(calendar.events()[2].end_time_text.to_text_lossy(), "1970-01-01 00:00:00");
}

#[test]
fn an_event_from_an_earlier_month_is_filed_under_its_end_day() {
    let calendar = EventCalendar::build(vec![event(9, 1, NOW - 20 * DAY, NOW + 5 * DAY)], NOW);
    assert_eq!(calendar.encode_load(false)[3], 15, "ends on March 15");
}

#[test]
fn dynamic_events_start_switched_off() {
    let calendar = EventCalendar::build(vec![event(1, EMPIRE_WAR_EVENT, NOW - DAY, NOW + DAY), event(2, 3, NOW - DAY, NOW + DAY)], NOW);
    assert_eq!(calendar.events().iter().map(|event| event.status).collect::<Vec<_>>(), vec![false, true]);
}

#[test]
fn events_switch_exactly_at_their_second() {
    let mut calendar = EventCalendar::build(vec![event(1, 3, NOW + 10, NOW + 20)], NOW);
    assert!(calendar.tick(NOW + 9).is_empty());
    let started = calendar.tick(NOW + 10);
    assert_eq!((started.len(), started[0].status), (1, true));
    assert!(calendar.tick(NOW + 11).is_empty());
    let ended = calendar.tick(NOW + 20);
    assert_eq!((ended.len(), ended[0].status), (1, false));
    assert!(calendar.tick(NOW + 21).is_empty());
}

#[test]
fn ending_an_event_now_makes_the_next_tick_switch_it_off() {
    let mut calendar = EventCalendar::build(vec![event(1, 3, NOW - DAY, NOW + DAY)], NOW);
    assert!(!calendar.end_now(99, NOW));
    assert!(calendar.end_now(1, NOW));
    let ended = calendar.tick(NOW);
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].end_time_text.to_text_lossy(), "2024-03-10 12:00:00");
    let status = EventCalendar::encode_status(&ended[0]);
    assert_eq!((status[0], &status[1..5], status[5]), (1, &1u32.to_le_bytes()[..], 0));
}

#[test]
fn the_calendar_is_rebuilt_in_the_first_second_of_a_month() {
    assert!(EventCalendar::is_month_rollover(1_709_251_200)); // 2024-03-01 00:00:00
    assert!(!EventCalendar::is_month_rollover(1_709_251_201));
    assert!(!EventCalendar::is_month_rollover(NOW));
}
