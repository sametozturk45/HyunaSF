//! Per-account cooldown between character creations (original `s_createTimeByAccountID`, 30 seconds).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use tokio::time::Instant;

/// Minimum time between two successful character creations of one account.
pub const CREATE_COOLDOWN: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct CreateThrottle {
    last_created: Mutex<HashMap<u32, Instant>>,
}

impl CreateThrottle {
    /// True while the account created a character less than [`CREATE_COOLDOWN`] ago.
    pub fn is_cooling_down(&self, account_id: u32) -> bool {
        let map = self.last_created.lock().expect("create throttle poisoned");
        map.get(&account_id).is_some_and(|at| at.elapsed() < CREATE_COOLDOWN)
    }

    /// Records a successful creation.
    pub fn record(&self, account_id: u32) {
        self.last_created.lock().expect("create throttle poisoned").insert(account_id, Instant::now());
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/create_throttle.rs"]
mod tests;
