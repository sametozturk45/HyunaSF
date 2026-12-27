//! An owned item as the management pages show it: the row of the `item` table with its columns named. Pure.

use hyunasf_game_service::special_inventory::SpecialInventoryKind;
use hyunasf_proto::tables::ITEM_APPLY_TYPE_NAMES;
use hyunasf_management::requests::MAXIMUM_STONES;
use hyunasf_protocol::apply_types::{APPLY_TYPE_EXTENSIONS, extension_by_name, extension_name};
use hyunasf_protocol::generated::constants::{BELT_INVENTORY, DRAGON_SOUL_INVENTORY, EQUIPMENT, INVENTORY, MALL, SAFEBOX, SWITCHBOT};
use hyunasf_protocol::generated::tables::PlayerItem;
use serde::Serialize;


/// Where an item lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemPlace {
    Equipment,
    Inventory,
    DragonSoul,
    Belt,
    SwitchBot,
    Safebox,
    Mall,
    Other,
}

impl ItemPlace {
    pub fn of_window(window: u8) -> Self {
        match u32::from(window) {
            EQUIPMENT => Self::Equipment,
            INVENTORY => Self::Inventory,
            DRAGON_SOUL_INVENTORY => Self::DragonSoul,
            BELT_INVENTORY => Self::Belt,
            SWITCHBOT => Self::SwitchBot,
            SAFEBOX => Self::Safebox,
            MALL => Self::Mall,
            _ => Self::Other,
        }
    }

    /// Belongs to the account, not to the character: the management channel does not reach it.
    pub fn is_storage(self) -> bool {
        matches!(self, Self::Safebox | Self::Mall)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Equipment => "Üzerinde",
            Self::Inventory => "Envanter",
            Self::DragonSoul => "Simya envanteri",
            Self::Belt => "Kemer envanteri",
            Self::SwitchBot => "Efsun botu",
            Self::Safebox => "Depo",
            Self::Mall => "Nesne market deposu",
            Self::Other => "Başka yer",
        }
    }
}

/// The Turkish name of a kind of special inventory pages.
pub fn special_pages_label(kind: SpecialInventoryKind) -> &'static str {
    match kind {
        SpecialInventoryKind::Books => "Kitaplar",
        SpecialInventoryKind::Stones => "Taşlar",
        SpecialInventoryKind::UpgradeItems => "Yükseltme eşyaları",
        SpecialInventoryKind::Chests => "Sandıklar",
        SpecialInventoryKind::BonusChangers => "Efsun nesneleri",
        SpecialInventoryKind::Costumes => "Kostümler",
    }
}

/// One bonus of an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemBonus {
    /// The name the data files use (`APPLY_MAX_HP`).
    pub apply: String,
    pub value: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OwnedItem {
    pub id: u32,
    pub vnum: u32,
    pub count: u32,
    pub place: ItemPlace,
    pub cell: u16,
    /// Raw socket values: stones by vnum in an item with stone sockets, times and states in others.
    pub sockets: [i32; 6],
    pub bonuses: Vec<ItemBonus>,
    /// The rolled base bonuses of serpent and Yohara items.
    pub random_bonuses: Vec<ItemBonus>,
    /// The item whose look it wears, 0 for its own.
    pub look: u32,
}

impl OwnedItem {
    pub fn from_row(item: &PlayerItem) -> Self {
        let bonus = |kind: u8, value: i16| (kind != 0).then(|| ItemBonus { apply: apply_name(kind), value });
        Self {
            id: item.id,
            vnum: item.vnum,
            count: item.count,
            place: ItemPlace::of_window(item.window),
            cell: item.pos,
            sockets: item.sockets,
            bonuses: item.attr.iter().filter_map(|attribute| bonus(attribute.kind, attribute.value)).collect(),
            random_bonuses: item.apply_random.iter().filter_map(|random| bonus(random.kind, random.value)).collect(),
            look: item.look,
        }
    }

    /// The vnums that can be stones, from the sockets a stone can be set into (1 is an open socket).
    pub fn possible_stones(&self) -> impl Iterator<Item = u32> + '_ {
        self.sockets[..MAXIMUM_STONES as usize].iter().filter(|socket| **socket > 1).map(|socket| *socket as u32)
    }
}

/// The name of an apply number; numbers without one keep the number (`APPLY_130`).
pub fn apply_name(kind: u8) -> String {
    ITEM_APPLY_TYPE_NAMES.get(usize::from(kind)).copied().or_else(|| extension_name(u32::from(kind))).map_or_else(|| format!("APPLY_{kind}"), str::to_string)
}

/// The number of an apply name; accepts it without the `APPLY_` prefix and in lower case.
pub fn apply_number(name: &str) -> Option<u8> {
    let upper = name.trim().to_ascii_uppercase();
    let full = if upper.starts_with("APPLY_") { upper } else { format!("APPLY_{upper}") };
    let number = ITEM_APPLY_TYPE_NAMES.iter().position(|known| *known == full).and_then(|position| u32::try_from(position).ok()).or_else(|| extension_by_name(&full))?;
    u8::try_from(number).ok()
}

/// Every apply an item can be given as a bonus: all named ones but "none" and the marker of a random base bonus.
pub fn choosable_applies() -> Vec<&'static str> {
    use hyunasf_protocol::apply_types::APPLY_RANDOM;
    ITEM_APPLY_TYPE_NAMES.iter().copied().skip(1).chain(APPLY_TYPE_EXTENSIONS.iter().filter(|(value, _)| *value != APPLY_RANDOM).map(|(_, name)| *name)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyunasf_protocol::generated::tables::PlayerItemAttribute;

    #[test]
    fn applies_are_found_both_ways() {
        assert_eq!(apply_number("max_hp"), Some(1));
        assert_eq!(apply_number("APPLY_ATTBONUS_STONE"), Some(214));
        assert_eq!(apply_number("sword of doom"), None);
        assert_eq!((apply_name(1).as_str(), apply_name(214).as_str(), apply_name(130).as_str()), ("APPLY_MAX_HP", "APPLY_ATTBONUS_STONE", "APPLY_130"));
        for name in choosable_applies() {
            assert_eq!(apply_number(name).map(apply_name).as_deref(), Some(name));
        }
    }

    #[test]
    fn a_row_is_shown_with_its_bonuses_and_stones() {
        let mut row = PlayerItem { id: 5, vnum: 10, count: 1, window: EQUIPMENT as u8, pos: 4, ..PlayerItem::default() };
        row.attr[0] = PlayerItemAttribute { kind: 1, value: 2000 };
        row.sockets[0] = 28030;
        row.sockets[1] = 1;
        let item = OwnedItem::from_row(&row);
        assert_eq!((item.place, item.cell), (ItemPlace::Equipment, 4));
        assert_eq!(item.bonuses, [ItemBonus { apply: "APPLY_MAX_HP".to_string(), value: 2000 }]);
        assert_eq!(item.possible_stones().collect::<Vec<_>>(), [28030]);
    }
}
