//! Item awards (`item_award` table): items the web shop or GMs queue for an account. They are put
//! into the account's safebox or mall the next time it is opened.
//!
//! This module holds the pure parts: the in-memory registry (original `ItemAwardManager`) and the
//! rules that turn an award row into the item that is inserted (the `Check*` functions of the
//! original `ENABLE_EXTEND_ITEM_AWARD` build).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Mutex, MutexGuard};

use hyunasf_protocol::generated::constants::{
    APPLY_NORMAL_HIT_DAMAGE_BONUS, APPLY_SKILL_DAMAGE_BONUS, ITEM_FLAG_STACKABLE, ITEM_MAX_COUNT, ITEM_SOCKET_UNIQUE_REMAIN_TIME, ITEM_UNIQUE,
    LIMIT_REAL_TIME, LIMIT_REAL_TIME_START_FIRST_USE, LIMIT_TIMER_BASED_ON_WEAR,
};
use hyunasf_protocol::generated::tables::{ItemTable, PlayerItemAttribute, SkillTable};

/// Attribute slots of an item (`ITEM_ATTRIBUTE_MAX_NUM`).
pub const ITEM_ATTRIBUTE_SLOTS: usize = 7;
/// Longest stored `why` text (`ITEM_AWARD_WHY_MAX_LEN`).
const WHY_MAX_LENGTH: usize = 50;
/// Longest command a `why` text can announce (original buffer of 20 bytes including the terminator).
const COMMAND_MAX_LENGTH: usize = 19;
/// Command of awards that show the gift icon in the game.
const GIFT_COMMAND: &str = "GIFT";
/// Seconds an unlimited real-time item gets when its limit value is 0 (one week).
const DEFAULT_REAL_TIME_SECONDS: u32 = 60 * 60 * 24 * 7;

/// Item vnums whose award sockets are special.
const SKILL_BOOK_VNUMS: [u32; 2] = [50300, 70037];
/// Items whose socket 2 defaults to `value0` of the proto (time based items).
const TIMED_SOCKET_VNUMS: [u32; 14] = [72723, 72724, 72725, 72726, 72727, 72728, 72729, 72730, 76004, 76005, 76021, 76022, 79012, 79013];

/// One row of `item_award`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemAward {
    pub id: u32,
    /// Normalised login (trimmed, lower-case).
    pub login: String,
    pub vnum: u32,
    pub count: u32,
    pub sockets: [u32; 3],
    /// Free text; a leading `[COMMAND]` is interpreted (see [`command_of`]).
    pub why: String,
    pub taken: bool,
    /// Delivered into the mall instead of the safebox.
    pub mall: bool,
    pub attributes: [(u8, i16); ITEM_ATTRIBUTE_SLOTS],
}

impl ItemAward {
    /// Limits `why` like the fixed-size original buffer.
    pub fn with_why(mut self, why: &str) -> Self {
        self.why = truncate_to_bytes(why, WHY_MAX_LENGTH);
        self
    }
}

fn truncate_to_bytes(text: &str, limit: usize) -> String {
    let mut cut = text.len().min(limit);
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    text[..cut].to_string()
}

/// Original `GetCommand`: the text between a leading `[` and the next `]` (empty without a leading `[`).
pub fn command_of(why: &str) -> String {
    let Some(rest) = why.strip_prefix('[') else { return String::new() };
    let command = rest.split(']').next().unwrap_or_default();
    truncate_to_bytes(command, COMMAND_MAX_LENGTH)
}

/// A gift announcement for the game cores (`DG_ITEMAWARD_INFORMER`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiftNotice {
    pub login: String,
    pub command: String,
    pub vnum: u32,
}

impl GiftNotice {
    fn of(award: &ItemAward) -> Option<Self> {
        (command_of(&award.why) == GIFT_COMMAND).then(|| Self { login: award.login.clone(), command: GIFT_COMMAND.to_string(), vnum: award.vnum })
    }
}

#[derive(Default)]
struct RegistryInner {
    awards: BTreeMap<u32, ItemAward>,
    by_login: HashMap<String, BTreeSet<u32>>,
    /// Highest award id loaded so far; refreshes only read newer rows.
    last_loaded_id: u32,
}

/// Awards known to the db (original `ItemAwardManager`). Locks are never held across an `await`.
#[derive(Default)]
pub struct ItemAwardRegistry {
    inner: Mutex<RegistryInner>,
}

impl ItemAwardRegistry {
    fn lock(&self) -> MutexGuard<'_, RegistryInner> {
        self.inner.lock().expect("item award registry poisoned")
    }

    /// Highest award id seen; the next refresh asks for rows above it.
    pub fn last_loaded_id(&self) -> u32 {
        self.lock().last_loaded_id
    }

    /// Adds freshly loaded rows (known ids are skipped) and returns the gift announcements they cause.
    pub fn merge_loaded(&self, rows: Vec<ItemAward>) -> Vec<GiftNotice> {
        let mut inner = self.lock();
        let mut notices = Vec::new();
        for award in rows {
            if inner.awards.contains_key(&award.id) {
                continue;
            }
            notices.extend(GiftNotice::of(&award));
            inner.last_loaded_id = inner.last_loaded_id.max(award.id);
            inner.by_login.entry(award.login.clone()).or_default().insert(award.id);
            inner.awards.insert(award.id, award);
        }
        notices
    }

    /// Awards a safebox (`mall == false`) or mall load still has to deliver, oldest first.
    pub fn pending_for(&self, login: &str, mall: bool) -> Vec<ItemAward> {
        let inner = self.lock();
        let Some(ids) = inner.by_login.get(login) else { return Vec::new() };
        ids.iter().filter_map(|id| inner.awards.get(id)).filter(|award| !award.taken && award.mall == mall).cloned().collect()
    }

    /// Announcements for every award of `login`, delivered ones included (the original did not filter).
    pub fn gift_notices_for(&self, login: &str) -> Vec<GiftNotice> {
        let inner = self.lock();
        let Some(ids) = inner.by_login.get(login) else { return Vec::new() };
        ids.iter().filter_map(|id| inner.awards.get(id)).filter_map(GiftNotice::of).collect()
    }

    pub fn mark_taken(&self, award_id: u32) {
        if let Some(award) = self.lock().awards.get_mut(&award_id) {
            award.taken = true;
        }
    }

    /// `GD_DELETE_AWARDID`: forgets the award (the gift icon was dismissed). `false` when unknown.
    pub fn remove(&self, award_id: u32) -> bool {
        let mut inner = self.lock();
        let Some(award) = inner.awards.remove(&award_id) else { return false };
        if let Some(ids) = inner.by_login.get_mut(&award.login) {
            ids.remove(&award_id);
        }
        true
    }
}

/// Randomness the award rules need; a trait so tests can script it.
pub trait AwardRandom {
    /// Uniform integer in `min..=max`.
    fn integer_in(&mut self, min: i32, max: i32) -> i32;
    /// Normally distributed value.
    fn gaussian(&mut self, mean: f32, deviation: f32) -> f32;
}

/// [`AwardRandom`] backed by the thread-local generator.
pub struct ThreadRandom;

impl AwardRandom for ThreadRandom {
    fn integer_in(&mut self, min: i32, max: i32) -> i32 {
        fastrand::i32(min..=max)
    }

    fn gaussian(&mut self, mean: f32, deviation: f32) -> f32 {
        // Marsaglia polar method, like the original (it additionally cached the second value).
        loop {
            let (first, second) = (fastrand::f64() * 2.0 - 1.0, fastrand::f64() * 2.0 - 1.0);
            let squared = first * first + second * second;
            if squared >= 1.0 || squared.abs() < f64::from(f32::EPSILON) {
                continue;
            }
            let multiplier = (-2.0 * squared.ln() / squared).sqrt();
            return (first * multiplier) as f32 * deviation + mean;
        }
    }
}

/// What gets inserted into the `item` table for an award.
#[derive(Debug, Clone, PartialEq)]
pub struct PreparedAwardItem {
    pub vnum: u32,
    pub count: u32,
    pub sockets: [u32; 3],
    pub attributes: [PlayerItemAttribute; ITEM_ATTRIBUTE_SLOTS],
}

/// Applies the award rules (original `RESULT_SAFEBOX_LOAD` + `ItemAwardManager::Check*`), in the original order.
///
/// `now` is the unix time in seconds; `skills` feeds random skill books.
pub fn prepare_award_item(award: &ItemAward, table: &ItemTable, skills: &[SkillTable], now: u32, random: &mut impl AwardRandom) -> PreparedAwardItem {
    let mut sockets = award.sockets;
    let mut attributes = award.attributes.map(|(kind, value)| PlayerItemAttribute { kind, value });

    // Socket 2 of the stored item. Later rules change the award's sockets but never this one.
    let mut item_socket2 = award.sockets[2];
    if u32::from(table.kind) == ITEM_UNIQUE {
        // Unique items count down from now; `value0` is the lifetime, `value5` tells whether it is real time.
        let lifetime = table.values[0] as u32;
        let real_time_flag = table.values[ITEM_SOCKET_UNIQUE_REMAIN_TIME as usize];
        item_socket2 = if real_time_flag == 0 { lifetime } else { now.wrapping_add(lifetime) };
    } else if TIMED_SOCKET_VNUMS.contains(&award.vnum) {
        item_socket2 = if award.sockets[2] == 0 { table.values[0] as u32 } else { award.sockets[2] };
    }

    // Limited items start their timer in socket 0.
    if sockets[0] == 0 {
        for limit in &table.limits {
            let kind = u32::from(limit.kind);
            let seconds = limit.value as u32;
            if kind == LIMIT_REAL_TIME {
                sockets[0] = now.wrapping_add(if seconds == 0 { DEFAULT_REAL_TIME_SECONDS } else { seconds });
                break;
            }
            if kind == LIMIT_REAL_TIME_START_FIRST_USE || kind == LIMIT_TIMER_BASED_ON_WEAR {
                sockets[0] = if seconds == 0 { DEFAULT_REAL_TIME_SECONDS } else { seconds };
                break;
            }
        }
    }

    // CheckItemCount: unstackable items come as one, everything else stays within the stack limit.
    let stackable = table.flags & ITEM_FLAG_STACKABLE != 0;
    let count = if award.count > 1 && !stackable { 1 } else { award.count.clamp(1, ITEM_MAX_COUNT) };

    // CheckItemSocket: items that can gain sockets get empty-but-usable socket slots
    // (skipped for real-time limited items, whose sockets hold the timer).
    let has_real_time_limit = table.limits.iter().any(|limit| u32::from(limit.kind) == LIMIT_REAL_TIME || u32::from(limit.kind) == LIMIT_REAL_TIME_START_FIRST_USE);
    if !has_real_time_limit {
        let usable_sockets = usize::from(table.gain_socket_pct).min(3);
        for socket in sockets.iter_mut().take(usable_sockets) {
            *socket = 1;
        }
    }

    // CheckItemAddonType: items with the "-1" addon type must carry the average and skill damage bonuses.
    if table.addon_type == -1 {
        let is_damage_bonus = |kind: u8| u32::from(kind) == APPLY_SKILL_DAMAGE_BONUS || u32::from(kind) == APPLY_NORMAL_HIT_DAMAGE_BONUS;
        let has_bonus = attributes.iter().any(|attribute| is_damage_bonus(attribute.kind) && attribute.value != 0);
        if !has_bonus {
            let skill_damage = ((random.gaussian(0.0, 5.0) + 0.5) as i16).clamp(-30, 30);
            let normal_hit = if skill_damage.abs() <= 20 {
                -2 * i32::from(skill_damage) + (random.integer_in(-8, 8) + random.integer_in(-8, 8)).abs() + random.integer_in(1, 4)
            } else {
                -2 * i32::from(skill_damage) + random.integer_in(1, 5)
            };
            attributes[0] = PlayerItemAttribute { kind: APPLY_NORMAL_HIT_DAMAGE_BONUS as u8, value: normal_hit as i16 };
            attributes[1] = PlayerItemAttribute { kind: APPLY_SKILL_DAMAGE_BONUS as u8, value: skill_damage };
            for attribute in attributes.iter_mut().skip(2).filter(|attribute| is_damage_bonus(attribute.kind)) {
                *attribute = PlayerItemAttribute { kind: 0, value: 0 };
            }
        }
    }

    // CheckItemSkillBook: books of an unknown skill get a random one that is not a job/guild/support skill.
    if SKILL_BOOK_VNUMS.contains(&award.vnum) && !skills.iter().any(|skill| skill.vnum == sockets[0]) {
        let candidates: Vec<&SkillTable> = skills.iter().filter(|skill| !is_excluded_book_skill(skill.kind)).collect();
        if !candidates.is_empty() {
            let index = random.integer_in(0, candidates.len() as i32 - 1) as usize;
            sockets[0] = candidates[index].vnum;
        }
    }

    PreparedAwardItem { vnum: award.vnum, count, sockets: [sockets[0], sockets[1], item_socket2], attributes }
}

/// Skill types that cannot be a book: the four job classes' passive/support groups (types 1..=4) and the wolfman group (7).
fn is_excluded_book_skill(kind: u8) -> bool {
    (1..=4).contains(&kind) || kind == 7
}

#[cfg(test)]
#[path = "../../../tests/unit/db/item_award.rs"]
mod tests;
