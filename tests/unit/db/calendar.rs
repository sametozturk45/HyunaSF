//! Unit tests of `src/db/src/calendar.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn unix_times_become_calendar_fields() {
    let time = civil_time(951_827_696);
    assert_eq!((time.year, time.month, time.day, time.hour, time.minute, time.second), (2000, 1, 29, 12, 34, 56));
    assert_eq!(civil_time(0).month, 0);
    assert_eq!(format_unix_time(0), "1970-01-01 00:00:00");
    assert_eq!(format_unix_time(1_800_000_000), "2027-01-15 08:00:00");
}
