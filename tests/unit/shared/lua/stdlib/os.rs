//! Unit tests of `src/shared/lua/src/stdlib/os.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn dates_convert_both_ways() {
    let seconds = 1_700_000_000; // 2023-11-14 22:13:20 UTC, a Tuesday
    let date = CivilTime::from_seconds(seconds);
    assert_eq!((date.year, date.month, date.day, date.hour, date.minute, date.second, date.weekday), (2023, 11, 14, 22, 13, 20, 2));
    assert_eq!(days_from_civil(2023, 11, 14) * 86_400 + 22 * 3600 + 13 * 60 + 20, seconds);
    assert_eq!(date.format(b"%Y-%m-%d %H:%M:%S %A"), b"2023-11-14 22:13:20 Tuesday");
}
