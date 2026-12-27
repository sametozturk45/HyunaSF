//! Changes the running server has made but not yet written into the database. The pages read the database, so without
//! this a character in the game would show its old money, and items it no longer has, for minutes after the change.
//! Pure: the pages' loaders pass everything they read through here.

use std::collections::{HashMap, HashSet};

use hyunasf_tools::management::players::{CharacterDetail, CharacterSummary};

/// Yang and Won.
type Purse = (i64, i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PendingPurse {
    new: Purse,
    /// What the database said when it was first read after the change; as soon as it says something else, it caught up.
    stored: Option<Purse>,
}

#[derive(Debug, Default)]
pub struct PendingChanges {
    purses: HashMap<u32, PendingPurse>,
    removed_items: HashSet<u32>,
}

impl PendingChanges {
    pub fn money_was_set(&mut self, character_id: u32, gold: i64, cheque: i64) {
        self.purses.insert(character_id, PendingPurse { new: (gold, cheque), stored: None });
    }

    pub fn item_was_removed(&mut self, item_id: u32) {
        self.removed_items.insert(item_id);
    }

    /// Brings a character that was just read up to date.
    pub fn update_summary(&mut self, character: &mut CharacterSummary) {
        let Some(pending) = self.purses.get_mut(&character.id) else { return };
        let read = (character.gold, character.cheque);
        if read == pending.new || *pending.stored.get_or_insert(read) != read {
            self.purses.remove(&character.id);
            return;
        }
        (character.gold, character.cheque) = pending.new;
    }

    pub fn update_detail(&mut self, character: &mut CharacterDetail) {
        self.update_summary(&mut character.summary);
        character.items.retain(|item| !self.removed_items.contains(&item.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyunasf_tools::management::presence::Presence;

    fn read(gold: i64) -> CharacterSummary {
        CharacterSummary { id: 7, name: String::new(), race: 0, level: 1, gold, cheque: 5, playtime_minutes: 0, map_index: 1, last_play: String::new(), guild: String::new(), account_id: 1, login: String::new(), account_status: String::new(), authority: String::new(), presence: Presence::Offline }
    }

    fn shown(pending: &mut PendingChanges, stored: i64) -> i64 {
        let mut character = read(stored);
        pending.update_summary(&mut character);
        character.gold
    }

    #[test]
    fn new_money_is_shown_until_the_database_moves() {
        let mut pending = PendingChanges::default();
        assert_eq!(shown(&mut pending, 100), 100);
        pending.money_was_set(7, 900, 5);
        assert_eq!((shown(&mut pending, 100), shown(&mut pending, 100)), (900, 900));
        // The character earned something before the server wrote.
        assert_eq!((shown(&mut pending, 950), shown(&mut pending, 100)), (950, 100));
    }

    #[test]
    fn nothing_is_pending_once_the_database_has_it() {
        let mut pending = PendingChanges::default();
        pending.money_was_set(7, 900, 5);
        assert_eq!((shown(&mut pending, 900), shown(&mut pending, 100)), (900, 100));
    }
}
