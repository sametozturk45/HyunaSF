//! The `os` library: time and date only (the original scripts never touch files or processes).

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::{Arguments, one};
use crate::error::LuaError;
use crate::interpreter::Lua;
use crate::value::*;

pub(super) fn open(lua: &Lua) {
    let library = lua.library_table("os");
    let register = |name: &str, function: Value| library.borrow_mut().set(Value::string(name), function);
    let started = Instant::now();

    register("time", lua.native_values("time", |_, arguments| {
        let args = Arguments::new("time", &arguments);
        if args.is_none_or_nil(0) {
            return one(Value::Number(now_seconds() as f64));
        }
        let table = args.table(0)?;
        let field = |name: &str, default: Option<i64>| -> Result<i64, LuaError> {
            match table.borrow().get_str(name).to_number() {
                Some(number) => Ok(number as i64),
                None => default.ok_or_else(|| LuaError::runtime(format!("field '{name}' missing in date table"))),
            }
        };
        let days = days_from_civil(field("year", None)?, field("month", None)?, field("day", None)?);
        one(Value::Number((days * 86_400 + field("hour", Some(12))? * 3600 + field("min", Some(0))? * 60 + field("sec", Some(0))?) as f64))
    }));
    register("clock", lua.native_values("clock", move |_, _| one(Value::Number(started.elapsed().as_secs_f64()))));
    register("difftime", lua.native_values("difftime", |_, arguments| {
        let args = Arguments::new("difftime", &arguments);
        one(Value::Number(args.number(0)? - args.optional_number(1, 0.0)?))
    }));
    register("date", lua.native_values("date", |_, arguments| {
        let args = Arguments::new("date", &arguments);
        let format = if args.is_none_or_nil(0) { b"%c".to_vec().into() } else { args.string(0)? };
        let time = args.optional_integer(1, now_seconds())?;
        // The server runs in UTC; a leading '!' only repeats that.
        let format = format.strip_prefix(b"!").unwrap_or(&format);
        let date = CivilTime::from_seconds(time);
        if format.starts_with(b"*t") {
            let table = Value::new_table();
            if let Value::Table(fields) = &table {
                let mut fields = fields.borrow_mut();
                for (name, value) in [("year", date.year), ("month", date.month), ("day", date.day), ("hour", date.hour), ("min", date.minute), ("sec", date.second), ("wday", date.weekday + 1), ("yday", date.year_day)] {
                    fields.set(Value::string(name), Value::Number(value as f64));
                }
                fields.set(Value::string("isdst"), Value::Bool(false));
            }
            return one(table);
        }
        one(Value::string(date.format(format)))
    }));
    register("getenv", lua.native_values("getenv", |_, _| one(Value::Nil)));
}

fn now_seconds() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

struct CivilTime {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    /// 0 = Sunday.
    weekday: i64,
    /// 1 based.
    year_day: i64,
}

impl CivilTime {
    fn from_seconds(seconds: i64) -> CivilTime {
        let days = seconds.div_euclid(86_400);
        let second_of_day = seconds.rem_euclid(86_400);
        // Civil date from day count (Howard Hinnant's algorithm).
        let shifted = days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_index = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month_index + 2) / 5 + 1;
        let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        CivilTime {
            year,
            month,
            day,
            hour: second_of_day / 3600,
            minute: second_of_day % 3600 / 60,
            second: second_of_day % 60,
            weekday: (days + 4).rem_euclid(7),
            year_day: days - days_from_civil(year, 1, 1) + 1,
        }
    }

    /// A `strftime` subset.
    fn format(&self, format: &[u8]) -> Vec<u8> {
        const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let mut output = Vec::new();
        let mut index = 0;
        while index < format.len() {
            if format[index] != b'%' || index + 1 >= format.len() {
                output.push(format[index]);
                index += 1;
                continue;
            }
            index += 1;
            let text = match format[index] {
                b'Y' => format!("{}", self.year),
                b'y' => format!("{:02}", self.year % 100),
                b'm' => format!("{:02}", self.month),
                b'd' => format!("{:02}", self.day),
                b'H' => format!("{:02}", self.hour),
                b'M' => format!("{:02}", self.minute),
                b'S' => format!("{:02}", self.second),
                b'j' => format!("{:03}", self.year_day),
                b'A' => DAYS[self.weekday as usize].to_string(),
                b'a' => DAYS[self.weekday as usize][..3].to_string(),
                b'B' => MONTHS[self.month as usize - 1].to_string(),
                b'b' => MONTHS[self.month as usize - 1][..3].to_string(),
                b'w' => self.weekday.to_string(),
                b'p' => if self.hour < 12 { "AM" } else { "PM" }.to_string(),
                b'x' => format!("{:02}/{:02}/{:02}", self.month, self.day, self.year % 100),
                b'X' => format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second),
                b'c' => format!("{} {} {:2} {:02}:{:02}:{:02} {}", &DAYS[self.weekday as usize][..3], &MONTHS[self.month as usize - 1][..3], self.day, self.hour, self.minute, self.second, self.year),
                b'%' => "%".to_string(),
                other => format!("%{}", other as char),
            };
            output.extend_from_slice(text.as_bytes());
            index += 1;
        }
        output
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/lua/stdlib/os.rs"]
mod tests;
