//! Making a new item and finding its place, and changing one ([`ItemEdit`]), with the game server's own code (`hyunasf_game_service::management`, what
//! the management channel does), for a character that is not loaded. Pure: the tables and the character's items come from
//! the caller.

use std::collections::HashMap;

use anyhow::{Result, bail, ensure};
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_game_service::inventory::Inventory;
use hyunasf_game_service::item_attributes::AttributeTable;
use hyunasf_game_service::management::make_gift;
use hyunasf_management::requests::{ItemBonus, ItemGift, MAXIMUM_BONUSES, MAXIMUM_GIFT_COUNT, MAXIMUM_STONES, ManagementFailure};
use hyunasf_protocol::generated::constants::{ITEM_FLAG_STACKABLE, ITEM_METIN};
use hyunasf_protocol::generated::tables::{ItemTable, PlayerItem, PlayerItemAttribute};
use hyunasf_protocol::item_id_space::TOOL_ITEM_IDS;

use super::channel::failure_text;

/// The item table as the server keeps it, from the rows of `item_proto.txt`. An `ItemTable` whose range is not zero
/// stands for `vnum .. vnum + range` (as `BootTables::decode` reads it).
pub fn item_tables(items: Vec<ItemTable>) -> BootTables {
    let item_ranges = items.iter().filter(|item| item.vnum_range > 0).map(|item| (item.vnum, item.vnum_range)).collect();
    BootTables { items: items.into_iter().map(|item| (item.vnum, item)).collect::<HashMap<_, _>>(), item_ranges, item_attributes: AttributeTable::default(), ..BootTables::default() }
}

/// The new item in its place, without an id. `owned` are the items the character has.
pub fn prepare_gift(gift: &ItemGift, player_id: u32, owned: Vec<PlayerItem>, tables: &BootTables, random: &mut fastrand::Rng) -> Result<PlayerItem> {
    let refused = |failure| anyhow::anyhow!(failure_text(&failure));
    let mut item = make_gift(gift, tables, random).map_err(refused)?;
    let proto = tables.item(gift.vnum).ok_or_else(|| refused(ManagementFailure::UnknownItemKind { vnum: gift.vnum }))?;

    let mut character_items = Inventory::default();
    character_items.load(owned, Some(tables));
    let Some((window, cell)) = character_items.first_free_place_for(proto, gift.vnum, Some(tables)) else { bail!(failure_text(&ManagementFailure::NoRoom)) };
    (item.window, item.pos, item.owner) = (window, cell, player_id);
    Ok(item)
}

/// What is to be changed on an item a character already has; `None` leaves it as it is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemEdit {
    pub count: Option<u32>,
    /// Exactly these bonuses afterwards.
    pub bonuses: Option<Vec<ItemBonus>>,
    /// The stone in each socket from the first one on, 0 for none.
    pub stones: Option<Vec<u32>>,
}

/// What a socket holds that is open and empty.
const OPEN_SOCKET: i32 = 1;

/// How many sockets of an existing item take stones. `table_sockets` (`gain_socket_pct`) is what a new item of its kind
/// has; an item in the game can have got more. Kinds without any keep times and states there, never stones.
pub fn stone_socket_count(table_sockets: u32, sockets: &[i32; 6]) -> usize {
    if table_sockets == 0 {
        return 0;
    }
    let most = MAXIMUM_STONES as usize;
    let used = sockets[..most].iter().rposition(|socket| *socket != 0).map_or(0, |last| last + 1);
    used.max(table_sockets as usize).min(most)
}

/// Changes the row of an item, by the rules a new item is made with (`make_gift`).
pub fn edit_item(item: &mut PlayerItem, edit: &ItemEdit, tables: &BootTables) -> Result<()> {
    let refused = |failure| anyhow::anyhow!(failure_text(&failure));
    let proto = tables.item(item.vnum).ok_or_else(|| refused(ManagementFailure::UnknownItemKind { vnum: item.vnum }))?;
    let is_stackable = proto.flags & ITEM_FLAG_STACKABLE != 0;
    if let Some(count) = edit.count {
        ensure!((1..=MAXIMUM_GIFT_COUNT).contains(&count), refused(ManagementFailure::BadCount { maximum: MAXIMUM_GIFT_COUNT }));
        ensure!(count == 1 || is_stackable, refused(ManagementFailure::NotStackable));
        item.count = count;
    }
    if let Some(bonuses) = &edit.bonuses {
        ensure!(bonuses.is_empty() || !is_stackable, refused(ManagementFailure::BonusesOnStack));
        ensure!(bonuses.len() <= MAXIMUM_BONUSES as usize, refused(ManagementFailure::TooManyBonuses { maximum: MAXIMUM_BONUSES }));
        ensure!(bonuses.iter().all(|bonus| bonus.kind != 0 && bonus.value != 0), refused(ManagementFailure::EmptyBonus));
        item.attr = Default::default();
        for (slot, bonus) in item.attr.iter_mut().zip(bonuses) {
            *slot = PlayerItemAttribute { kind: bonus.kind, value: bonus.value };
        }
    }
    if let Some(stones) = &edit.stones {
        let sockets = stone_socket_count(u32::from(proto.gain_socket_pct), &item.sockets);
        ensure!(stones.len() <= sockets, refused(ManagementFailure::TooManyStones { sockets: sockets as u32 }));
        for (socket, vnum) in item.sockets.iter_mut().zip(stones) {
            let not_a_stone = || refused(ManagementFailure::NotAStone { vnum: *vnum });
            let stone = i32::try_from(*vnum).map_err(|_| not_a_stone())?;
            // A socket that already says so stays as it is, also a closed one and one with a broken stone.
            if stone == *socket || (stone == 0 && *socket <= OPEN_SOCKET) {
                continue;
            }
            ensure!(stone == 0 || tables.item(*vnum).is_some_and(|proto| u32::from(proto.kind) == ITEM_METIN), not_a_stone());
            *socket = if stone == 0 { OPEN_SOCKET } else { stone };
        }
    }
    Ok(())
}

/// The id after the highest one this program used so far.
pub fn next_item_id(highest_used: Option<u32>) -> Result<u32> {
    let next = highest_used.map_or(*TOOL_ITEM_IDS.start(), |highest| highest + 1);
    ensure!(TOOL_ITEM_IDS.contains(&next), "araçların eşya numarası aralığı doldu");
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyunasf_game_service::inventory::WINDOW_INVENTORY;
    use hyunasf_protocol::generated::constants::ITEM_WEAPON;

    fn tables() -> BootTables {
        let sword = ItemTable { vnum: 10, vnum_range: 10, size: 2, kind: ITEM_WEAPON as u8, gain_socket_pct: 2, ..ItemTable::default() };
        let potion = ItemTable { vnum: 27001, size: 1, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
        let stone = ItemTable { vnum: 28030, size: 1, kind: ITEM_METIN as u8, ..ItemTable::default() };
        item_tables(vec![sword, potion, stone])
    }

    fn prepare(gift: &ItemGift, owned: Vec<PlayerItem>) -> Result<PlayerItem> {
        prepare_gift(gift, 7, owned, &tables(), &mut fastrand::Rng::with_seed(1))
    }

    #[test]
    fn a_gift_takes_the_first_place_that_fits() {
        let gift = ItemGift { vnum: 12, count: 1, bonuses: Some(vec![ItemBonus { kind: 1, value: 2000 }]), stones: vec![28030] };
        // Cell 0 is taken by a sword of two rows, cell 1 by a potion below which nothing fits.
        let at = |vnum: u32, pos: u16| PlayerItem { id: u32::from(pos) + 1, vnum, pos, count: 1, window: WINDOW_INVENTORY, ..PlayerItem::default() };
        let item = prepare(&gift, vec![at(10, 0), at(27001, 1)]).unwrap();
        assert_eq!((item.window, item.pos, item.owner, item.count), (WINDOW_INVENTORY, 2, 7, 1));
        assert_eq!((item.attr[0].kind, item.attr[0].value, item.attr[1].kind), (1, 2000, 0));
        assert_eq!(item.sockets[..3], [28030, 1, 0], "the second socket stays open");
    }

    #[test]
    fn impossible_gifts_are_refused() {
        let gift = |vnum: u32, count: u32| ItemGift { vnum, count, ..ItemGift::default() };
        assert!(prepare(&gift(999, 1), vec![]).is_err(), "unknown item");
        assert!(prepare(&gift(10, 2), vec![]).is_err(), "not stackable");
        assert!(prepare(&gift(27001, 0), vec![]).is_err());
        assert!(prepare(&gift(27001, MAXIMUM_GIFT_COUNT + 1), vec![]).is_err());
        assert!(prepare(&gift(27001, MAXIMUM_GIFT_COUNT), vec![]).is_ok());
        assert!(prepare(&ItemGift { stones: vec![28030; 3], ..gift(10, 1) }, vec![]).is_err(), "two sockets only");
        assert!(prepare(&ItemGift { stones: vec![27001], ..gift(10, 1) }, vec![]).is_err(), "a potion is no stone");
        assert!(prepare(&ItemGift { bonuses: Some(vec![ItemBonus { kind: 1, value: 1 }; 8]), ..gift(10, 1) }, vec![]).is_err());
        let full: Vec<PlayerItem> = (0..180).map(|pos| PlayerItem { id: u32::from(pos) + 1, vnum: 27001, pos, count: 1, window: WINDOW_INVENTORY, ..PlayerItem::default() }).collect();
        assert!(prepare(&gift(10, 1), full).is_err(), "no room");
    }

    #[test]
    fn only_what_is_named_changes_on_an_item() {
        let mut item = PlayerItem { id: 1, vnum: 10, count: 1, sockets: [28030, 0, 0, 7, 0, 0], ..PlayerItem::default() };
        item.attr[0] = PlayerItemAttribute { kind: 1, value: 500 };
        let old = item.clone();
        edit_item(&mut item, &ItemEdit::default(), &tables()).unwrap();
        assert_eq!(item, old);
        edit_item(&mut item, &ItemEdit { bonuses: Some(vec![ItemBonus { kind: 2, value: 80 }]), ..ItemEdit::default() }, &tables()).unwrap();
        assert_eq!((item.attr[0].kind, item.attr[0].value, item.sockets), (2, 80, old.sockets));
        edit_item(&mut item, &ItemEdit { stones: Some(vec![0, 0]), ..ItemEdit::default() }, &tables()).unwrap();
        assert_eq!(item.sockets, [1, 0, 0, 7, 0, 0], "a stone leaves an open socket; the closed one stays closed");
        edit_item(&mut item, &ItemEdit { stones: Some(vec![0, 28030]), ..ItemEdit::default() }, &tables()).unwrap();
        assert_eq!(item.sockets, [1, 28030, 0, 7, 0, 0]);
        let mut potion = PlayerItem { id: 2, vnum: 27001, count: 5, ..PlayerItem::default() };
        edit_item(&mut potion, &ItemEdit { count: Some(200), ..ItemEdit::default() }, &tables()).unwrap();
        assert_eq!(potion.count, 200);
    }

    #[test]
    fn an_item_can_have_more_sockets_than_its_kind() {
        assert_eq!(stone_socket_count(1, &[28960, 28960, 28960, 0, 0, 0]), 3);
        assert_eq!((stone_socket_count(2, &[0; 6]), stone_socket_count(1, &[0, 1, 0, 9, 9, 9])), (2, 2));
        assert_eq!(stone_socket_count(0, &[1_700_000_000, 0, 0, 0, 0, 0]), 0, "a time, not a stone");
        let mut item = PlayerItem { id: 1, vnum: 10, count: 1, sockets: [28960, 28960, 28960, 0, 0, 0], ..PlayerItem::default() };
        edit_item(&mut item, &ItemEdit { stones: Some(vec![28960, 28960, 28030]), ..ItemEdit::default() }, &tables()).unwrap();
        assert_eq!(item.sockets[..3], [28960, 28960, 28030]);
    }

    #[test]
    fn impossible_edits_are_refused() {
        let refuses = |vnum: u32, edit: ItemEdit| edit_item(&mut PlayerItem { id: 1, vnum, count: 1, ..PlayerItem::default() }, &edit, &tables()).is_err();
        let count = |count: u32| ItemEdit { count: Some(count), ..ItemEdit::default() };
        assert!(refuses(10, count(2)) && refuses(27001, count(0)) && refuses(27001, count(MAXIMUM_GIFT_COUNT + 1)) && refuses(999, count(1)));
        let bonuses = |bonuses: Vec<ItemBonus>| ItemEdit { bonuses: Some(bonuses), ..ItemEdit::default() };
        assert!(refuses(27001, bonuses(vec![ItemBonus { kind: 1, value: 1 }])) && refuses(10, bonuses(vec![ItemBonus { kind: 1, value: 0 }])) && refuses(10, bonuses(vec![ItemBonus { kind: 1, value: 1 }; 8])));
        let stones = |stones: Vec<u32>| ItemEdit { stones: Some(stones), ..ItemEdit::default() };
        assert!(refuses(10, stones(vec![27001])) && refuses(10, stones(vec![0; 3])));
    }

    #[test]
    fn item_ids_come_from_the_range_nobody_else_uses() {
        assert_eq!(next_item_id(None).unwrap(), 4_280_000_001);
        assert_eq!(next_item_id(Some(4_280_000_005)).unwrap(), 4_280_000_006);
        assert!(next_item_id(Some(4_289_999_999)).is_err());
    }
}
