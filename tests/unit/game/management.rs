//! Unit tests of `src/game/src/management.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::generated::constants::{INVENTORY, INVENTORY_NORMAL_MAX_NUM, ITEM_MATERIAL, ITEM_WEAPON};
use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemTable};
use hyunasf_protocol::management::{MAXIMUM_BONUSES, MAXIMUM_GIFT_COUNT};

const SWORD: u32 = 19;
const POTION: u32 = 27001;
const STONE: u32 = 28430;

fn tables() -> BootTables {
    let sword = ItemTable { vnum: SWORD, kind: ITEM_WEAPON as u8, size: 1, gain_socket_pct: 2, ..ItemTable::default() };
    let potion = ItemTable { vnum: POTION, kind: ITEM_MATERIAL as u8, size: 1, flags: ITEM_FLAG_STACKABLE, ..ItemTable::default() };
    let stone = ItemTable { vnum: STONE, kind: ITEM_METIN as u8, size: 1, ..ItemTable::default() };
    BootTables { items: [(SWORD, sword), (POTION, potion), (STONE, stone)].into(), ..BootTables::default() }
}

fn ids() -> ItemIdAllocator {
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 5000, max: 5999, usable_item_id_min: 5000 });
    ids
}

fn gift(vnum: u32, count: u32) -> ItemGift {
    ItemGift { vnum, count, ..ItemGift::default() }
}

fn made(gift: &ItemGift) -> Result<PlayerItem, ManagementFailure> {
    make_gift(gift, &tables(), &mut fastrand::Rng::with_seed(1))
}

#[test]
fn a_gift_has_exactly_the_chosen_bonuses_and_stones() {
    let item = made(&ItemGift { bonuses: Some(vec![ItemBonus { kind: 1, value: 2000 }, ItemBonus { kind: 9, value: -5 }]), stones: vec![STONE], ..gift(SWORD, 1) }).unwrap();
    assert_eq!(item.attr.iter().filter(|slot| slot.kind != 0).map(|slot| (slot.kind, slot.value)).collect::<Vec<_>>(), [(1, 2000), (9, -5)]);
    assert_eq!(item.sockets[0], STONE as i32);
}

#[test]
fn a_gift_that_cannot_exist_is_refused() {
    let bonus = ItemBonus { kind: 1, value: 1 };
    assert_eq!(made(&gift(1, 1)), Err(ManagementFailure::UnknownItemKind { vnum: 1 }));
    assert_eq!(made(&gift(POTION, 0)), Err(ManagementFailure::BadCount { maximum: MAXIMUM_GIFT_COUNT }));
    assert_eq!(made(&gift(POTION, MAXIMUM_GIFT_COUNT + 1)), Err(ManagementFailure::BadCount { maximum: MAXIMUM_GIFT_COUNT }));
    assert_eq!(made(&gift(SWORD, 2)), Err(ManagementFailure::NotStackable));
    assert_eq!(made(&ItemGift { bonuses: Some(vec![bonus]), ..gift(POTION, 1) }), Err(ManagementFailure::BonusesOnStack));
    assert_eq!(made(&ItemGift { bonuses: Some(vec![bonus; 8]), ..gift(SWORD, 1) }), Err(ManagementFailure::TooManyBonuses { maximum: MAXIMUM_BONUSES }));
    assert_eq!(made(&ItemGift { bonuses: Some(vec![ItemBonus { kind: 1, value: 0 }]), ..gift(SWORD, 1) }), Err(ManagementFailure::EmptyBonus));
    assert_eq!(made(&ItemGift { stones: vec![STONE; 3], ..gift(SWORD, 1) }), Err(ManagementFailure::TooManyStones { sockets: 2 }));
    assert_eq!(made(&ItemGift { stones: vec![POTION], ..gift(SWORD, 1) }), Err(ManagementFailure::NotAStone { vnum: POTION }));
}

fn carried(id: u32, pos: u16, vnum: u32, count: u32) -> PlayerItem {
    PlayerItem { id, owner: 900, window: INVENTORY as u8, pos, vnum, count, ..PlayerItem::default() }
}

#[test]
fn a_prepared_gift_takes_a_free_cell_and_belongs_to_the_character() {
    let (item, row) = prepare_gift(900, vec![carried(1, 0, SWORD, 1)], &gift(SWORD, 1), &ids(), Some(&tables())).unwrap();
    assert_eq!(item, HandledItem { item_id: 5000, vnum: SWORD, count: 1 });
    assert_eq!((row.id, row.owner, u32::from(row.window), row.pos, row.vnum), (5000, 900, INVENTORY, 1, SWORD));
}

#[test]
fn a_prepared_gift_joins_a_stack_that_has_room() {
    let (item, row) = prepare_gift(900, vec![carried(1, 3, POTION, 10)], &gift(POTION, 5), &ids(), Some(&tables())).unwrap();
    assert_eq!(item, HandledItem { item_id: 1, vnum: POTION, count: 5 }, "how many were given, on which stack");
    assert_eq!((row.id, row.pos, row.count), (1, 3, 15));
}

#[test]
fn a_full_inventory_and_missing_tables_are_named() {
    let full: Vec<PlayerItem> = (0..INVENTORY_NORMAL_MAX_NUM).map(|cell| carried(cell + 1, cell as u16, SWORD, 1)).collect();
    assert_eq!(prepare_gift(900, full, &gift(SWORD, 1), &ids(), Some(&tables())), Err(ManagementFailure::NoRoom));
    assert_eq!(prepare_gift(900, Vec::new(), &gift(SWORD, 1), &ids(), None), Err(ManagementFailure::CharacterBusy));
    assert_eq!(prepare_gift(900, Vec::new(), &gift(SWORD, 1), &ItemIdAllocator::default(), Some(&tables())), Err(ManagementFailure::Internal), "no item numbers yet");
}

/// The reply says "not in the game" by itself when nobody answers.
#[test]
fn a_dropped_order_is_answered_and_an_answered_one_only_once() {
    let (db, mut frames) = DbClient::new();
    let mut answers = || std::iter::from_fn(|| frames.try_recv().ok()).map(|frame| (frame.header, frame.handle, CoreAnswer::from_message_bytes(&frame.payload).unwrap())).collect::<Vec<_>>();
    drop(OrderReply::new(db.clone(), 3));
    assert_eq!(answers(), [(GAME_TO_DB_ORDER_ANSWER, 3, CoreAnswer::Failed { failure: ManagementFailure::NotInGame })]);
    let reply = OrderReply::new(db, 4);
    reply.answer(&CoreAnswer::Kicked);
    reply.answer(&CoreAnswer::Announced { reached: 1 });
    drop(reply);
    assert_eq!(answers(), [(GAME_TO_DB_ORDER_ANSWER, 4, CoreAnswer::Kicked)]);
}

/// A sword (two sockets in its table) with a stone, a closed socket and a bonus.
fn sword() -> PlayerItem {
    let mut item = PlayerItem { sockets: [STONE as i32, 0, 0, 7, 0, 0], ..carried(1, 0, SWORD, 1) };
    item.attr[0] = PlayerItemAttribute { kind: 1, value: 500 };
    item
}

fn edited(item: &PlayerItem, edit: ItemEdit) -> Result<PlayerItem, ManagementFailure> {
    edited_item(item, &edit, &tables())
}

fn stones(stones: &[u32]) -> ItemEdit {
    ItemEdit { stones: Some(stones.to_vec()), ..ItemEdit::default() }
}

fn bonuses(bonuses: &[(u8, i16)]) -> ItemEdit {
    ItemEdit { bonuses: Some(bonuses.iter().map(|(kind, value)| ItemBonus { kind: *kind, value: *value }).collect()), ..ItemEdit::default() }
}

fn count(count: u32) -> ItemEdit {
    ItemEdit { count: Some(count), ..ItemEdit::default() }
}

#[test]
fn only_what_an_edit_names_changes() {
    assert_eq!(edited(&sword(), ItemEdit::default()), Ok(sword()));
    let item = edited(&sword(), bonuses(&[(2, 80)])).unwrap();
    assert_eq!((item.attr[0].kind, item.attr[0].value, item.sockets), (2, 80, sword().sockets));
    assert!(edited(&sword(), bonuses(&[])).unwrap().attr.iter().all(|slot| slot.kind == 0), "the old bonuses are gone");
    assert_eq!(edited(&carried(2, 0, POTION, 5), count(200)).unwrap().count, 200);
}

#[test]
fn a_stone_taken_out_leaves_an_open_socket_and_a_closed_one_stays_closed() {
    assert_eq!(edited(&sword(), stones(&[0, 0])).unwrap().sockets, [1, 0, 0, 7, 0, 0]);
    assert_eq!(edited(&sword(), stones(&[0, STONE])).unwrap().sockets, [1, STONE as i32, 0, 7, 0, 0]);
    assert_eq!(edited(&sword(), stones(&[])), Ok(sword()));
}

/// What a broken stone leaves in a socket is no stone, but it may stay where it is.
#[test]
fn a_socket_that_does_not_change_is_not_checked() {
    const BROKEN: u32 = 28960;
    let item = PlayerItem { sockets: [BROKEN as i32, BROKEN as i32, BROKEN as i32, 0, 0, 0], ..sword() };
    assert_eq!(edited(&item, stones(&[BROKEN, BROKEN, STONE])).unwrap().sockets[..3], [BROKEN as i32, BROKEN as i32, STONE as i32]);
    assert_eq!(edited(&sword(), stones(&[BROKEN])), Err(ManagementFailure::NotAStone { vnum: BROKEN }));
}

#[test]
fn an_item_can_have_more_sockets_than_its_kind() {
    assert_eq!(stone_socket_count(1, &[28960, 28960, 28960, 0, 0, 0]), 3);
    assert_eq!((stone_socket_count(2, &[0; 6]), stone_socket_count(1, &[0, 1, 0, 9, 9, 9]), stone_socket_count(6, &[0; 6])), (2, 2, 3));
    assert_eq!(stone_socket_count(0, &[1_700_000_000, 0, 0, 0, 0, 0]), 0, "a time, not a stone");
}

#[test]
fn an_edit_that_cannot_be_is_refused() {
    let potion = carried(2, 0, POTION, 5);
    assert_eq!(edited(&carried(3, 0, 1, 1), count(1)), Err(ManagementFailure::UnknownItemKind { vnum: 1 }));
    assert_eq!(edited(&sword(), count(2)), Err(ManagementFailure::NotStackable));
    for wrong in [0, MAXIMUM_GIFT_COUNT + 1] {
        assert_eq!(edited(&potion, count(wrong)), Err(ManagementFailure::BadCount { maximum: MAXIMUM_GIFT_COUNT }));
    }
    assert_eq!(edited(&potion, bonuses(&[(1, 1)])), Err(ManagementFailure::BonusesOnStack));
    assert_eq!(edited(&sword(), bonuses(&[(1, 1); 8])), Err(ManagementFailure::TooManyBonuses { maximum: MAXIMUM_BONUSES }));
    assert_eq!(edited(&sword(), bonuses(&[(1, 0)])), Err(ManagementFailure::EmptyBonus));
    assert_eq!(edited(&sword(), stones(&[0; 3])), Err(ManagementFailure::TooManyStones { sockets: 2 }));
    assert_eq!(edited(&sword(), stones(&[POTION])), Err(ManagementFailure::NotAStone { vnum: POTION }));
    assert_eq!(edited(&potion, stones(&[STONE])), Err(ManagementFailure::TooManyStones { sockets: 0 }));
}
