//! Unit tests of `src/game/src/treasure_chests.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::constants::ITEM_FLAG_STACKABLE;
use hyunasf_protocol::generated::tables::{ItemIDRangeTable, ItemLimit, ItemTable, PlayerItem, PlayerTable};
use hyunasf_protocol::wire::FixedCString;

use super::*;

const CHEST: u32 = 50_011;
const POTION: u32 = 27_001;
const SWORD: u32 = 10;
const SLOT: Slot = (WINDOW_INVENTORY, 4);

const FILE: &str = "Group a\n{\nVnum 50011\n1 27001 5 30\n2 Sword 1 10\n3 mob 691 60\n4 27001 1 0\n6 27001 9 1000\n}\n\
    Group again\n{\nVnum 50011\n1 27001 99 1\n}\n\
    Group every\n{\nVnum 50187\nType PCT\n1 27001 2 100\n2 10 1 100\n3 10 1 50\n}\n\
    Group bonus\n{\nVnum 100000\ntype ATTR\n1 66 30\n}\n\
    Group odd\n{\nVnum 50012\n1 gone 1 1\n2 27001 x 1\n3 27001 1 2.5\n}\nGroup nameless\n{\n1 27001 1 1\n}\n";

fn resolve(name: &str) -> Option<u32> {
    match name {
        "Sword" => Some(SWORD),
        _ => name.parse().ok(),
    }
}

fn chests() -> TreasureChests {
    TreasureChests::parse(FILE, &resolve).0
}

fn item(vnum: u32, count: u32) -> Reward {
    Reward::Item { vnum, count }
}

#[test]
fn a_group_has_its_rows_up_to_the_first_missing_number() {
    let (chests, problems) = TreasureChests::parse(FILE, &resolve);
    let group = chests.group(CHEST).unwrap();
    assert_eq!(group.choice, Choice::One);
    assert_eq!(group.rows, [(item(POTION, 5), 30), (item(SWORD, 1), 10), (Reward::Monster { vnum: 691 }, 60)], "the first group counts, a row without a chance does not");
    assert_eq!(chests.group(50_187).unwrap().choice, Choice::EachByChance);
    assert!(chests.group(100_000).is_none(), "bonuses are no chest");
    assert_eq!(chests.group(50_012).unwrap().rows, [(item(POTION, 1), 2)], "a weight is read up to its point");
    assert_eq!((chests.len(), problems), (3, vec!["group 50012, row 1: unknown content gone".to_string(), "group 50012, row 2: not readable".into(), "a group without a vnum".into()]));
}

#[test]
fn a_plain_group_gives_one_row_by_its_weight() {
    let chests = chests();
    let mut random = fastrand::Rng::with_seed(7);
    let mut seen = [0u32; 3];
    for _ in 0..10_000 {
        let rewards = chests.group(CHEST).unwrap().roll(&mut random);
        assert_eq!(rewards.len(), 1);
        seen[match rewards[0] {
            Reward::Item { vnum: POTION, .. } => 0,
            Reward::Item { .. } => 1,
            Reward::Monster { .. } => 2,
        }] += 1;
    }
    let expected = [3_000, 1_000, 6_000];
    assert!(seen.iter().zip(expected).all(|(seen, expected)| seen.abs_diff(expected) < 250), "{seen:?}");
}

#[test]
fn a_percent_group_rolls_every_row_on_its_own() {
    let chests = chests();
    let mut random = fastrand::Rng::with_seed(7);
    let rolls: Vec<_> = (0..2_000).map(|_| chests.group(50_187).unwrap().roll(&mut random)).collect();
    assert!(rolls.iter().all(|rewards| rewards.starts_with(&[item(POTION, 2), item(SWORD, 1)])));
    assert!(rolls.iter().filter(|rewards| rewards.len() == 3).count().abs_diff(1_000) < 150);
}

fn tables() -> BootTables {
    let named = |vnum, name| ItemTable { vnum, size: 1, locale_name: FixedCString::from_text(name), ..ItemTable::default() };
    let chest = |vnum| ItemTable { kind: ITEM_GIFTBOX as u8, flags: ITEM_FLAG_STACKABLE, ..named(vnum, "Chest") };
    let mut late = chest(50_012);
    late.limits[0] = ItemLimit { kind: LIMIT_LEVEL as u8, value: 30 };
    let items = [chest(CHEST), chest(50_187), late, chest(50_013), ItemTable { flags: ITEM_FLAG_STACKABLE, ..named(POTION, "Potion") }, named(SWORD, "Blade")];
    BootTables { items: items.into_iter().map(|item| (item.vnum, item)).collect(), ..BootTables::default() }
}

fn player_with(vnum: u32, count: u32, tables: &BootTables) -> PlayerCharacter {
    let mut character = PlayerCharacter::new(1, PlayerTable { id: 7, level: 29, hp: 100, ..PlayerTable::default() }, 1);
    character.inventory.load(vec![PlayerItem { id: 1, window: SLOT.0, pos: SLOT.1, vnum, count, ..PlayerItem::default() }], Some(tables));
    character
}

fn open(character: &mut PlayerCharacter, chests: &TreasureChests, tables: &BootTables) -> OpenedChest {
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 100, max: 900, usable_item_id_min: 100 });
    open_chest(character, SLOT, chests, &ids, tables, &mut fastrand::Rng::with_seed(1))
}

fn shows(change: &ItemChange, text: &str) -> bool {
    change.packets.iter().any(|packet| packet.ends_with(text.as_bytes()))
}

#[test]
fn an_opened_chest_gives_its_contents_and_the_stack_shrinks() {
    let tables = tables();
    let mut character = player_with(50_187, 2, &tables);
    assert!(is_chest(&character, SLOT, &tables));
    let opened = open(&mut character, &chests(), &tables);
    assert_eq!(opened.rewards[..2], [item(POTION, 2), item(SWORD, 1)]);
    assert_eq!(character.inventory.get(SLOT).unwrap().count, 1);
    assert!(character.inventory.items().any(|item| (item.vnum, item.count) == (POTION, 2)));
    assert!(shows(&opened.change, "DropInfo 27001 2") && shows(&opened.change, "[LS;204;Potion;2]") && shows(&opened.change, "[LS;35;Blade]"));
    let last = open(&mut character, &chests(), &tables);
    assert!(character.inventory.get(SLOT).is_none());
    assert_eq!(last.change.destroys, [1]);
}

#[test]
fn a_monster_in_a_chest_is_left_to_the_world() {
    let tables = tables();
    let chests = TreasureChests::parse("Group m\n{\nVnum 50011\n1 mob 691 100\n}\n", &resolve).0;
    let mut character = player_with(CHEST, 1, &tables);
    let opened = open(&mut character, &chests, &tables);
    assert_eq!(opened.monsters().collect::<Vec<_>>(), [691]);
    assert!(shows(&opened.change, "[LS;1299]"));
    assert!(character.inventory.get(SLOT).is_none());
}

#[test]
fn a_chest_that_gives_nothing_stays() {
    let tables = tables();
    // Nobody described this one; the other is for level thirty; and the dead open none.
    let mut character = player_with(50_013, 1, &tables);
    let opened = open(&mut character, &chests(), &tables);
    assert!(opened.rewards.is_empty() && shows(&opened.change, "[LS;56]"));
    assert!(character.inventory.get(SLOT).is_some());

    let mut character = player_with(50_012, 1, &tables);
    assert_eq!(open(&mut character, &chests(), &tables).change.info_line, Some("[LS;1013]"));
    assert!(character.inventory.get(SLOT).is_some());

    let mut character = player_with(CHEST, 1, &tables);
    character.vitals.take_damage(1_000_000);
    let opened = open(&mut character, &chests(), &tables);
    assert!(opened.rewards.is_empty() && opened.change.packets.is_empty() && character.inventory.get(SLOT).is_some());
}

fn open_several(character: &mut PlayerCharacter, count: u32, chests: &TreasureChests, tables: &BootTables) -> OpenedChest {
    let ids = ItemIdAllocator::default();
    ids.set_range(&ItemIDRangeTable { min: 100, max: 900, usable_item_id_min: 100 });
    open_many(character, SLOT, count, chests, &ids, tables, &mut fastrand::Rng::with_seed(1))
}

fn carried(character: &PlayerCharacter, vnum: u32) -> u32 {
    character.inventory.items().filter(|item| item.vnum == vnum).map(|item| item.count).sum()
}

#[test]
fn many_chests_come_from_all_stacks_and_are_stored_once() {
    let tables = tables();
    let chests = TreasureChests::parse("Group p\n{\nVnum 50011\nType pct\n1 27001 2 100\n}\n", &resolve).0;
    let mut character = player_with(CHEST, 3, &tables);
    character.inventory.put(PlayerItem { id: 2, window: SLOT.0, pos: 9, vnum: CHEST, count: 4, ..PlayerItem::default() });
    let opened = open_several(&mut character, 5, &chests, &tables);
    assert_eq!((opened.opened, opened.rewards.len()), (5, 5));
    assert_eq!((carried(&character, CHEST), carried(&character, POTION)), (2, 10));
    assert_eq!(opened.change.destroys, [1], "the first stack is used up");
    let saves: Vec<_> = opened.change.saves.iter().map(|item| (item.vnum, item.count)).collect();
    assert_eq!(saves, [(CHEST, 2), (POTION, 10)], "every item is stored as it is in the end");
    assert_eq!(opened.change.packets.iter().filter(|packet| packet.ends_with(b"[LS;204;Potion;2]")).count(), 5);
}

#[test]
fn a_count_the_player_does_not_have_opens_none() {
    let tables = tables();
    let mut character = player_with(50_187, 3, &tables);
    for count in [0, 4, u32::MAX] {
        let opened = open_several(&mut character, count, &chests(), &tables);
        assert!(opened.opened == 0 && opened.change.packets.is_empty(), "{count}");
    }
    let mut rich = player_with(50_187, OPEN_AT_ONCE_LIMIT + 1, &tables);
    assert_eq!(open_several(&mut rich, OPEN_AT_ONCE_LIMIT + 1, &chests(), &tables).opened, 0);
    assert_eq!(open_several(&mut rich, OPEN_AT_ONCE_LIMIT, &chests(), &tables).opened, OPEN_AT_ONCE_LIMIT);
    assert_eq!(carried(&character, 50_187), 3);
}

#[test]
fn many_chests_keep_to_the_rules_of_one() {
    let tables = tables();
    let mut character = player_with(50_013, 3, &tables);
    assert!(shows(&open_several(&mut character, 3, &chests(), &tables).change, "[LS;56]"));
    assert_eq!(carried(&character, 50_013), 3, "a chest without contents stays");

    let mut character = player_with(50_012, 3, &tables);
    assert_eq!(open_several(&mut character, 3, &chests(), &tables).change.info_line, Some("[LS;1013]"));
    assert_eq!(carried(&character, 50_012), 3);

    let mut character = player_with(50_187, 3, &tables);
    character.vitals.take_damage(1_000_000);
    assert_eq!(open_several(&mut character, 3, &chests(), &tables).opened, 0);

    // Only the chests that gave something are gone.
    let halves = TreasureChests::parse("Group h\n{\nVnum 50011\nType pct\n1 27001 1 50\n}\n", &resolve).0;
    let mut character = player_with(CHEST, 100, &tables);
    let opened = open_several(&mut character, 100, &halves, &tables).opened;
    assert!((20..80).contains(&opened));
    assert_eq!((carried(&character, CHEST), carried(&character, POTION)), (100 - opened, opened));
}

/// (page, cell, vnum, count) of every entry.
fn entries_of(packet: &[u8]) -> Vec<(u8, u8, u32, u8)> {
    let mut input = packet;
    let header = ChestDropInfo::decode(&mut input).unwrap();
    assert_eq!((header.header, usize::from(header.size)), (222, packet.len()));
    std::iter::from_fn(|| (!input.is_empty()).then(|| ChestDropInfoTable::decode(&mut input).unwrap())).map(|entry| (entry.page_index, entry.slot_index, entry.item_vnum, entry.item_count)).collect()
}

#[test]
fn the_contents_are_laid_out_like_a_bag() {
    let mut tables = tables();
    tables.items.get_mut(&SWORD).unwrap().size = 3;
    let entries = |chests: &TreasureChests, vnum| entries_of(&contents_packet(vnum, chests, &tables));
    // The sword reaches down three rows; the monster is not shown.
    assert_eq!(entries(&chests(), CHEST), [(1, 0, POTION, 5), (1, 1, SWORD, 1)]);
    assert!(entries(&chests(), 50_013).is_empty(), "nobody described this one");

    // Fifteen swords fill three rows, the two rows below have no room for the next one but for potions.
    let rows: String = (1..=16).map(|number| format!("{number} 10 1 1\n")).chain(["17 27001 300 1\n".to_string()]).collect();
    let many = TreasureChests::parse(&format!("Group s\n{{\nVnum 50011\n{rows}}}\n"), &resolve).0;
    let entries = entries(&many, CHEST);
    assert_eq!(entries[14..], [(1, 14, SWORD, 1), (2, 0, SWORD, 1), (1, 45, POTION, 255)]);
}

#[test]
fn contents_beyond_the_last_page_are_not_shown() {
    let mut tables = tables();
    tables.items.get_mut(&SWORD).unwrap().size = 5;
    let rows: String = (1..=80).map(|number| format!("{number} 10 1 1\n")).collect();
    let chests = TreasureChests::parse(&format!("Group s\n{{\nVnum 50011\n{rows}}}\n"), &resolve).0;
    let entries = entries_of(&contents_packet(CHEST, &chests, &tables));
    assert_eq!((entries.len(), entries[74]), (75, (5, 14, SWORD, 1)));
}

/// The file of the server: every row is usable, and no chest can come out empty.
#[test]
fn the_chests_of_the_server_are_read_without_a_problem() {
    let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/server/locale/special_item_group.txt")).unwrap();
    let text: String = bytes.iter().map(|byte| char::from(*byte)).collect();
    let (chests, problems) = TreasureChests::parse(&text, &|name| name.parse().ok());
    assert_eq!(problems, Vec::<String>::new());
    assert!(chests.len() > 250);
    assert!(chests.groups.values().all(|group| match group.choice {
        Choice::One => !group.rows.is_empty(),
        Choice::EachByChance => group.rows.iter().any(|(_, chance)| *chance >= 100),
    }));
}
