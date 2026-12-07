//! The lines that tell how long an item still lasts.

use hyunasf_protocol::generated::constants::{ITEM_SOCKET_UNIQUE_REMAIN_TIME, LIMIT_REAL_TIME, LIMIT_REAL_TIME_START_FIRST_USE, LIMIT_TIMER_BASED_ON_WEAR};

use super::values::REAL_TIME_VALUE_INDEX;
use super::{TooltipWriter, line_class};

const SECONDS_PER_MINUTE: i64 = 60;
const MINUTES_PER_HOUR: i64 = 60;
const HOURS_PER_DAY: i64 = 24;
/// The value that says "real time" in [`REAL_TIME_VALUE_INDEX`].
const COUNTS_REAL_TIME: i64 = 1;

impl TooltipWriter<'_> {
    /// `localeInfo.SecondToDHM`: days, hours and minutes, each left out when it is zero (`1g 2sa. 5dk.`); less
    /// than a minute is `0dk.`.
    pub(super) fn duration_text(&self, seconds: i64) -> String {
        let (day_unit, hour_unit, minute_unit) = (self.text("DAY", &[]), self.text("HOUR", &[]), self.text("MINUTE", &[]));
        if seconds < SECONDS_PER_MINUTE {
            return format!("0{minute_unit}");
        }
        let minutes = seconds / SECONDS_PER_MINUTE;
        let (days, hours, minutes) = (minutes / MINUTES_PER_HOUR / HOURS_PER_DAY, minutes / MINUTES_PER_HOUR % HOURS_PER_DAY, minutes % MINUTES_PER_HOUR);
        let mut text = String::new();
        if days > 0 {
            text.push_str(&format!("{days}{day_unit} "));
        }
        if hours > 0 {
            text.push_str(&format!("{hours}{hour_unit} "));
        }
        if minutes > 0 {
            text.push_str(&format!("{minutes}{minute_unit}"));
        }
        text
    }

    /// How long a potion works: `Süre: 5Min. 30Sn.`.
    pub(super) fn potion_duration_text(&self, seconds: i64) -> String {
        let (minutes, seconds) = (seconds / SECONDS_PER_MINUTE, seconds % SECONDS_PER_MINUTE);
        let mut text = self.text("TOOLTIP_POTION_TIME", &[]);
        if minutes > 0 {
            text.push_str(&format!("{minutes}{}", self.text("TOOLTIP_POTION_MIN", &[])));
        }
        if seconds > 0 {
            text.push_str(&format!(" {seconds}{}", self.text("TOOLTIP_POTION_SEC", &[])));
        }
        text
    }

    fn remaining_time_line(&mut self, seconds: i64, class: &'static str) {
        self.gap();
        let text = format!("{} : {}", self.text("LEFT_TIME", &[]), self.duration_text(seconds));
        self.line(text, class);
    }

    /// `AppendMallItemLastTime`: the time left until `end_seconds` (a moment, in seconds since 1970). A moment
    /// that has passed is shown as if it were a duration, as the old client does.
    fn time_until(&mut self, end_seconds: i64) {
        if end_seconds > 0 {
            let now_seconds = self.viewer.now_seconds;
            self.remaining_time_line(if end_seconds >= now_seconds { end_seconds - now_seconds } else { end_seconds }, line_class::NORMAL);
        }
    }

    /// `AppendLastTimeInformation`: for an item that lasts until a moment in real time (its first socket), the
    /// time left. Says whether the item is such an item.
    pub(super) fn remaining_real_time(&mut self) -> bool {
        let counts_real_time = self.entry.details.limits.iter().any(|limit| u32::from(limit.kind) == LIMIT_REAL_TIME);
        if counts_real_time {
            self.time_until(self.socket(0));
        }
        counts_real_time
    }

    /// The time in the last socket of an item that has no real time limit of its own, when the item counts real
    /// time by its value.
    pub(super) fn remaining_time_of_special_item(&mut self) {
        if !self.remaining_real_time() && self.value(REAL_TIME_VALUE_INDEX) == COUNTS_REAL_TIME {
            self.time_until(self.socket(ITEM_SOCKET_UNIQUE_REMAIN_TIME as usize));
        }
    }

    /// Like [`Self::remaining_time_of_special_item`]; a unique item that does not count real time holds the
    /// minutes it still works (`AppendUniqueItemLastTime`).
    pub(super) fn remaining_time_of_unique_item(&mut self) {
        if self.remaining_real_time() {
            return;
        }
        let rest = self.socket(ITEM_SOCKET_UNIQUE_REMAIN_TIME as usize);
        if self.value(REAL_TIME_VALUE_INDEX) == COUNTS_REAL_TIME {
            self.time_until(rest);
        } else if rest > 0 {
            self.remaining_time_line(rest * SECONDS_PER_MINUTE, line_class::NORMAL);
        }
    }

    /// The limits that are times, shown under everything else: an item whose time starts with its first use
    /// (`AppendRealTimeStartFirstUseLastTime`) and one whose time runs while it is worn
    /// (`AppendTimerBasedOnWearLastTime`).
    pub(super) fn time_limits(&mut self) {
        let now_seconds = self.viewer.now_seconds;
        for limit in self.entry.details.limits {
            match u32::from(limit.kind) {
                LIMIT_REAL_TIME_START_FIRST_USE => {
                    let (mut end_seconds, use_count) = (self.socket(0), self.socket(1));
                    if use_count == 0 {
                        // Not used yet: the whole time of the limit is still ahead.
                        if end_seconds == 0 {
                            end_seconds = i64::from(limit.value);
                        }
                        end_seconds += now_seconds;
                    }
                    self.time_until(end_seconds);
                }
                LIMIT_TIMER_BASED_ON_WEAR => match self.socket(0) {
                    0 => {
                        self.gap();
                        let text = self.text("CANNOT_USE", &[]);
                        self.line(text, line_class::DISABLED);
                    }
                    rest_seconds => self.time_until(now_seconds + rest_seconds),
                },
                _ => {}
            }
        }
    }
}
