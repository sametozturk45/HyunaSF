//! Timers of the quests (original `quest_create_timer_event`, `PC::AddTimer`): `timer(seconds)` and
//! `timer(name, seconds)` fire the `timer` event of the quest scripts once, `loop_timer(name, seconds)` fires it
//! again and again, `cleartimer(name)` stops one.
//!
//! The queue is plain data with the time passed in, so it is tested without waiting.

use std::time::{Duration, Instant};

use super::player_link::PlayerLink;

/// What a script asked for; collected while it runs and applied when its turn ends.
#[derive(Debug, Clone, PartialEq)]
pub enum TimerRequest {
    /// Start (or restart) a timer of the player. `script_name` empty: the scripts without a target.
    Set { name: String, seconds: f64, looping: bool },
    /// Stop the timer of that name.
    Clear { name: String },
}

struct Timer {
    player_id: u32,
    name: String,
    /// The number of the script folder whose `timer` scripts run (0: the scripts without a target).
    script_vnum: u32,
    due: Instant,
    /// Set for loop timers: the time between two firings.
    cycle: Option<Duration>,
    link: PlayerLink,
}

/// A timer that came due.
pub struct DueTimer {
    pub player_id: u32,
    pub name: String,
    /// A loop timer stays in the queue by itself.
    pub is_loop: bool,
    pub script_vnum: u32,
    pub link: PlayerLink,
}

#[derive(Default)]
pub struct TimerQueue {
    timers: Vec<Timer>,
}

impl TimerQueue {
    /// Starts a timer. A player has at most one timer of a name: the new one replaces the old one.
    pub fn set(&mut self, link: PlayerLink, name: &str, script_vnum: u32, seconds: f64, looping: bool, now: Instant) {
        self.clear(link.player_id(), name);
        let delay = Duration::from_secs_f64(seconds.max(0.0));
        self.timers.push(Timer { player_id: link.player_id(), name: name.to_string(), script_vnum, due: now + delay, cycle: looping.then_some(delay.max(Duration::from_millis(100))), link });
    }

    pub fn clear(&mut self, player_id: u32, name: &str) {
        self.timers.retain(|timer| !(timer.player_id == player_id && timer.name == name));
    }

    /// All timers of a player end (he left the game, or a quest was cleared).
    pub fn clear_player(&mut self, player_id: u32) {
        self.timers.retain(|timer| timer.player_id != player_id);
    }

    /// How long until the next timer is due (zero when one is); `None` without timers.
    pub fn wait_until_next(&self, now: Instant) -> Option<Duration> {
        self.timers.iter().map(|timer| timer.due.saturating_duration_since(now)).min()
    }

    /// The timers that are due. One-time timers are gone, loop timers are due again a cycle later.
    pub fn take_due(&mut self, now: Instant) -> Vec<DueTimer> {
        let mut due = Vec::new();
        self.timers.retain_mut(|timer| {
            if timer.due > now {
                return true;
            }
            due.push(DueTimer { player_id: timer.player_id, name: timer.name.clone(), is_loop: timer.cycle.is_some(), script_vnum: timer.script_vnum, link: timer.link.clone() });
            match timer.cycle {
                Some(cycle) => {
                    timer.due = now + cycle;
                    true
                }
                None => false,
            }
        });
        due
    }

    /// Original `passes_per_sec / 2 + 1`: a one-time timer that could not run now (the player is in a dialogue) comes
    /// back half a second later. Loop timers come back by themselves.
    pub fn retry_later(&mut self, due: &DueTimer, now: Instant) {
        if !due.is_loop {
            self.set(due.link.clone(), &due.name, due.script_vnum, 0.5, false, now);
        }
    }

    pub fn len(&self) -> usize {
        self.timers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.timers.is_empty()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/game/quest/timers.rs"]
mod tests;
