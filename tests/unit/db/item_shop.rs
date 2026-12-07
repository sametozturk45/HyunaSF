//! Unit tests of `src/db/src/item_shop.rs`; compiled into that module as its `tests` child.

use super::*;

fn item(id: u32, sell_count: i64) -> IShopData {
    IShopData { id, item_vnum: 1000 + id, sell_count, ..IShopData::default() }
}

#[test]
fn top_sellers_are_ranked_across_categories_with_stable_ties() {
    let rows = vec![(1, 1, item(10, 5)), (1, 2, item(11, 0)), (2, 1, item(12, 9)), (2, 1, item(13, 5))];
    let mut catalog = ItemShopCatalog::from_rows(rows, 77);
    assert_eq!(catalog.update_time(), 77);
    let rank = |catalog: &mut ItemShopCatalog, id: u32| catalog.find_mut(id).unwrap().top_selling_index;
    assert_eq!((rank(&mut catalog, 12), rank(&mut catalog, 10), rank(&mut catalog, 13), rank(&mut catalog, 11)), (1, 2, 3, -1));
    assert!(catalog.find_mut(99).is_none());
}

#[test]
fn the_load_packet_lists_categories_in_order_with_byte_counts() {
    let catalog = ItemShopCatalog::from_rows(vec![(3, 1, item(1, 0)), (1, 7, item(2, 0)), (1, 7, item(3, 0))], 5);
    let payload = catalog.encode_load(true);
    let item_size = <IShopData as WireCodec>::WIRE_SIZE;
    // sub, time, pushed, category count, then category 1 {sub 7 {2 items}} and category 3 {sub 1 {1 item}}.
    assert_eq!(&payload[..10], &[0, 5, 0, 0, 0, 1, 2, 0, 0, 0]);
    assert_eq!(&payload[10..14], &[1, 1, 7, 2]);
    assert_eq!(payload.len(), 10 + 4 + 2 * item_size + 4 + item_size);
    assert_eq!(&payload[14 + 2 * item_size..14 + 2 * item_size + 4], &[3, 1, 1, 1]);
}

#[test]
fn discounts_use_floating_point_and_truncate() {
    assert_eq!(total_price(100, 0, 3), 300);
    assert_eq!(total_price(100, 25, 2), 150);
    assert_eq!(total_price(333, 10, 1), 299, "299.7 is truncated");
    assert_eq!(total_price(1, 100, 5), 0);
}
