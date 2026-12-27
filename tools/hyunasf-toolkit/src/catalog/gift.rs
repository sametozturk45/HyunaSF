//! The "give an item" form: what was chosen, what an item allows, and the finished order. Pure; the server's own rules
//! are checked once more where the item is made (`hyunasf_game_service::management::make_gift`).

use hyunasf_management::requests::{ItemBonus, ItemGift, MAXIMUM_BONUSES, MAXIMUM_GIFT_COUNT, MAXIMUM_STONES};
use hyunasf_tools::management::items::apply_number;

use super::records::ItemRecord;

pub const STONE_SLOTS: usize = MAXIMUM_STONES as usize;

/// One bonus row of the form.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BonusChoice {
    /// `APPLY_MAX_HP`; empty until chosen.
    pub apply: String,
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiftForm {
    pub character_id: Option<u32>,
    pub vnum: Option<u32>,
    pub count: u32,
    /// The bonuses below instead of what the item always has.
    pub choose_bonuses: bool,
    pub bonuses: Vec<BonusChoice>,
    /// Vnum per socket; 0 leaves it open.
    pub stones: [u32; STONE_SLOTS],
}

impl GiftForm {
    pub fn new(character_id: Option<u32>, vnum: Option<u32>) -> Self {
        Self { character_id, vnum, count: 1, choose_bonuses: false, bonuses: Vec::new(), stones: [0; STONE_SLOTS] }
    }

    /// Another item: what belonged to the old one is forgotten.
    pub fn choose_item(&mut self, vnum: u32) {
        if self.vnum != Some(vnum) {
            *self = Self::new(self.character_id, Some(vnum));
        }
    }

    /// The order, or what is still missing or wrong in words.
    pub fn order(&self, item: Option<&ItemRecord>) -> Result<(u32, ItemGift), String> {
        let item = item.ok_or("Soldan bir eşya seç.")?;
        let vnum = self.vnum.ok_or("Soldan bir eşya seç.")?;
        let character_id = self.character_id.ok_or("Eşyanın verileceği karakteri seç.")?;
        let bonuses = if self.choose_bonuses && accepts_bonuses(item) {
            Some(chosen_bonuses(&self.bonuses)?)
        } else {
            None
        };
        let stones: Vec<u32> = self.stones[..socket_count(item)].iter().copied().filter(|stone| *stone != 0).collect();
        Ok((character_id, ItemGift { vnum, count: self.count.clamp(1, maximum_count(item)), bonuses, stones }))
    }
}

/// The rows as the server takes them, or what is wrong in words.
pub fn chosen_bonuses(bonuses: &[BonusChoice]) -> Result<Vec<ItemBonus>, String> {
    bonuses
        .iter()
        .map(|bonus| match (apply_number(&bonus.apply), i16::try_from(bonus.value)) {
            (Some(kind), Ok(value)) if value != 0 => Ok(ItemBonus { kind, value }),
            _ => Err("Her efsunun türünü ve sıfırdan farklı bir değerini seç.".to_string()),
        })
        .collect()
}

pub fn can_add_bonus(bonuses: &[BonusChoice]) -> bool {
    bonuses.len() < MAXIMUM_BONUSES as usize
}

pub fn is_stackable(item: &ItemRecord) -> bool {
    item.flags.iter().any(|flag| flag == "ITEM_STACKABLE")
}

pub fn maximum_count(item: &ItemRecord) -> u32 {
    if is_stackable(item) { MAXIMUM_GIFT_COUNT } else { 1 }
}

pub fn accepts_bonuses(item: &ItemRecord) -> bool {
    !is_stackable(item)
}

/// Sockets a stone can be set into.
pub fn socket_count(item: &ItemRecord) -> usize {
    usize::try_from(item.socket_count).unwrap_or(0).min(STONE_SLOTS)
}

/// The spirit stones an item can hold.
pub fn stones(items: &[ItemRecord]) -> impl Iterator<Item = &ItemRecord> {
    items.iter().filter(|item| item.item_type == "ITEM_METIN")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sword() -> ItemRecord {
        ItemRecord { vnum: 19, vnum_end: 19, socket_count: 2, ..ItemRecord::default() }
    }

    #[test]
    fn an_order_needs_a_character_and_an_item() {
        let mut form = GiftForm::new(None, Some(19));
        assert!(form.order(None).unwrap_err().contains("eşya"));
        assert!(form.order(Some(&sword())).unwrap_err().contains("karakter"));
        form.character_id = Some(7);
        assert_eq!(form.order(Some(&sword())).unwrap(), (7, ItemGift { vnum: 19, count: 1, ..ItemGift::default() }));
    }

    #[test]
    fn only_what_the_item_allows_is_ordered() {
        let mut form = GiftForm { count: 50, choose_bonuses: true, bonuses: vec![BonusChoice { apply: "APPLY_MAX_HP".to_string(), value: 2000 }], stones: [28030, 0, 28031], ..GiftForm::new(Some(7), Some(19)) };
        let (_, gift) = form.order(Some(&sword())).unwrap();
        assert_eq!((gift.count, gift.bonuses, gift.stones), (1, Some(vec![ItemBonus { kind: 1, value: 2000 }]), vec![28030]));
        let potion = ItemRecord { flags: vec!["ITEM_STACKABLE".to_string()], ..ItemRecord::default() };
        let (_, gift) = form.order(Some(&potion)).unwrap();
        assert_eq!((gift.count, gift.bonuses, gift.stones), (50, None, vec![]));
        form.bonuses.push(BonusChoice::default());
        assert!(form.order(Some(&sword())).unwrap_err().contains("efsun"));
    }

    #[test]
    fn another_item_starts_a_clean_form_for_the_same_character() {
        let mut form = GiftForm { count: 5, ..GiftForm::new(Some(7), Some(19)) };
        form.choose_item(19);
        assert_eq!(form.count, 5);
        form.choose_item(20);
        assert_eq!(form, GiftForm::new(Some(7), Some(20)));
    }
}
