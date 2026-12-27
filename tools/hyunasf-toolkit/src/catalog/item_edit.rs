//! The "edit an item" form: starts with what the item has and asks only for what was changed. Pure; the rules are
//! checked once more where the item is written (`hyunasf_tools::management::placement::edit_item`).

use hyunasf_tools::management::items::OwnedItem;
use hyunasf_tools::management::placement::{ItemEdit, stone_socket_count};

use super::gift::{BonusChoice, STONE_SLOTS, accepts_bonuses, chosen_bonuses, is_stackable};
use super::records::ItemRecord;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Values {
    count: u32,
    bonuses: Vec<BonusChoice>,
    /// What each socket holds; 0 for no stone.
    stones: [u32; STONE_SLOTS],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemEditForm {
    pub count: u32,
    pub bonuses: Vec<BonusChoice>,
    pub stones: [u32; STONE_SLOTS],
    sockets: [i32; 6],
    original: Values,
}

impl ItemEditForm {
    pub fn new(item: &OwnedItem) -> Self {
        let mut stones = [0; STONE_SLOTS];
        for (stone, socket) in stones.iter_mut().zip(item.sockets) {
            // 1 is an open socket.
            *stone = u32::try_from(socket).ok().filter(|socket| *socket > 1).unwrap_or(0);
        }
        let bonuses: Vec<BonusChoice> = item.bonuses.iter().map(|bonus| BonusChoice { apply: bonus.apply.clone(), value: i64::from(bonus.value) }).collect();
        let original = Values { count: item.count, bonuses, stones };
        Self { count: original.count, bonuses: original.bonuses.clone(), stones, sockets: item.sockets, original }
    }

    /// The sockets of this very item that take stones.
    pub fn socket_count(&self, record: &ItemRecord) -> usize {
        stone_socket_count(u32::try_from(record.socket_count).unwrap_or(0), &self.sockets)
    }

    /// What is to be changed (nothing: the default), or what is wrong in words.
    pub fn edit(&self, record: &ItemRecord) -> Result<ItemEdit, String> {
        let sockets = self.socket_count(record);
        Ok(ItemEdit {
            count: (is_stackable(record) && self.count != self.original.count).then_some(self.count),
            bonuses: if accepts_bonuses(record) && self.bonuses != self.original.bonuses { Some(chosen_bonuses(&self.bonuses)?) } else { None },
            stones: (self.stones[..sockets] != self.original.stones[..sockets]).then(|| self.stones[..sockets].to_vec()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyunasf_management::requests::ItemBonus;
    use hyunasf_tools::management::items::{self, ItemPlace};

    fn owned(vnum: u32, count: u32) -> OwnedItem {
        OwnedItem { id: 1, vnum, count, place: ItemPlace::Inventory, cell: 0, sockets: [0; 6], bonuses: vec![], random_bonuses: vec![], look: 0 }
    }

    fn sword() -> (OwnedItem, ItemRecord) {
        let item = OwnedItem { sockets: [28030, 1, 0, 0, 0, 0], bonuses: vec![items::ItemBonus { apply: "APPLY_MAX_HP".to_string(), value: 500 }], ..owned(19, 1) };
        (item, ItemRecord { vnum: 19, vnum_end: 19, socket_count: 2, ..ItemRecord::default() })
    }

    #[test]
    fn an_untouched_form_changes_nothing() {
        let (item, record) = sword();
        assert_eq!(ItemEditForm::new(&item).edit(&record).unwrap(), ItemEdit::default());
    }

    #[test]
    fn only_what_was_touched_is_asked_for() {
        let (item, record) = sword();
        let mut form = ItemEditForm::new(&item);
        form.stones[1] = 28031;
        assert_eq!(form.edit(&record).unwrap(), ItemEdit { stones: Some(vec![28030, 28031]), ..ItemEdit::default() });
        form.stones[1] = 0;
        form.bonuses[0].value = 2000;
        assert_eq!(form.edit(&record).unwrap(), ItemEdit { bonuses: Some(vec![ItemBonus { kind: 1, value: 2000 }]), ..ItemEdit::default() });
        form.bonuses.push(BonusChoice::default());
        assert!(form.edit(&record).is_err(), "a bonus without a kind");
        form.bonuses.clear();
        assert_eq!(form.edit(&record).unwrap().bonuses, Some(vec![]));
    }

    #[test]
    fn stacks_have_only_a_count() {
        let item = owned(27001, 5);
        let record = ItemRecord { flags: vec!["ITEM_STACKABLE".to_string()], ..ItemRecord::default() };
        let mut form = ItemEditForm::new(&item);
        form.count = 150;
        form.bonuses.push(BonusChoice { apply: "APPLY_MAX_HP".to_string(), value: 1 });
        assert_eq!(form.edit(&record).unwrap(), ItemEdit { count: Some(150), ..ItemEdit::default() });
    }
}
