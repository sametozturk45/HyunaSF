//! Unit tests of `src/game/src/spawn_rules.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_ranged_line_becomes_an_area_around_the_centre() {
    let (rules, skipped) = parse_spawn_file("r\t751\t311\t10\t10\t0\t0\t5s\t100\t1\t101\r\n", (1_000_000, 2_000_000));
    assert!(skipped.is_empty());
    assert_eq!(rules.len(), 1);
    let rule = &rules[0];
    assert_eq!(rule.kind, SpawnKind::GroupGroup);
    assert_eq!(rule.area, SpawnArea { min_x: 1_074_100, min_y: 2_030_100, max_x: 1_076_100, max_y: 2_032_100 });
    assert_eq!((rule.respawn_seconds, rule.percent, rule.count, rule.vnum), (5, 100, 1, 101));
    assert_eq!(rule.facing_degrees, None);
    assert!(!rule.aggressive);
}

#[test]
fn a_zero_size_places_the_monster_on_the_exact_spot_with_a_fixed_facing() {
    let (rules, _) = parse_spawn_file("m\t622\t556\t0\t0\t0\t3\t1m\t100\t1\t20300", (0, 0));
    assert!(rules[0].area.is_point());
    assert_eq!(rules[0].area.center(), (62_200, 55_600));
    assert_eq!(rules[0].facing_degrees, Some(90));
    assert_eq!(rules[0].respawn_seconds, 60);
}

#[test]
fn the_aggressive_suffix_comments_and_bad_lines_are_handled() {
    let text = "//type cx cy\n\nga\t1\t1\t1\t1\t0\t0\t1h30m\t100\t2\t317\nx\t1\t1\nq\t1\t1\t1\t1\t0\t0\t1s\t100\t1\t1\n";
    let (rules, skipped) = parse_spawn_file(text, (0, 0));
    assert_eq!(rules.len(), 1);
    assert!(rules[0].aggressive);
    assert_eq!(rules[0].kind, SpawnKind::Group);
    assert_eq!(rules[0].respawn_seconds, 5_400);
    assert_eq!(skipped.len(), 2);
}

#[test]
fn groups_list_the_leader_first_and_group_groups_their_choices() {
    let mut groups = MobGroups::default();
    groups.parse_groups("Group\tWolves\r\n{\r\n\tLeader\tWolf\t102\r\n\tVnum\t103\r\n\t1\tWolf\t102\r\n\t2\tWolf\t2101\r\n}\r\n");
    groups.parse_group_groups("Group\ta1_01\n{\n\tVnum\t101\n\t1\t101\t1\n\t2\t171\t1\n}\n");
    assert_eq!(groups.members_of(103), Some(&[102, 102, 2101][..]));
    assert_eq!(groups.choices_of(101), Some(&[101, 171][..]));
    assert_eq!(groups.members_of(999), None);
    assert_eq!(groups.group_count(), 1);
}

/// A vnum defined twice keeps its first definition, as the original server does.
#[test]
fn repeated_group_vnums_keep_the_first_definition() {
    let mut groups = MobGroups::default();
    groups.parse_groups("Group\tFirst\n{\n\tLeader\tWolf\t102\n\tVnum\t103\n}\nGroup\tSecond\n{\n\tLeader\tBoar\t108\n\tVnum\t103\n}\n");
    groups.parse_group_groups("Group\tfirst\n{\n\tVnum\t101\n\t1\t101\t1\n}\nGroup\tsecond\n{\n\tVnum\t101\n\t1\t171\t1\n}\n");
    assert_eq!(groups.members_of(103), Some(&[102][..]));
    assert_eq!(groups.choices_of(101), Some(&[101][..]));
    assert_eq!(groups.group_count(), 1);
}

#[test]
fn durations_combine_units() {
    assert_eq!(parse_duration_seconds("1000s"), Some(1000));
    assert_eq!(parse_duration_seconds("2h"), Some(7200));
    assert_eq!(parse_duration_seconds("45"), Some(45));
    assert_eq!(parse_duration_seconds("5x"), None);
}

#[test]
fn every_group_of_the_shipped_files_is_read_and_can_be_chosen() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/server/locale");
    let read = |name: &str| String::from_utf8_lossy(&std::fs::read(folder.join(name)).unwrap()).into_owned();
    let mut groups = MobGroups::default();
    groups.parse_groups(&read("group.txt"));
    groups.parse_group_groups(&read("group_group.txt"));
    assert_eq!(groups.group_count(), 838);
    // The leader has a name of two words.
    assert_eq!(groups.members_of(171), Some(&[171, 171, 171][..]));
    let missing: Vec<u32> = groups.group_groups.values().flatten().copied().filter(|group| groups.members_of(*group).is_none()).collect();
    assert_eq!(missing, Vec::<u32>::new());
}
