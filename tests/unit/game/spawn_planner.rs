//! Unit tests of `src/game/src/spawn_planner.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::mob_test_support::catalog;
use crate::spawn_rules::parse_spawn_file;

#[test]
fn a_monster_rule_spawns_count_monsters_inside_the_area() {
    let (rules, _) = parse_spawn_file("m\t100\t100\t10\t10\t0\t0\t5s\t100\t4\t101", (0, 0));
    let (planned, unknown) = plan_spawns(&rules, &MobGroups::default(), &catalog(), &mut fastrand::Rng::with_seed(1));
    assert!(unknown.is_empty());
    assert_eq!(planned.len(), 4);
    assert!(planned.iter().all(|spawn| (9_000..=11_000).contains(&spawn.x) && (9_000..=11_000).contains(&spawn.y) && spawn.group_slot.is_none()));
}

#[test]
fn groups_spawn_every_member_as_one_group_in_a_chain_and_unknown_vnums_are_reported() {
    let mut groups = MobGroups::default();
    groups.parse_groups("Group g\n{\nLeader w 101\nVnum 7\n1 w 102\n2 w 555\n3 w 102\n}\n");
    let (rules, _) = parse_spawn_file("g\t50\t50\t0\t0\t0\t0\t5s\t100\t2\t7", (0, 0));
    let (planned, unknown) = plan_spawns(&rules, &groups, &catalog(), &mut fastrand::Rng::with_seed(2));
    assert_eq!(planned.iter().map(|spawn| spawn.vnum).collect::<Vec<_>>(), [101, 102, 102, 101, 102, 102]);
    assert_eq!((planned[0].x, planned[0].y), (5_000, 5_000), "the leader stands on the spot");
    assert_eq!(unknown, [555]);
    // Every member stands 300..500 units (per side) from the one before it.
    for pair in planned[..3].windows(2) {
        assert!((pair[1].x - pair[0].x).abs() <= 500 && (pair[1].y - pair[0].y).abs() <= 500, "{pair:?}");
    }
    // The two groups of the rule are two different groups; the first member is the master.
    assert_eq!(planned[0].group_slot, planned[1].group_slot);
    assert_ne!(planned[0].group_slot, planned[3].group_slot);
    assert_eq!(planned.iter().map(|spawn| spawn.group_order).collect::<Vec<_>>(), [0, 1, 3, 0, 1, 3], "the position in the group definition (the unknown member 2 is skipped)");
}

#[test]
fn the_percent_column_is_ignored_like_in_the_original() {
    let (rules, _) = parse_spawn_file("m\t1\t1\t0\t0\t0\t0\t5s\t0\t3\t101\nm\t1\t1\t0\t0\t0\t0\t5s\t5000\t2\t101", (0, 0));
    let (planned, _) = plan_spawns(&rules, &MobGroups::default(), &catalog(), &mut fastrand::Rng::with_seed(3));
    assert_eq!(planned.len(), 5, "0 percent and 5000 percent both spawn");
}

#[test]
fn a_comeback_stands_somewhere_else_in_the_area() {
    let (rules, _) = parse_spawn_file("m\t100\t100\t50\t50\t0\t0\t5s\t100\t1\t101", (0, 0));
    let (planned, _) = plan_spawns(&rules, &MobGroups::default(), &catalog(), &mut fastrand::Rng::with_seed(4));
    let mut random = fastrand::Rng::with_seed(5);
    let places: std::collections::HashSet<(i32, i32)> = (0..10).map(|_| planned[0].relocated(&mut random)).map(|spawn| (spawn.x, spawn.y)).collect();
    assert!(places.len() > 1);
    assert!(places.iter().all(|(x, y)| (5_000..=15_000).contains(x) && (5_000..=15_000).contains(y)));
}
