//! Event calendar (`event_table`, original event manager): the events of the current month grouped by day,
//! their on/off status and the packets that tell the cores about them.

use std::collections::BTreeMap;

use bytes::{BufMut, Bytes, BytesMut};
use hyunasf_protocol::generated::constants::{EMPIRE_WAR_EVENT, EVENT_MANAGER_EVENT_STATUS, EVENT_MANAGER_LOAD, NPC_SEARCH_EVENT};
use hyunasf_protocol::generated::tables::Event;
use hyunasf_protocol::wire::{FixedCString, WireCodec};

use crate::calendar::{civil_time, format_unix_time};

/// Text shown for an unset time.
const UNSET_TIME_TEXT: &str = "1970-01-01 00:00:00";

/// Events whose end is decided while they run (the status starts off and the cores switch them).
fn has_dynamic_end(event_index: u8) -> bool {
    matches!(u32::from(event_index), EMPIRE_WAR_EVENT | NPC_SEARCH_EVENT)
}

fn time_text(unix_time: i32) -> FixedCString<25> {
    FixedCString::from_text(&if unix_time <= 0 { UNSET_TIME_TEXT.to_string() } else { format_unix_time(i64::from(unix_time)) })
}

fn set_time_texts(event: &mut Event) {
    event.start_time_text = time_text(event.start_time);
    event.end_time_text = time_text(event.end_time);
}

#[derive(Default)]
pub struct EventCalendar {
    /// Day of the month -> events of that day, ordered by start time.
    days: BTreeMap<u8, Vec<Event>>,
}

impl EventCalendar {
    /// Builds the calendar from table rows (original `InitializeEventManager`).
    ///
    /// An event is kept when its start or end falls into the current month (months are compared without the
    /// year, like the original); events that ended in an earlier month are dropped. It is filed under its start
    /// day, or under its end day when it started in an earlier month.
    pub fn build(rows: Vec<Event>, now: i64) -> Self {
        let current = civil_time(now);
        let mut calendar = Self::default();
        for mut event in rows {
            let end = civil_time(i64::from(event.end_time));
            if end.month < current.month && event.end_time != 0 {
                continue;
            }
            event.status = if has_dynamic_end(event.event_idx) { false } else { i64::from(event.start_time) <= now && now <= i64::from(event.end_time) };
            let start = civil_time(i64::from(event.start_time));
            if start.month != current.month && end.month != current.month {
                continue;
            }
            set_time_texts(&mut event);
            let filed_under_start = start.month >= current.month;
            let day = u8::try_from(if filed_under_start { start.day } else { end.day }).unwrap_or(1);
            let events = calendar.days.entry(day).or_default();
            events.push(event);
            events.sort_by_key(|event| event.start_time); // stable
        }
        calendar
    }

    /// Is `now` the first second of a month? (The calendar is rebuilt then.)
    pub fn is_month_rollover(now: i64) -> bool {
        let time = civil_time(now);
        time.day == 1 && time.hour == 0 && time.minute == 0 && time.second == 0
    }

    /// Ends the first event with this id right now. `false` when there is none.
    pub fn end_now(&mut self, id: u32, now: i64) -> bool {
        let Some(event) = self.days.values_mut().flatten().find(|event| event.id == id) else { return false };
        event.end_time = i32::try_from(now).unwrap_or(i32::MAX);
        set_time_texts(event);
        true
    }

    /// One second of the clock: events start and end exactly at their second (original `UpdateEventManager`).
    /// Returns the events whose status changed.
    pub fn tick(&mut self, now: i64) -> Vec<Event> {
        let mut changed = Vec::new();
        for event in self.days.values_mut().flatten() {
            let mut status_changed = false;
            if i64::from(event.start_time) == now && !event.status {
                event.status = true;
                status_changed = true;
            }
            if i64::from(event.end_time) == now && event.end_time != 0 && event.status {
                event.status = false;
                status_changed = true;
            }
            if status_changed {
                changed.push(event.clone());
            }
        }
        changed
    }

    /// Payload of the full calendar: sub index, number of days, "an operator asked for this" flag, then per day
    /// its number and events. Counts are single bytes (a day with more than 255 events shows `count mod 256`).
    pub fn encode_load(&self, requested_by_operator: bool) -> Bytes {
        let mut payload = BytesMut::new();
        payload.put_u8(EVENT_MANAGER_LOAD as u8);
        payload.put_u8(self.days.len() as u8);
        payload.put_u8(u8::from(requested_by_operator));
        for (day, events) in &self.days {
            payload.put_u8(*day);
            let shown = events.len() as u8;
            payload.put_u8(shown);
            for event in events.iter().take(usize::from(shown)) {
                event.encode(&mut payload);
            }
        }
        payload.freeze()
    }

    /// Payload telling that one event switched on or off.
    pub fn encode_status(event: &Event) -> Bytes {
        let mut payload = BytesMut::new();
        payload.put_u8(EVENT_MANAGER_EVENT_STATUS as u8);
        payload.put_u32_le(event.id);
        payload.put_u8(u8::from(event.status));
        payload.put_i32_le(event.end_time);
        event.end_time_text.encode(&mut payload);
        payload.freeze()
    }

    /// All events, day by day (for tests and diagnostics).
    pub fn events(&self) -> Vec<&Event> {
        self.days.values().flatten().collect()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/event_manager.rs"]
mod tests;
