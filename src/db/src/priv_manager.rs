//! Time limited bonuses ("privs") for empires, guilds and single characters (original `CPrivManager`).
//!
//! This is a pure state machine: every call takes the current time and returns the changes that must be
//! announced to the cores, so the rules are testable without peers or a clock.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use hyunasf_protocol::generated::constants::{EMPIRE_MAX_NUM, MAX_PRIV_NUM};

const PRIV_TYPES: usize = MAX_PRIV_NUM as usize;
const EMPIRES: usize = EMPIRE_MAX_NUM as usize;

/// Duration of a character priv with a positive value (original `CHARACTER_GOOD_PRIV_DURATION`).
pub const CHARACTER_GOOD_PRIV_SECONDS: i64 = 2 * 60 * 60;
/// Duration of a character priv with a negative value (original `CHARACTER_BAD_PRIV_DURATION`).
pub const CHARACTER_BAD_PRIV_SECONDS: i64 = 60 * 60;

/// A change the cores must be told about (`DG_CHANGE_*_PRIV`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivChange {
    Guild { guild_id: u32, kind: u8, value: i32, end_time: i64 },
    Empire { empire: u8, kind: u8, value: i32, end_time: i64 },
    Character { player_id: u32, kind: u8, value: i32 },
}

/// Identity of one granted priv, so a later grant can tell "the same grant" from "a newer one".
type GrantId = u64;

#[derive(Debug, Clone, Copy)]
struct Grant {
    id: GrantId,
    value: i32,
    end_time: i64,
}

/// Queue entries: (end time, grant id) ordered by time, earliest first.
type ExpiryQueue<T> = BinaryHeap<Reverse<(i64, GrantId, T)>>;

#[derive(Default)]
pub struct PrivManager {
    next_grant_id: GrantId,
    guilds: [BTreeMap<u32, Grant>; PRIV_TYPES],
    empires: [[Option<Grant>; EMPIRES]; PRIV_TYPES],
    characters: [BTreeMap<u32, Grant>; PRIV_TYPES],
    guild_expiry: ExpiryQueue<(u8, u32)>,
    empire_expiry: ExpiryQueue<(u8, u8)>,
    character_expiry: ExpiryQueue<(u8, u32)>,
}

impl PrivManager {
    fn grant(&mut self, value: i32, end_time: i64) -> Grant {
        self.next_grant_id += 1;
        Grant { id: self.next_grant_id, value, end_time }
    }

    /// Original `AddGuildPriv`. A new grant always replaces the previous one of the same guild and type.
    pub fn add_guild(&mut self, guild_id: u32, kind: u8, value: i32, duration_seconds: i64, now: i64) -> Option<PrivChange> {
        if usize::from(kind) >= PRIV_TYPES {
            return None;
        }
        let end_time = now + duration_seconds;
        let grant = self.grant(value, end_time);
        self.guild_expiry.push(Reverse((end_time, grant.id, (kind, guild_id))));
        self.guilds[usize::from(kind)].insert(guild_id, grant);
        Some(PrivChange::Guild { guild_id, kind, value, end_time })
    }

    /// Original `AddEmpirePriv`: negative durations count as 0; the old grant is superseded.
    pub fn add_empire(&mut self, empire: u8, kind: u8, value: i32, duration_seconds: i64, now: i64) -> Option<PrivChange> {
        // The original indexed its table with the raw empire number (out of range = memory corruption).
        if usize::from(kind) >= PRIV_TYPES || usize::from(empire) >= EMPIRES {
            return None;
        }
        let end_time = now + duration_seconds.max(0);
        let grant = self.grant(value, end_time);
        self.empire_expiry.push(Reverse((end_time, grant.id, (kind, empire))));
        self.empires[usize::from(kind)][usize::from(empire)] = Some(grant);
        Some(PrivChange::Empire { empire, kind, value, end_time })
    }

    /// Original `AddCharPriv`: ignored while the character already has one of this type, and for value 0.
    pub fn add_character(&mut self, player_id: u32, kind: u8, value: i32, now: i64) -> Option<PrivChange> {
        if usize::from(kind) >= PRIV_TYPES || self.characters[usize::from(kind)].contains_key(&player_id) || value == 0 {
            return None;
        }
        let duration = if value > 0 { CHARACTER_GOOD_PRIV_SECONDS } else { CHARACTER_BAD_PRIV_SECONDS };
        let grant = self.grant(value, now + duration);
        self.character_expiry.push(Reverse((now + duration, grant.id, (kind, player_id))));
        self.characters[usize::from(kind)].insert(player_id, grant);
        Some(PrivChange::Character { player_id, kind, value })
    }

    /// Original `Update`: removes everything that ended and reports it as a change to value 0.
    pub fn expire(&mut self, now: i64) -> Vec<PrivChange> {
        let mut changes = Vec::new();

        while let Some(Reverse((_, grant_id, (kind, guild_id)))) = self.guild_expiry.peek().copied().filter(|Reverse((end, ..))| *end <= now) {
            self.guild_expiry.pop();
            let slot = &mut self.guilds[usize::from(kind)];
            // A grant with value 0 is never announced or removed (original quirk); superseded grants expire silently.
            if let Some(current) = slot.get(&guild_id).copied()
                && current.id == grant_id
                && current.value != 0
            {
                slot.remove(&guild_id);
                changes.push(PrivChange::Guild { guild_id, kind, value: 0, end_time: 0 });
            }
        }

        while let Some(Reverse((_, grant_id, (kind, empire)))) = self.empire_expiry.peek().copied().filter(|Reverse((end, ..))| *end <= now) {
            self.empire_expiry.pop();
            let slot = &mut self.empires[usize::from(kind)][usize::from(empire)];
            if let Some(current) = *slot
                && current.id == grant_id
                && current.value != 0
            {
                *slot = None;
                changes.push(PrivChange::Empire { empire, kind, value: 0, end_time: 0 });
            }
        }

        while let Some(Reverse((_, grant_id, (kind, player_id)))) = self.character_expiry.peek().copied().filter(|Reverse((end, ..))| *end <= now) {
            self.character_expiry.pop();
            let slot = &mut self.characters[usize::from(kind)];
            if slot.get(&player_id).is_some_and(|current| current.id == grant_id) {
                slot.remove(&player_id);
                changes.push(PrivChange::Character { player_id, kind, value: 0 });
            }
        }
        changes
    }

    /// Original `SendPrivOnSetup`: everything currently active (type 0 is not a real priv type).
    pub fn active(&self) -> Vec<PrivChange> {
        let mut changes = Vec::new();
        for kind in 1..PRIV_TYPES {
            for (empire, grant) in self.empires[kind].iter().enumerate() {
                if let Some(grant) = grant {
                    changes.push(PrivChange::Empire { empire: empire as u8, kind: kind as u8, value: grant.value, end_time: grant.end_time });
                }
            }
            for (guild_id, grant) in &self.guilds[kind] {
                changes.push(PrivChange::Guild { guild_id: *guild_id, kind: kind as u8, value: grant.value, end_time: grant.end_time });
            }
            for (player_id, grant) in &self.characters[kind] {
                changes.push(PrivChange::Character { player_id: *player_id, kind: kind as u8, value: grant.value });
            }
        }
        changes
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/priv_manager.rs"]
mod tests;
