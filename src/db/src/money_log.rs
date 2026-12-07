//! Money log aggregation (original `CMoneyLog`): gold flows are summed per `(type, vnum)` and handed
//! to a game core once per hour, which writes them to the log database.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use hyunasf_protocol::generated::common_packets::MoneyLog;
use hyunasf_protocol::generated::constants::MONEY_LOG_TYPE_MAX_NUM;

/// Original `thecore_heart` hourly pulse.
pub const MONEY_LOG_FLUSH_INTERVAL: Duration = Duration::from_secs(3600);

#[derive(Default)]
pub struct MoneyLogAggregator {
    totals: Mutex<BTreeMap<(u8, u32), i64>>,
}

impl MoneyLogAggregator {
    /// Original `AddLog`. Types outside the known range are ignored (the original indexed past its array).
    pub fn add(&self, kind: u8, vnum: u32, gold: i64) {
        if u32::from(kind) >= MONEY_LOG_TYPE_MAX_NUM {
            return;
        }
        *self.totals.lock().expect("money log poisoned").entry((kind, vnum)).or_insert(0) += gold;
    }

    /// Takes the accumulated totals as packets, ordered by type then vnum, and resets the counters.
    pub fn drain(&self) -> Vec<MoneyLog> {
        let totals = std::mem::take(&mut *self.totals.lock().expect("money log poisoned"));
        // The wire field is 32 bit like the original `TPacketMoneyLog::gold` (a sum beyond it wraps there too).
        totals.into_iter().map(|((kind, vnum), gold)| MoneyLog { kind, vnum, gold: gold as i32 }).collect()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/money_log.rs"]
mod tests;
