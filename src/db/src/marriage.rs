//! Marriages and weddings (original `marriage::CManager`).
//!
//! A marriage links two characters; it starts as an engagement (`is_married == 0`) and becomes a marriage
//! after a wedding. Weddings are short events on one map: announced ready, started five seconds later and
//! ended after an hour (or earlier by the cores). An engagement whose wedding ended without the couple
//! getting married is dissolved.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use thiserror::Error;

/// Seconds between a wedding being ready and its start.
pub const WEDDING_START_DELAY_SECONDS: u32 = 5;
/// Length of a wedding before it is ended automatically.
pub const WEDDING_LENGTH_SECONDS: u32 = 60 * 60;

/// One couple.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marriage {
    /// The lower player id.
    pub pid1: u32,
    /// The higher player id.
    pub pid2: u32,
    pub love_point: i32,
    pub time: u32,
    /// 0 = engaged, 1 = married.
    pub is_married: u8,
    /// Names belong to `pid1` and `pid2` respectively.
    pub name1: String,
    pub name2: String,
}

impl Marriage {
    /// The partner of `player`, if `player` is part of the couple.
    pub fn other(&self, player: u32) -> Option<u32> {
        if self.pid1 == player {
            Some(self.pid2)
        } else if self.pid2 == player {
            Some(self.pid1)
        } else {
            None
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum MarriageError {
    #[error("cannot marry an already married character: {pid1} - {pid2}")]
    AlreadyMarried { pid1: u32, pid2: u32 },
    #[error("not under marriage: {pid1} {pid2}")]
    NotUnderMarriage { pid1: u32, pid2: u32 },
}

/// Both ids in ascending order.
pub fn aligned(first: u32, second: u32) -> (u32, u32) {
    if first > second { (second, first) } else { (first, second) }
}

#[derive(Default)]
pub struct MarriageBook {
    /// Couples by (lower id, higher id).
    couples: BTreeMap<(u32, u32), Marriage>,
}

impl MarriageBook {
    /// Replaces the book with rows read at boot.
    pub fn load(&mut self, marriages: Vec<Marriage>) {
        self.couples = marriages.into_iter().map(|marriage| ((marriage.pid1, marriage.pid2), marriage)).collect();
    }

    /// The marriage `player` is part of.
    pub fn get(&self, player: u32) -> Option<&Marriage> {
        self.couples.values().find(|marriage| marriage.pid1 == player || marriage.pid2 == player)
    }

    /// Checks a new couple: neither may be in a marriage or engagement already.
    pub fn check_add(&self, pid1: u32, pid2: u32) -> Result<(), MarriageError> {
        if self.get(pid1).is_some() || self.get(pid2).is_some() { Err(MarriageError::AlreadyMarried { pid1, pid2 }) } else { Ok(()) }
    }

    /// Stores a new engagement. Names follow their player: when the ids had to be swapped into ascending order
    /// the names swap with them (the original kept them in request order, so before the next restart a marriage
    /// could show the names under the wrong players).
    pub fn add(&mut self, pid1: u32, pid2: u32, name1: &str, name2: &str, now: u32) -> Marriage {
        let (low, high, low_name, high_name) = if pid1 > pid2 { (pid2, pid1, name2, name1) } else { (pid1, pid2, name1, name2) };
        let marriage = Marriage { pid1: low, pid2: high, love_point: 0, time: now, is_married: 0, name1: low_name.to_string(), name2: high_name.to_string() };
        self.couples.insert((low, high), marriage.clone());
        marriage
    }

    /// The couple `pid1` and `pid2` form, or an error when they are not together.
    pub fn check_couple(&self, pid1: u32, pid2: u32) -> Result<&Marriage, MarriageError> {
        self.get(pid1).filter(|marriage| marriage.other(pid1) == Some(pid2)).ok_or(MarriageError::NotUnderMarriage { pid1, pid2 })
    }

    /// Would an update change anything? (The original ignored updates that changed no SQL row.)
    pub fn update_changes(&self, pid1: u32, pid2: u32, love_point: i32, is_married: u8) -> Result<bool, MarriageError> {
        let marriage = self.check_couple(pid1, pid2)?;
        Ok(marriage.love_point != love_point || marriage.is_married != is_married)
    }

    /// Applies an update; returns the couple afterwards.
    pub fn update(&mut self, pid1: u32, pid2: u32, love_point: i32, is_married: u8) -> Option<Marriage> {
        let marriage = self.couples.get_mut(&aligned(pid1, pid2))?;
        marriage.love_point = love_point;
        marriage.is_married = is_married;
        Some(marriage.clone())
    }

    pub fn remove(&mut self, pid1: u32, pid2: u32) -> Option<Marriage> {
        self.couples.remove(&aligned(pid1, pid2))
    }

    /// Every couple in id order.
    pub fn all(&self) -> Vec<Marriage> {
        self.couples.values().cloned().collect()
    }
}

/// A wedding on a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wedding {
    /// Scheduled start time (unix seconds).
    pub time: u32,
    pub map_index: u32,
    pub pid1: u32,
    pub pid2: u32,
}

#[derive(Default)]
pub struct WeddingBoard {
    start_queue: BinaryHeap<Reverse<(u32, u64)>>,
    end_queue: BinaryHeap<Reverse<(u32, u64)>>,
    pending: BTreeMap<u64, Wedding>,
    next_id: u64,
    /// Running weddings by the couple's ids in the order the cores gave them.
    running: BTreeMap<(u32, u32), Wedding>,
}

impl WeddingBoard {
    fn schedule(queue: &mut BinaryHeap<Reverse<(u32, u64)>>, pending: &mut BTreeMap<u64, Wedding>, next_id: &mut u64, time: u32, wedding: Wedding) {
        let id = *next_id;
        *next_id += 1;
        queue.push(Reverse((time, id)));
        pending.insert(id, wedding);
    }

    /// A wedding is ready: it starts [`WEDDING_START_DELAY_SECONDS`] from `now`.
    pub fn ready(&mut self, now: u32, map_index: u32, pid1: u32, pid2: u32) {
        let wedding = Wedding { time: now.wrapping_add(WEDDING_START_DELAY_SECONDS), map_index, pid1, pid2 };
        Self::schedule(&mut self.start_queue, &mut self.pending, &mut self.next_id, wedding.time, wedding);
    }

    /// Weddings that are due to start; each becomes running and gets its automatic end scheduled
    /// [`WEDDING_LENGTH_SECONDS`] after its scheduled start. A couple that already has a running wedding keeps it.
    pub fn take_due_starts(&mut self, now: u32) -> Vec<Wedding> {
        let mut started = Vec::new();
        while let Some(Reverse((time, id))) = self.start_queue.peek().copied() {
            if time > now {
                break;
            }
            self.start_queue.pop();
            let Some(wedding) = self.pending.remove(&id) else { continue };
            let end_time = wedding.time.wrapping_add(WEDDING_LENGTH_SECONDS);
            Self::schedule(&mut self.end_queue, &mut self.pending, &mut self.next_id, end_time, wedding);
            self.running.entry((wedding.pid1, wedding.pid2)).or_insert(wedding);
            started.push(wedding);
        }
        started
    }

    /// Running weddings whose time is up; they are removed. (An end scheduled for a wedding the cores ended
    /// earlier finds nothing and is skipped.)
    pub fn take_due_ends(&mut self, now: u32) -> Vec<Wedding> {
        let mut ended = Vec::new();
        while let Some(Reverse((time, id))) = self.end_queue.peek().copied() {
            if time > now {
                break;
            }
            self.end_queue.pop();
            let Some(wedding) = self.pending.remove(&id) else { continue };
            if let Some(running) = self.running.remove(&(wedding.pid1, wedding.pid2)) {
                ended.push(running);
            }
        }
        ended
    }

    /// A core ends a running wedding.
    pub fn end_running(&mut self, pid1: u32, pid2: u32) -> Option<Wedding> {
        self.running.remove(&(pid1, pid2))
    }

    pub fn running(&self) -> Vec<Wedding> {
        self.running.values().copied().collect()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/marriage.rs"]
mod tests;
