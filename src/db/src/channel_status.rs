//! Per-port channel status reported by the cores (original `m_mChannelStatus`), served to clients
//! through `GD_REQUEST_CHANNELSTATUS`.

use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Default)]
pub struct ChannelStatusRegistry {
    statuses: Mutex<BTreeMap<u16, u8>>,
}

impl ChannelStatusRegistry {
    pub fn update(&self, port: u16, status: u8) {
        self.statuses.lock().expect("channel status poisoned").insert(port, status);
    }

    /// All `(port, status)` pairs in ascending port order (original `std::map` order).
    pub fn snapshot(&self) -> Vec<(u16, u8)> {
        self.statuses.lock().expect("channel status poisoned").iter().map(|(port, status)| (*port, *status)).collect()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/channel_status.rs"]
mod tests;
