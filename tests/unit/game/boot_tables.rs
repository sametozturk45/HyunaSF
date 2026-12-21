//! Unit tests of `src/game/src/boot_tables.rs`; compiled into that module as its `tests` child.

use super::*;
use bytes::{BufMut, BytesMut};
use hyunasf_protocol::wire::FixedCString;

fn section<T: WireCodec>(packet: &mut BytesMut, elements: &[T]) {
    packet.put_u16_le(T::WIRE_SIZE as u16);
    packet.put_u16_le(elements.len() as u16);
    elements.iter().for_each(|element| element.encode(packet));
}

/// A boot packet in the layout the db service writes, with filler where this service skips.
fn boot_packet(items: &[ItemTable], mobs: &[MobTable], banwords: &[BanwordTable], admins: &[AdminInfo]) -> Vec<u8> {
    let mut packet = BytesMut::new();
    packet.put_u32_le(0);
    packet.put_u8(BOOT_PACKET_VERSION);
    section(&mut packet, mobs);
    section(&mut packet, items);
    let skipped = |packet: &mut BytesMut| {
        packet.put_u16_le(3); // a skipped section: three elements of three bytes
        packet.put_u16_le(3);
        packet.put_bytes(7, 9);
    };
    section::<ShopTable>(&mut packet, &[]); // shops
    section(&mut packet, &[SkillTable { vnum: 1, max_level: 20, ..SkillTable::default() }]);
    section(&mut packet, &[RefineTable { id: 7, material_count: 0, cost: 600, prob: 90, ..RefineTable::default() }]);
    section(&mut packet, &[ItemAttrTable { apply_index: 5, prob: 35, ..ItemAttrTable::default() }]); // item attributes
    for _ in 0..2 {
        skipped(&mut packet); // the rare and costume attribute tables
    }
    section(&mut packet, banwords);
    for _ in 0..3 {
        packet.put_u16_le(2);
        packet.put_u16_le(1);
        packet.put_bytes(7, 2);
    }
    packet.put_i32_le(1_700_000_000);
    packet.put_u16_le(ItemIDRangeTable::WIRE_SIZE as u16); // item id ranges: count 1, two elements
    packet.put_u16_le(1);
    ItemIDRangeTable { min: 100, max: 199, usable_item_id_min: 120 }.encode(&mut packet);
    ItemIDRangeTable { min: 200, max: 299, usable_item_id_min: 200 }.encode(&mut packet);
    packet.put_u16_le(16); // gm hosts
    packet.put_u16_le(1);
    packet.put_bytes(7, 16);
    section(&mut packet, admins);
    packet.put_u16_le(0xFFFF);
    packet.to_vec()
}

fn item(vnum: u32, range: u32) -> ItemTable {
    ItemTable { vnum, vnum_range: range, name: FixedCString::from_text("Sword"), ..ItemTable::default() }
}

#[test]
fn the_used_tables_are_read_and_the_rest_is_stepped_over() {
    let mob = MobTable { vnum: 101, name: FixedCString::from_text("Wolf"), ..MobTable::default() };
    let word = BanwordTable { word: FixedCString::from_text("BadWord") };
    let admin = AdminInfo { id: 4, account: FixedCString::from_text("hyuna"), name: FixedCString::from_text("Hyuna"), authority: 5, ..AdminInfo::default() };
    let packet = boot_packet(&[item(11, 0), item(100, 10)], &[mob], &[word], &[admin]);

    let tables = BootTables::decode(&packet).unwrap();
    assert_eq!(tables.item_count(), 2);
    assert_eq!(tables.item(11).unwrap().vnum, 11);
    assert!(tables.mob_names.contains("wolf"));
    assert_eq!(tables.skills.get(&1).map(|skill| skill.max_level), Some(20), "the skill table is read");
    assert_eq!(tables.refines.get(&7).map(|refine| (refine.cost, refine.prob)), Some((600, 90)), "the refine recipes are read");
    assert_eq!(tables.item_attributes.row(5).map(|row| row.prob), Some(35), "the item attributes are read");
    assert_eq!(tables.banned_words, ["badword"]);
    assert_eq!(tables.admins.len(), 1);
    assert_eq!(tables.admins[0].account.to_text_lossy(), "hyuna");
    let range = tables.item_id_range.unwrap();
    assert_eq!((range.min, range.max, range.usable_item_id_min), (100, 199, 120), "the working range, not the spare one");
}

#[test]
fn a_refined_item_knows_the_first_item_it_comes_from() {
    let refining = |vnum: u32, refined_vnum: u32| ItemTable { refined_vnum, ..item(vnum, 0) };
    let tables = BootTables::decode(&boot_packet(&[refining(10, 11), refining(11, 12), refining(20, 11)], &[], &[], &[])).unwrap();
    assert_eq!(tables.refined_from.get(&11), Some(&10), "two items refine into 11: the first in table order counts");
    assert_eq!(tables.refined_from.get(&12), Some(&11));
    assert_eq!(tables.refined_from.get(&10), None);
}

#[test]
fn an_item_is_found_through_the_range_of_its_base_item() {
    let tables = BootTables::decode(&boot_packet(&[item(100, 10)], &[], &[], &[])).unwrap();
    assert_eq!(tables.item(107).unwrap().vnum, 100);
    assert!(tables.item(110).is_none());
    assert!(tables.item(99).is_none());
}

#[test]
fn a_table_layout_mismatch_is_refused() {
    let mut packet = boot_packet(&[], &[], &[], &[]);
    packet[5] ^= 1; // the element size of the mob section
    assert!(matches!(BootTables::decode(&packet), Err(BootTablesError::ElementSize { section: "mobs", .. })));
}

#[test]
fn a_wrong_version_and_a_truncated_packet_are_refused() {
    let mut packet = boot_packet(&[], &[], &[], &[]);
    packet[4] = 5;
    assert!(matches!(BootTables::decode(&packet), Err(BootTablesError::Version(5))));
    let packet = boot_packet(&[item(11, 0)], &[], &[], &[]);
    assert!(matches!(BootTables::decode(&packet[..packet.len() / 2]), Err(BootTablesError::Truncated(_))));
}

#[test]
fn the_store_is_empty_until_a_boot_arrives() {
    let store = BootTableStore::default();
    assert!(store.current().is_none());
    store.publish(BootTables::default());
    assert!(store.current().is_some());
}

/// `docs/plans/apply-random.md`: every delivery is joined to the random bonus table this core read, and an item that
/// rolls from a group the table does not have is refused (the core stops instead of running with it).
#[test]
fn a_delivery_is_joined_to_the_random_bonus_table_and_refused_when_a_group_is_missing() {
    use hyunasf_protocol::apply_types::APPLY_RANDOM;
    use hyunasf_protocol::generated::tables::ItemApply;
    let values = vec!["5"; crate::item_apply_random::REFINE_LEVELS].join("\t");
    let store = BootTableStore::default();
    store.set_item_apply_random(ItemApplyRandomTable::parse(&format!("18\tAPPLY_MAX_HP\t1\t{values}")).unwrap());
    let rolling = |group: i32| ItemTable { applies: [ItemApply { kind: APPLY_RANDOM as u8, value: group }, ItemApply::default(), ItemApply::default()], ..item(360, 0) };

    let completed = store.complete(BootTables { items: [(360, rolling(18))].into(), ..BootTables::default() }).unwrap();
    assert_eq!(completed.item_apply_random.group_count(), 1);
    let refused = store.complete(BootTables { items: [(360, rolling(19))].into(), ..BootTables::default() }).unwrap_err();
    assert_eq!(refused, ItemApplyRandomError::MissingGroup { vnum: 360, group: 19 });
    assert_eq!(refused.to_string(), "item 360 rolls from group 19, which item_apply_random.txt does not have");
}
