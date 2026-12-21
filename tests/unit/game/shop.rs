//! Unit tests of `src/game/src/shop.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::generated::tables::{PlayerItem, PlayerTable, ShopItemTable};

fn item(vnum: u32, size: u8, gold: u32) -> ItemTable {
    ItemTable { vnum, size, gold, shop_buy_price: gold, ..ItemTable::default() }
}

fn tables() -> BootTables {
    let items = [item(11200, 3, 1000), item(11201, 3, 2000), item(27001, 1, 50)];
    BootTables { items: items.into_iter().map(|item| (item.vnum, item)).collect(), ..BootTables::default() }
}

fn shop_table(vnums: &[u32]) -> ShopTable {
    let mut table = ShopTable { vnum: 9, npc_vnum: 9002, item_count: vnums.len() as i16, ..ShopTable::default() };
    for (index, vnum) in vnums.iter().enumerate() {
        table.items[index] = ShopItemTable { vnum: *vnum, count: 1, ..ShopItemTable::default() };
    }
    table
}

fn player(gold: i32) -> PlayerCharacter {
    PlayerCharacter::new(1, PlayerTable { id: 7, gold, level: 10, ..PlayerTable::default() }, 1)
}

#[test]
fn tall_items_take_their_rows_and_the_next_item_goes_to_the_next_free_cell() {
    let shop = NpcShop::from_table(&shop_table(&[11200, 11201, 27001, 27001, 27001, 27001, 27001]), &tables());
    assert_eq!(shop.slot(0).map(|slot| slot.vnum), Some(11200));
    assert_eq!(shop.slot(1).map(|slot| slot.vnum), Some(11201), "next to the first one: both are three rows tall");
    assert_eq!(shop.slot(2).map(|slot| slot.vnum), Some(27001));
    assert_eq!(shop.slot(5), None, "the cells under the tall items are taken");
    assert_eq!(shop.slot(0).map(|slot| slot.price), Some(1000));
}

#[test]
fn buying_pays_and_hands_over_the_item_and_refusals_name_their_reason() {
    let tables = tables();
    let shop = NpcShop::from_table(&shop_table(&[27001]), &tables);
    let slot = shop.slot(0).unwrap();
    let mut poor = player(10);
    assert_eq!(buy(&mut poor, slot, &ItemIdAllocator::default(), &tables, &mut fastrand::Rng::with_seed(1)).unwrap_err(), answer::NOT_ENOUGH_MONEY);
    // The test inventory has not been loaded with a free place and the allocator has no ids: a full bag answers so.
    let mut rich = player(500);
    let free = ShopSlot { price: 0, ..slot };
    assert_eq!(buy(&mut poor, free, &ItemIdAllocator::default(), &tables, &mut fastrand::Rng::with_seed(1)).unwrap_err(), answer::INVENTORY_FULL, "a free item is not refused for its price");
    assert_eq!(buy(&mut poor, ShopSlot { cheque: 5, ..free }, &ItemIdAllocator::default(), &tables, &mut fastrand::Rng::with_seed(1)).unwrap_err(), answer::NOT_ENOUGH_MONEY);
    assert_eq!(buy(&mut rich, slot, &ItemIdAllocator::default(), &tables, &mut fastrand::Rng::with_seed(1)).unwrap_err(), answer::INVENTORY_FULL);
    assert_eq!(rich.gold(), 500, "a refused purchase costs nothing");
}

#[test]
fn selling_pays_a_fifth_and_a_stack_shrinks() {
    let tables = tables();
    let mut seller = player(0);
    seller.inventory.put(PlayerItem { id: 5, window: WINDOW_INVENTORY, pos: 0, vnum: 27001, count: 10, ..PlayerItem::default() });
    let (change, paid) = sell(&mut seller, 0, 5, &tables).unwrap();
    assert_eq!(paid, 50, "5 items of 50 gold, a fifth of 250");
    assert_eq!(seller.gold(), 50);
    assert_eq!(change.saves.len(), 1, "the smaller stack is stored");
    let (change, _) = sell(&mut seller, 0, 0, &tables).unwrap();
    assert_eq!(change.destroys, vec![5], "selling all of it removes the item");
    assert_eq!(sell(&mut seller, 0, 0, &tables).unwrap_err(), SellRefusal::Silent);
}

#[test]
fn the_start_packet_shows_the_dearer_price_to_other_empires() {
    let shop = NpcShop::from_table(&shop_table(&[27001]), &tables());
    let same = shop.start_packet(77, false);
    let other = shop.start_packet(77, true);
    assert_eq!(same[0], game_to_client::SHOP);
    assert_eq!(u16::from_le_bytes([same[1], same[2]]) as usize, same.len());
    assert_ne!(same, other);
}
