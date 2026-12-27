//! The two time formats the management tools meet: the RFC 3339 stamps of the services' log lines and of `docker
//! inspect` (always UTC), and how long ago something was, for people.

/// Days between 1970-01-01 and the given civil date (Howard Hinnant's `days_from_civil`).
fn days_since_epoch(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468
}

/// Unix seconds of `2026-12-24T16:55:19.358Z`; fractions are dropped. `None` for anything else, other offsets included.
pub fn parse_utc_timestamp(text: &str) -> Option<i64> {
    let text = text.trim().strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let numbers = |text: &str, separator: char| -> Option<[i64; 3]> {
        let mut parts = text.split(separator).map(|part| part.parse::<i64>().ok());
        let numbers = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(numbers)
    };
    let [year, month, day] = numbers(date, '-')?;
    let [hour, minute, second] = numbers(time.split('.').next()?, ':')?;
    let valid = (1..=12).contains(&month) && (1..=31).contains(&day) && (0..24).contains(&hour) && (0..60).contains(&minute) && (0..=60).contains(&second);
    valid.then(|| days_since_epoch(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second)
}

/// Now, as unix seconds.
pub fn unix_now() -> i64 {
    // A clock before 1970 cannot be compared with anything; 0 makes every stamp look like the future, which the callers
    // treat as "just now", the careful side.
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// "az önce", "5 dakika önce", "3 gün önce".
pub fn age_text(seconds: i64) -> String {
    match seconds {
        ..60 => "az önce".to_string(),
        60..3600 => format!("{} dakika önce", seconds / 60),
        3600..86_400 => format!("{} saat önce", seconds / 3600),
        _ => format!("{} gün önce", seconds / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_stamps_become_unix_seconds() {
        assert_eq!(parse_utc_timestamp("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_utc_timestamp("2000-03-01T00:00:01.999Z"), Some(951_868_801));
        assert_eq!(parse_utc_timestamp("2026-12-24T16:55:19.358382Z"), Some(1_798_131_319));
        for wrong in ["", "2026-12-24", "2026-12-24T16:55:19", "2026-13-24T16:55:19Z", "2026-12-24T16:55Z"] {
            assert_eq!(parse_utc_timestamp(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn ages_are_readable() {
        assert_eq!(age_text(-5), "az önce");
        assert_eq!(age_text(125), "2 dakika önce");
        assert_eq!(age_text(7300), "2 saat önce");
        assert_eq!(age_text(200_000), "2 gün önce");
    }
}
