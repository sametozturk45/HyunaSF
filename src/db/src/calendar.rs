//! Calendar arithmetic on unix times (UTC). The original used the server's local time zone (`localtime`);
//! the containers run in UTC, so UTC is the faithful equivalent here.

/// A unix time broken into calendar fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CivilTime {
    pub year: i64,
    /// 0 = January ... 11 = December (like `tm_mon`).
    pub month: u32,
    /// 1..=31 (like `tm_mday`).
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// Breaks a unix time into UTC calendar fields.
pub fn civil_time(seconds: i64) -> CivilTime {
    let days = seconds.div_euclid(86_400);
    let time_of_day = seconds.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let calendar_month = if month_part < 10 { month_part + 3 } else { month_part - 9 };
    CivilTime {
        year: year_of_era + era * 400 + i64::from(calendar_month <= 2),
        month: (calendar_month - 1) as u32,
        day: day as u32,
        hour: (time_of_day / 3600) as u32,
        minute: (time_of_day % 3600 / 60) as u32,
        second: (time_of_day % 60) as u32,
    }
}

/// `YYYY-MM-DD HH:MM:SS`.
pub fn format_unix_time(seconds: i64) -> String {
    let time = civil_time(seconds);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", time.year, time.month + 1, time.day, time.hour, time.minute, time.second)
}

#[cfg(test)]
#[path = "../../../tests/unit/db/calendar.rs"]
mod tests;
