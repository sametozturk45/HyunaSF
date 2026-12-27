//! Dragon stones (the alchemy system) as the client understands them: what a stone's vnum says about it, which cell
//! of the stone inventory and which slot it belongs to, and what an item means to the alchemy windows.
//!
//! The rules are the old client's (`uidragonsoul.py`, `player.DRAGON_SOUL_*`) and the server's
//! (`char_dragonsoul.cpp`). A stone's vnum is made of its properties:
//!
//! ```text
//! 1 4 3 2 1 0     kind 14, grade 3, step 2, strength 1
//! ```
//!
//! The stone inventory is a window of its own (`DRAGON_SOUL_INVENTORY`): one box of 32 cells for every grade of
//! every kind. Worn stones lie in the inventory window behind the worn items: two decks of six slots, one slot for
//! each kind, of which at most one deck is at work.

use hyunasf_assets::formats::character::item_catalog::ItemEntry;
use hyunasf_client::events::{ItemPlace, ItemProperties};
use hyunasf_protocol::carried_cells::is_carried_cell;
use hyunasf_protocol::generated::constants::{
    DRAGON_SOUL_BOX_SIZE, DRAGON_SOUL_DECK_MAX_NUM, DRAGON_SOUL_EQUIP_SLOT_END, DRAGON_SOUL_EQUIP_SLOT_START, DRAGON_SOUL_GRADE_MAX, DRAGON_SOUL_INVENTORY, DRAGON_SOUL_STEP_MAX, DS_SLOT_MAX, INVENTORY, ITEM_DS, ITEM_EXTRACT, ITEM_MATERIAL, ITEM_USE, LIMIT_REAL_TIME, LIMIT_REAL_TIME_START_FIRST_USE, LIMIT_TIMER_BASED_ON_WEAR, MATERIAL_DS_REFINE_BLESSED,
    MATERIAL_DS_REFINE_HOLLY, MATERIAL_DS_REFINE_NORMAL, USE_TIME_CHARGE_FIX, USE_TIME_CHARGE_PER,
};

/// Kinds of stones (diamond, ruby, jade, sapphire, garnet, onyx; a deck has one slot for each), grades of a kind, steps
/// of a grade, cells of a grade's box, and decks.
pub const KIND_COUNT: usize = DS_SLOT_MAX as usize;
pub const GRADE_COUNT: usize = DRAGON_SOUL_GRADE_MAX as usize;
pub const STEP_COUNT: usize = DRAGON_SOUL_STEP_MAX as usize;
pub const BOX_CELL_COUNT: u16 = DRAGON_SOUL_BOX_SIZE as u16;
pub const DECK_COUNT: usize = DRAGON_SOUL_DECK_MAX_NUM as usize;
/// The first cell (of the inventory window) of the worn stones.
pub const FIRST_WORN_STONE_CELL: u16 = DRAGON_SOUL_EQUIP_SLOT_START as u16;
/// All cells of the stone inventory.
pub const STONE_INVENTORY_CELL_COUNT: u16 = (KIND_COUNT * GRADE_COUNT) as u16 * BOX_CELL_COUNT;

/// The number the first kind's vnums start with.
const FIRST_KIND_NUMBER: u32 = 11;
/// The scroll that rolls the additional bonuses of a stone anew. It is used on stones only.
const STONE_BONUS_CHANGER_VNUM: u32 = 71097;
/// The effects that say which deck is at work (`AFFECT_DRAGON_SOUL_DECK_0`, `_1`; `affect.h`), first deck first.
const DECK_AFFECTS: [u32; DECK_COUNT] = [541, 542];
/// The chat commands that put a deck to work and let the working deck rest.
const ACTIVATE_COMMAND: &str = "/dragon_soul activate";
pub const DEACTIVATE_COMMAND: &str = "/dragon_soul deactivate";

/// What a stone's vnum says about it. Everything is counted from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DragonStone {
    pub kind: usize,
    pub grade: usize,
    /// How pure the stone is.
    pub step: usize,
    pub strength: usize,
}

impl DragonStone {
    /// Reads a stone's vnum; `None` for a number no stone can have.
    pub fn from_vnum(vnum: u32) -> Option<Self> {
        let digit = |place_value: u32| (vnum / place_value % 10) as usize;
        let kind = (vnum / 10_000).checked_sub(FIRST_KIND_NUMBER)? as usize;
        let stone = Self { kind, grade: digit(1000), step: digit(100), strength: digit(10) };
        (stone.kind < KIND_COUNT && stone.grade < GRADE_COUNT && stone.step < STEP_COUNT).then_some(stone)
    }

    /// The slot of deck `deck` the stone is worn in.
    pub fn worn_place(self, deck: usize) -> ItemPlace {
        worn_stone_place(deck, self.kind)
    }
}

/// The slot `slot` of the deck `deck` (both counted from 0).
pub fn worn_stone_place(deck: usize, slot: usize) -> ItemPlace {
    ItemPlace { window: INVENTORY as u8, cell: FIRST_WORN_STONE_CELL + (deck * KIND_COUNT + slot) as u16 }
}

/// Whether `place` is a slot of one of the decks.
pub fn is_worn_stone_place(place: ItemPlace) -> bool {
    u32::from(place.window) == INVENTORY && (DRAGON_SOUL_EQUIP_SLOT_START..DRAGON_SOUL_EQUIP_SLOT_END).contains(&u32::from(place.cell))
}

/// The cell `cell` of the stone inventory.
pub fn stone_inventory_place(cell: u16) -> ItemPlace {
    ItemPlace { window: DRAGON_SOUL_INVENTORY as u8, cell }
}

/// The first cell of the box that keeps the stones of this kind and grade.
pub fn first_box_cell(kind: usize, grade: usize) -> u16 {
    (kind * GRADE_COUNT + grade) as u16 * BOX_CELL_COUNT
}

/// Whether the item at `place` is carried: worn items and worn stones are not.
pub fn is_carried(place: ItemPlace) -> bool {
    match u32::from(place.window) {
        INVENTORY => is_carried_cell(place.cell),
        window => window == DRAGON_SOUL_INVENTORY,
    }
}

/// The deck the effect `affect` says is at work; `None` for any other effect.
pub fn deck_of_affect(affect: u32) -> Option<usize> {
    DECK_AFFECTS.iter().position(|deck_affect| *deck_affect == affect)
}

/// The chat line that asks the server to put the deck `deck` to work.
pub fn activate_line(deck: usize) -> String {
    format!("{ACTIVATE_COMMAND} {deck}")
}

/// The sorts of refining material, weakest first (`MATERIAL_DS_REFINE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrengthMaterial {
    Normal,
    Blessed,
    Holy,
}

/// What an item is to the alchemy windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlchemyRole {
    /// A stone. One without time left cannot be worn before its time is filled up again.
    Stone { stone: DragonStone, has_time_left: bool },
    /// Raises the strength of a stone.
    StrengthMaterial(StrengthMaterial),
    /// Used on a stone: takes it out, draws its heart out, fills its time up, rolls its bonuses anew.
    StoneTool,
    /// Nothing the alchemy knows.
    Other,
}

/// What an item is to the alchemy windows: `entry` is what the item table says about `vnum` (one row of it stands for
/// all the strengths of a stone, so its own vnum is not the item's) and `properties` what is special about this one.
pub fn alchemy_role(vnum: u32, entry: &ItemEntry, properties: &ItemProperties) -> AlchemyRole {
    let (item_type, sub_type) = (u32::from(entry.details.item_type), u32::from(entry.details.sub_type));
    match (item_type, sub_type) {
        (ITEM_DS, _) => match DragonStone::from_vnum(vnum) {
            Some(stone) => AlchemyRole::Stone { stone, has_time_left: has_time_left(entry, properties) },
            None => AlchemyRole::Other,
        },
        (ITEM_MATERIAL, MATERIAL_DS_REFINE_NORMAL) => AlchemyRole::StrengthMaterial(StrengthMaterial::Normal),
        (ITEM_MATERIAL, MATERIAL_DS_REFINE_BLESSED) => AlchemyRole::StrengthMaterial(StrengthMaterial::Blessed),
        (ITEM_MATERIAL, MATERIAL_DS_REFINE_HOLLY) => AlchemyRole::StrengthMaterial(StrengthMaterial::Holy),
        (ITEM_EXTRACT, _) | (ITEM_USE, USE_TIME_CHARGE_PER | USE_TIME_CHARGE_FIX) => AlchemyRole::StoneTool,
        _ if vnum == STONE_BONUS_CHANGER_VNUM => AlchemyRole::StoneTool,
        _ => AlchemyRole::Other,
    }
}

/// Whether a stone still works: its first socket holds the seconds left of a time limit; without one it works for
/// ever.
fn has_time_left(entry: &ItemEntry, properties: &ItemProperties) -> bool {
    let is_limited = entry.details.limits.iter().any(|limit| matches!(u32::from(limit.kind), LIMIT_REAL_TIME | LIMIT_REAL_TIME_START_FIRST_USE | LIMIT_TIMER_BASED_ON_WEAR));
    !is_limited || properties.sockets[0] > 0
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/dragon_soul.rs"]
mod tests;
