//! The quests of the played character as the quest list shows them (pure): which are on the list, what each one
//! is called, what it counts and how long it has left.
//!
//! This is the old client's `CPythonQuest` with the rules of `CPythonNetworkStream::RecvQuestInfoPacket`: the
//! server tells a quest that comes onto the list, the parts of one that change, and a quest that leaves. The
//! list keeps the order in which the quests came.

use hyunasf_client::quest_notice::QuestNotice;

/// How many groups the quest list has (`QUEST_CATEGORY_MAX_NUM`): main, side, level, event, collection, system,
/// scroll and daily quests, in this order.
pub const QUEST_CATEGORY_COUNT: u16 = 8;
/// The group number scripts give quests that belong to the scroll group (`questGetQuestData`).
const SCROLL_CATEGORY_ALIAS: u16 = 99;
const SCROLL_CATEGORY: u16 = 6;

/// One quest on the list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QuestEntry {
    /// The number the server knows the quest by.
    pub index: u16,
    /// The group as the server told it; [`Self::shown_category`] is the group of the list it stands in.
    pub category: u16,
    pub title: String,
    /// The quest's picture, a file of the quest icon directory; empty when it has none.
    pub icon_file: String,
    /// What the clock counts down to; a quest without a clock has no name for it.
    pub clock_name: String,
    /// Seconds the clock had left at [`Self::clock_set_at`].
    pub clock_seconds: i32,
    /// When the clock was last set (seconds on the world's clock).
    pub clock_set_at: f64,
    /// What the quest counts; a quest without a counter has no name for it.
    pub counter_name: String,
    pub counter_value: i32,
}

impl QuestEntry {
    /// The group of the quest list the quest stands in.
    pub fn shown_category(&self) -> u16 {
        if self.category == SCROLL_CATEGORY_ALIAS { SCROLL_CATEGORY } else { self.category }
    }

    /// Whole seconds the quest's clock has left at `now`; zero and below when it has run out
    /// (`questGetQuestLastTime`). A clock set to a negative time never runs.
    pub fn remaining_seconds(&self, now: f64) -> i32 {
        if self.clock_seconds < 0 {
            return 0;
        }
        (self.clock_set_at + f64::from(self.clock_seconds) - now).floor() as i32
    }
}

/// The quest list of the played character.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QuestLog {
    quests: Vec<QuestEntry>,
    /// Goes up with every change of the list: screens showing it compare the number instead of the quests.
    revision: u64,
}

impl QuestLog {
    /// Takes in what the server told at `now` (seconds on the world's clock).
    pub fn apply(&mut self, notice: QuestNotice, now: f64) {
        self.revision += 1;
        match notice.is_begun {
            // The quest leaves the list.
            Some(false) => self.quests.retain(|quest| quest.index != notice.index),
            // It comes onto the list with what the packet says about it, at the end, also when it was there.
            Some(true) => {
                self.quests.retain(|quest| quest.index != notice.index);
                self.quests.push(QuestEntry {
                    index: notice.index,
                    // The old client leaves the group of such a quest unset; the packet's own group is meant.
                    category: notice.category,
                    title: notice.title.unwrap_or_default(),
                    icon_file: notice.icon_file.unwrap_or_default(),
                    clock_name: notice.clock_name.unwrap_or_default(),
                    clock_seconds: notice.clock_value.unwrap_or_default(),
                    clock_set_at: now,
                    counter_name: notice.counter_name.unwrap_or_default(),
                    counter_value: notice.counter_value.unwrap_or_default(),
                });
            }
            // Parts of it change. A quest the list does not know is put on it first; an empty text changes nothing.
            None => {
                let position = self.quests.iter().position(|quest| quest.index == notice.index).unwrap_or_else(|| {
                    self.quests.push(QuestEntry { index: notice.index, category: notice.category, clock_set_at: now, ..QuestEntry::default() });
                    self.quests.len() - 1
                });
                let quest = &mut self.quests[position];
                let texts = [(&mut quest.title, notice.title), (&mut quest.clock_name, notice.clock_name), (&mut quest.counter_name, notice.counter_name), (&mut quest.icon_file, notice.icon_file)];
                for (kept, told) in texts {
                    if let Some(told) = told.filter(|told| !told.is_empty()) {
                        *kept = told;
                    }
                }
                if let Some(clock_seconds) = notice.clock_value {
                    quest.clock_seconds = clock_seconds;
                    quest.clock_set_at = now;
                }
                if let Some(counter_value) = notice.counter_value {
                    quest.counter_value = counter_value;
                }
            }
        }
    }

    /// The quests on the list, in the order they came.
    pub fn quests(&self) -> &[QuestEntry] {
        &self.quests
    }

    /// The quests of one group of the list, in the order they came.
    pub fn quests_in(&self, category: u16) -> impl Iterator<Item = &QuestEntry> {
        self.quests.iter().filter(move |quest| quest.shown_category() == category)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/quest_log.rs"]
mod tests;
