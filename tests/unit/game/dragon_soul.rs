//! Unit tests of `src/game/src/dragon_soul.rs`; compiled into that module as its `tests` child.

use hyunasf_protocol::generated::tables::ItemLimit;

use super::*;

const DAY: i32 = 86_400;

fn table() -> DragonSoulTable {
    DragonSoulTable::parse(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/server/locale/dragon_soul_table.txt")).unwrap()).unwrap()
}

fn stone_proto(sub_type: u8) -> ItemTable {
    let mut proto = ItemTable { kind: ITEM_DS as u8, sub_type, size: 1, ..ItemTable::default() };
    proto.limits[0] = ItemLimit { kind: LIMIT_TIMER_BASED_ON_WEAR as u8, value: DAY };
    proto
}

fn material_proto(sub_type: u32) -> ItemTable {
    ItemTable { kind: ITEM_MATERIAL as u8, sub_type: sub_type as u8, size: 1, ..ItemTable::default() }
}

fn item(vnum: u32, window: u8, pos: u16) -> PlayerItem {
    PlayerItem { id: u32::from(pos) + 1, vnum, window, pos, count: 1, ..PlayerItem::default() }
}

/// Refines stones of the white type lying side by side, with enough gold.
fn merge_of(kind: RefineKind, vnums: &[u32], random: &mut fastrand::Rng) -> Result<RefineOutcome, RefineRefusal> {
    let proto = stone_proto(0);
    let items: Vec<PlayerItem> = vnums.iter().enumerate().map(|(place, vnum)| item(*vnum, inventory::WINDOW_DRAGON_SOUL, place as u16)).collect();
    let offerings: Vec<RefineOffering> = items.iter().map(|item| RefineOffering { item, proto: &proto }).collect();
    refine(kind, &offerings, 1_000_000, &table(), random)
}

#[test]
fn the_vnum_says_type_class_purity_and_level() {
    let identity = StoneIdentity::of_vnum(135_430);
    assert_eq!(identity, StoneIdentity { kind: 13, grade: 5, step: 4, strength: 3 });
    assert_eq!(identity.vnum(), 135_430);
}

#[test]
fn every_type_and_class_has_its_own_box_and_every_type_its_wear_cell() {
    assert_eq!(box_cells(&stone_proto(0), 110_000), Some(0..32));
    assert_eq!(box_cells(&stone_proto(2), 133_000), Some(480..512));
    assert_eq!(box_cells(&stone_proto(5), 165_000), Some(1120..1152));
    assert_eq!(box_cells(&material_proto(0), 110_000), None);
    assert_eq!(FIRST_WEAR_CELL, 32);
    assert_eq!((wear_cell(0, 5), wear_cell(1, 0)), (37, 38));
    assert_eq!([31, 32, 37, 38, 43, 44].map(deck_of_wear_cell), [None, Some(0), Some(0), Some(1), Some(1), None]);
}

#[test]
fn a_new_stone_is_full_and_has_the_bonuses_of_its_class() {
    let (table, mut random) = (table(), fastrand::Rng::with_seed(1));
    let mut rough = item(110_000, 5, 0);
    initialize(&mut rough, &stone_proto(0), &table, &mut random);
    assert_eq!(rough.sockets[SOCKET_REMAINING_SECONDS], DAY);
    assert_eq!(rough.attr.iter().filter(|bonus| bonus.kind != 0).count(), 1);
    assert_eq!(u32::from(rough.attr[0].kind), APPLY_INT);

    let mut counts = std::collections::BTreeSet::new();
    for _ in 0..200 {
        let mut mythic = item(115_000, 5, 0);
        initialize(&mut mythic, &stone_proto(0), &table, &mut random);
        assert!(mythic.attr[..3].iter().all(|bonus| bonus.kind != 0));
        let additional: Vec<u8> = mythic.attr[3..].iter().map(|bonus| bonus.kind).filter(|kind| *kind != 0).collect();
        let different: std::collections::BTreeSet<&u8> = additional.iter().collect();
        assert_eq!(different.len(), additional.len(), "no bonus twice");
        counts.insert(additional.len());
    }
    assert_eq!(counts.into_iter().collect::<Vec<_>>(), [0, 1, 2, 3]);
}

#[test]
fn a_higher_level_keeps_the_kinds_and_raises_the_values() {
    let table = table();
    let mut stone = item(114_400, 5, 0);
    let mut random = fastrand::Rng::with_seed(3);
    while stone.attr[3].kind == 0 {
        initialize(&mut stone, &stone_proto(0), &table, &mut random);
    }
    let raised = refreshed_bonuses(&stone.attr, 114_430, &table);
    for (before, after) in stone.attr.iter().zip(&raised) {
        assert_eq!(before.kind, after.kind);
        assert!(after.value >= before.value);
    }
    assert!(raised[3].value > stone.attr[3].value || raised[0].value > stone.attr[0].value);
    assert_eq!(refreshed_bonuses(&raised, 114_400, &table), stone.attr, "back down it is what it was");
}

#[test]
fn only_classes_with_additional_bonuses_can_change_them() {
    let (table, mut random) = (table(), fastrand::Rng::with_seed(1));
    assert!(changed_bonuses(110_000, &table, &mut random).is_none());
    assert!(changed_bonuses(115_000, &table, &mut random).is_some_and(|bonuses| bonuses[2].kind != 0));
}

#[test]
fn a_charge_never_fills_a_stone_beyond_its_full_time() {
    let proto = stone_proto(0);
    assert_eq!(seconds_gained(0, &proto, TimeCharge::Percent(50)), Some(DAY / 2));
    assert_eq!(seconds_gained(DAY - 10, &proto, TimeCharge::Seconds(30_000)), Some(10));
    assert_eq!(seconds_gained(DAY, &proto, TimeCharge::Percent(50)), None);
    assert_eq!(seconds_gained(0, &proto, TimeCharge::Percent(0)), None);
    assert_eq!(seconds_gained(0, &material_proto(0), TimeCharge::Percent(50)), None);
}

#[test]
fn a_drained_heart_carries_its_own_charge() {
    let mut proto = ItemTable { kind: ITEM_USE as u8, sub_type: USE_TIME_CHARGE_PER as u8, ..ItemTable::default() };
    proto.values[ITEM_VALUE_CHARGING_AMOUNT_IDX as usize] = 50;
    let mut heart = item(DRAGON_HEART_VNUM, 1, 0);
    heart.sockets[SOCKET_CHARGE] = 15;
    assert_eq!(time_charge(&heart, &proto), Some(TimeCharge::Percent(15)));
    assert_eq!(time_charge(&item(100_001, 1, 0), &proto), Some(TimeCharge::Percent(50)));
    assert_eq!(time_charge(&heart, &material_proto(0)), None);
}

#[test]
fn two_stones_of_a_class_become_one_of_that_class_or_a_better_one() {
    let mut random = fastrand::Rng::with_seed(5);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..100 {
        let outcome = merge_of(RefineKind::Grade, &[110_210, 110_000], &mut random).unwrap();
        let result = outcome.result.unwrap();
        assert_eq!((outcome.fee, outcome.used.len(), result.bonuses), (30_000, 2, None));
        assert_eq!(outcome.has_succeeded, result.vnum != 110_000);
        seen.insert(result.vnum);
    }
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), [110_000, 111_000], "purity and level start anew");
}

#[test]
fn a_purity_refine_needs_equal_purities() {
    let mut random = fastrand::Rng::with_seed(5);
    let refusal = merge_of(RefineKind::Step, &[111_100, 111_200], &mut random).unwrap_err();
    assert_eq!(refusal, RefineRefusal { line: Some("[LS;1084]"), answer: DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL, item: Some((5, 1)) });
    let result = merge_of(RefineKind::Step, &[111_100, 111_130], &mut random).unwrap().result.unwrap().vnum;
    assert!([111_100, 111_200].contains(&result));
}

#[test]
fn what_does_not_fit_is_refused_and_nothing_is_used() {
    let mut random = fastrand::Rng::with_seed(5);
    let answer = |kind, vnums: &[u32], random: &mut fastrand::Rng| merge_of(kind, vnums, random).unwrap_err().answer;
    assert_eq!(answer(RefineKind::Grade, &[], &mut random), DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MATERIAL);
    assert_eq!(answer(RefineKind::Grade, &[110_000], &mut random), DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MATERIAL);
    assert_eq!(answer(RefineKind::Grade, &[110_000; 3], &mut random), DS_SUB_HEADER_REFINE_FAIL_TOO_MUCH_MATERIAL);
    assert_eq!(answer(RefineKind::Grade, &[115_000; 2], &mut random), DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL);
    assert_eq!(answer(RefineKind::Grade, &[110_000, 111_000], &mut random), DS_SUB_HEADER_REFINE_FAIL_INVALID_MATERIAL);

    let proto = stone_proto(0);
    let (worn, lying) = (item(110_000, inventory::WINDOW_EQUIPMENT, 32), item(110_000, inventory::WINDOW_DRAGON_SOUL, 1));
    let offerings = [RefineOffering { item: &worn, proto: &proto }, RefineOffering { item: &lying, proto: &proto }];
    assert_eq!(refine(RefineKind::Step, &offerings, 1_000_000, &table(), &mut random).unwrap_err().item, Some((2, 32)));
    let offerings = [RefineOffering { item: &lying, proto: &proto }; 2];
    assert_eq!(refine(RefineKind::Step, &offerings, 19_999, &table(), &mut random).unwrap_err().answer, DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MONEY);
}

#[test]
fn a_level_refine_raises_or_lowers_by_one_and_can_destroy_a_stone_without_level() {
    let (table, stone, mut random) = (table(), stone_proto(0), fastrand::Rng::with_seed(9));
    let normal = material_proto(MATERIAL_DS_REFINE_NORMAL);
    let powder = item(100_300, 1, 0);
    let mut results = std::collections::BTreeSet::new();
    for _ in 0..200 {
        let white = item(115_430, 5, 1);
        let offerings = [RefineOffering { item: &powder, proto: &normal }, RefineOffering { item: &white, proto: &stone }];
        let outcome = refine(RefineKind::Strength, &offerings, 10_000, &table, &mut random).unwrap();
        assert_eq!(outcome.fee, 10_000);
        let result = outcome.result.unwrap();
        assert!(result.bonuses.is_some(), "the stone stays the same one");
        assert_eq!(outcome.has_succeeded, result.vnum == 115_440);
        results.insert(result.vnum);
    }
    assert_eq!(results.into_iter().collect::<Vec<_>>(), [115_420, 115_440]);
    // The highest level the table knows a weight for.
    let best = item(115_460, 5, 1);
    let offerings = [RefineOffering { item: &powder, proto: &normal }, RefineOffering { item: &best, proto: &stone }];
    assert_eq!(refine(RefineKind::Strength, &offerings, 10_000, &table, &mut random).unwrap_err().answer, DS_SUB_HEADER_REFINE_FAIL_MAX_REFINE);
    let offerings = [RefineOffering { item: &powder, proto: &normal }];
    assert_eq!(refine(RefineKind::Strength, &offerings, 10_000, &table, &mut random).unwrap_err().answer, DS_SUB_HEADER_REFINE_FAIL_NOT_ENOUGH_MATERIAL);
}

#[test]
fn draws_follow_the_weights_and_never_take_a_place_without_one() {
    let mut random = fastrand::Rng::with_seed(2);
    assert!((0..500).all(|_| gamble(&[0.0, 1.0, 0.0], &mut random) == Some(1)));
    assert_eq!(gamble(&[0.0, 0.0], &mut random), None);
}

#[test]
fn a_window_request_counts_an_item_once_and_skips_empty_places() {
    let mut packet = ClientDragonSoulRefine { sub_type: DS_SUB_HEADER_DO_REFINE_STEP as u8, ..ClientDragonSoulRefine::default() };
    packet.item_grid.fill(ItemPos { window_type: WINDOW_INVENTORY, cell: u16::MAX });
    packet.item_grid[0] = ItemPos { window_type: 5, cell: 7 };
    packet.item_grid[4] = ItemPos { window_type: 5, cell: 7 };
    packet.item_grid[9] = ItemPos { window_type: 5, cell: 2000 };
    assert_eq!(window_request(&packet), Some(RefineWindowRequest::Refine(RefineKind::Step, vec![(5, 7)])));
    packet.sub_type = DS_SUB_HEADER_CLOSE as u8;
    assert_eq!(window_request(&packet), Some(RefineWindowRequest::Close));
    packet.sub_type = 99;
    assert_eq!(window_request(&packet), None);
}
