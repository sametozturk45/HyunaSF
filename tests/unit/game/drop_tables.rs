//! Unit tests of `src/game/src/drop_tables.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::mob_test_support::mob;

fn resolve(name: &str) -> Option<u32> {
    match name {
        "Sword" => Some(11),
        other => other.parse().ok().filter(|vnum| *vnum < 100_000),
    }
}

const MOB_DROPS: &str = "Group r\r\n{\r\n\tMob\t102\r\n\tType\tdrop\r\n\t1\t30069\t1\t3\r\n\t2\tSword\t2\t100\r\n}\r\n\r\nGroup l\r\n{\r\n\tMob\t102\r\n\tType\tlimit\r\n\tlevel_limit\t40\r\n\t1\t30070\t1\t100\r\n}\r\n";

#[test]
fn the_files_are_read_into_groups_and_unknown_items_are_reported() {
    let (tables, skipped) = DropTables::parse(&format!("{MOB_DROPS}Group x\n{{\nMob 5\nType drop\n1 NoSuchItem 1 1\n}}\n"), "30001\t2.0\nSword\t0\nNoSuch\t1.0\n", &resolve);
    assert_eq!(tables.group_drops[&102], [DropEntry { vnum: 30069, count: 1, chance: 30_000 }, DropEntry { vnum: 11, count: 2, chance: 1_000_000 }]);
    assert_eq!((tables.level_drops[&102].minimum_killer_level, tables.level_drops[&102].entries.len()), (40, 1));
    assert_eq!(tables.etc_drops, [(30001, 20_000)].into());
    assert_eq!(skipped, ["NoSuchItem", "NoSuch"]);
}

#[test]
fn a_certain_drop_always_falls_and_a_level_group_waits_for_a_strong_killer() {
    let (tables, _) = DropTables::parse(MOB_DROPS, "", &resolve);
    let mut wolf = mob(102, 0, 100);
    wolf.level = 10;
    let mut random = fastrand::Rng::with_seed(1);
    // The sword has 100 percent: 1_000_000 * delta / 100 reaches the random range of four million only from a
    // delta of 400 percent, so it is a share of the kills, not all of them.
    let kills = 2_000;
    let swords = (0..kills).filter(|_| tables.roll_items(&wolf, 10, &mut random).iter().any(|drop| drop.vnum == 11)).count();
    assert!((350..=650).contains(&swords), "a quarter of 2000 kills, got {swords}");
    // The level group drops for a level 40 killer every time (100 percent of the million) and never for a level 39 one.
    assert!(tables.roll_items(&wolf, 40, &mut random).iter().any(|drop| drop.vnum == 30070));
    assert!(!tables.roll_items(&wolf, 39, &mut random).iter().any(|drop| drop.vnum == 30070));
}

#[test]
fn the_etc_drop_of_the_monster_table_needs_a_chance_in_the_etc_file() {
    let (tables, _) = DropTables::parse("", "70104\t100.0\n", &resolve);
    let mut wolf = mob(101, 0, 100);
    wolf.drop_item_vnum = 70104;
    let mut random = fastrand::Rng::with_seed(2);
    let drops = (0..1_000).filter(|_| !tables.roll_items(&wolf, 1, &mut random).is_empty()).count();
    assert!(drops > 150 && drops < 350, "a quarter of the kills: {drops}");
    wolf.drop_item_vnum = 99999; // not in the file: nothing
    assert!(tables.roll_items(&wolf, 1, &mut random).is_empty());
}

#[test]
fn the_level_difference_lowers_the_chance_for_a_much_stronger_killer() {
    let (tables, _) = DropTables::parse("", "70104\t100.0\n", &resolve);
    let mut wolf = mob(101, 0, 100);
    wolf.drop_item_vnum = 70104;
    wolf.level = 5;
    let mut random = fastrand::Rng::with_seed(3);
    let weak_kills = (0..5_000).filter(|_| !tables.roll_items(&wolf, 60, &mut random).is_empty()).count();
    assert!(weak_kills < 30, "a level 60 killer of a level 5 monster almost never gets a drop: {weak_kills}");
}

#[test]
fn gold_comes_in_one_to_three_piles_and_ten_now_and_then() {
    let mut pawn = mob(101, 0, 100);
    pawn.gold_min = 90;
    pawn.gold_max = 120;
    pawn.level = 10;
    let mut random = fastrand::Rng::with_seed(4);
    let mut dropped = 0;
    for _ in 0..4_000 {
        let piles = roll_gold(&pawn, 10, &mut random);
        if !piles.is_empty() {
            dropped += 1;
            assert!(piles.len() <= 10 && piles.iter().all(|pile| *pile >= 90 / 3 || piles.len() == 10), "{piles:?}");
        }
    }
    // A pawn drops gold 20 percent of the time.
    assert!((600..=1_000).contains(&dropped), "{dropped}");
    // A boss spills its gold.
    let mut boss = mob(2001, 0, 100);
    boss.rank = 4;
    boss.gold_min = 1_000;
    boss.gold_max = 1_000;
    boss.level = 30;
    let piles = (0..200).map(|_| roll_gold(&boss, 30, &mut random)).find(|piles| !piles.is_empty()).expect("a boss drops gold half of the time");
    assert!(piles.len() >= 25, "{} piles", piles.len());
}

#[test]
fn the_groups_of_a_monster_can_be_read_with_the_rule_each_is_rolled_by() {
    let kill_groups = "Group k\n{\nMob 102\nType kill\nkill_drop 50\n1 30071 1 3\n2 30072 2 7\n}\nGroup k2\n{\nMob 102\nType kill\nkill_drop 9\n1 30073 1 1\n}\nGroup o\n{\nMob 7\nType kill\nkill_drop 10\n1 30073 1 1\n}\n";
    let (tables, _) = DropTables::parse(&format!("{MOB_DROPS}{kill_groups}"), "70104\t2.0\n", &resolve);
    let groups = tables.groups_of(102);
    // The rules in the order of the rolls; the second kill group of a monster does not count.
    assert_eq!(groups.iter().map(|group| group.rule).collect::<Vec<_>>(), [DropRule::EachEntry, DropRule::OneEntry { kills_per_drop: 50, trigger_chance: 800 }, DropRule::MinimumKillerLevel(40)]);
    assert_eq!(groups[1].entries, [DropEntry { vnum: 30071, count: 1, chance: 3 }, DropEntry { vnum: 30072, count: 2, chance: 7 }]);
    assert!(tables.groups_of(8).is_empty());
    assert_eq!(tables.monsters_with_groups(), [7, 102].into());
    assert_eq!((tables.table_item_chance(70104), tables.table_item_chance(30001)), (Some(20_000), None));
}

#[test]
fn a_kill_group_falls_as_often_as_its_trigger_chance_says() {
    let (tables, _) = DropTables::parse("Group k\n{\nMob 102\nType kill\nkill_drop 1\n1 30071 1 1\n}\n", "", &resolve);
    let [DropGroup { rule: DropRule::OneEntry { trigger_chance, .. }, .. }] = tables.groups_of(102)[..] else { panic!("one kill group") };
    let mut wolf = mob(102, 0, 100);
    wolf.level = 10;
    let mut random = fastrand::Rng::with_seed(5);
    let kills = 100_000;
    let fallen = (0..kills).filter(|_| !tables.roll_items(&wolf, 10, &mut random).is_empty()).count() as f64;
    let expected = f64::from(trigger_chance) / f64::from(DROP_RANDOM_RANGE) * f64::from(kills);
    assert!((expected * 0.85..=expected * 1.2).contains(&fallen), "{fallen} of {expected}");
}
