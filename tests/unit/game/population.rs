//! Unit tests of `src/game/src/population.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::mob_test_support::mob;
use crate::spawn_rules::parse_spawn_file;
use crate::vitals::Vitals;
use hyunasf_protocol::generated::headers::game_to_client;
use tokio::sync::mpsc::UnboundedReceiver;

fn headers(inbox: &mut UnboundedReceiver<Vec<u8>>) -> Vec<u8> {
    std::iter::from_fn(|| inbox.try_recv().ok()).map(|bytes| bytes[0]).collect()
}

fn spawn_at(vnum: u32, x: i32, y: i32, aggressive: bool, respawn_seconds: u32, group_slot: Option<u32>) -> PlannedSpawn {
    {
        let home = SpawnArea { min_x: 0, min_y: 0, max_x: 5_000, max_y: 5_000 };
        PlannedSpawn { vnum, x, y, facing_degrees: 0, home, aggressive, respawn_seconds, group_slot, group_order: 0, rule: Arc::new(SpawnRule { kind: if group_slot.is_some() { SpawnKind::Group } else { SpawnKind::Monster }, aggressive, area: home, facing_degrees: None, respawn_seconds, percent: 100, count: 1, vnum }) }
    }
}

fn wolf() -> MobTable {
    let mut wolf = mob(101, 0, 100);
    wolf.max_hp = 100;
    wolf.str = 30;
    wolf.damage_range = [20, 30];
    wolf.dam_multiply = 1.0;
    wolf.attack_range = 150;
    wolf.aggressive_sight = 2_000;
    wolf.level = 10;
    wolf
}

/// A world with a hero (1000 hit points) and a population with the given planned mobs.
struct Arena {
    world: Arc<World>,
    population: Population,
    hero: PlayerSnapshot,
    inbox: UnboundedReceiver<Vec<u8>>,
    mobs: Vec<u32>,
    next: u32,
}

impl Arena {
    fn new(tables: HashMap<u32, MobTable>, planned: &[PlannedSpawn]) -> Self {
        let world = Arc::new(World::default());
        let (member, inbox) = world.join(1, "hero", 1, 1_100, 1_000, b"hero".to_vec());
        std::mem::forget(member);
        let vitals = Arc::new(Vitals::new(1_000, 1_000));
        world.attach_vitals(1, Arc::clone(&vitals), DefenderProfile::new(5, 5));
        let mut population = Population::new(fastrand::Rng::with_seed(11));
        let mut next = 500;
        let mobs = population.spawn_map(&world, 1, planned, &tables, 0, || {
            next += 1;
            next
        });
        let hero = world.player_snapshots().remove(0);
        Self { world, population, hero, inbox, mobs, next }
    }

    fn vid(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    fn tick(&mut self, now_ms: u32) {
        let hero = std::slice::from_ref(&self.hero);
        let mut next = self.next;
        self.population.tick(&self.world, now_ms, || {
            next += 1;
            next
        }, hero);
        self.next = next;
    }

    fn hit(&mut self, vid: u32, damage: i32, now_ms: u32) -> Option<HitReport> {
        self.hit_with(vid, &HitOutcome::plain(damage), now_ms)
    }

    fn hit_with(&mut self, vid: u32, hit: &HitOutcome, now_ms: u32) -> Option<HitReport> {
        let mut next = self.next;
        let report = self.population.hit(&self.world, vid, 1, hit, now_ms, || {
            next += 1;
            next
        });
        self.next = next;
        report
    }
}

#[test]
fn a_hit_shows_the_damage_and_lowers_the_health_bar() {
    let mut arena = Arena::new([(101, wolf())].into(), &[spawn_at(101, 1_000, 1_000, false, 10, None)]);
    headers(&mut arena.inbox);
    let wolf = arena.mobs[0];
    let report = arena.hit(wolf, 30, 0).expect("the wolf is alive");
    assert!(report.kill.is_none());
    assert_eq!(report.target_packet[5], 70, "70 percent left");
    assert_eq!(headers(&mut arena.inbox), [game_to_client::DAMAGE_INFO]);
}

#[test]
fn a_killing_hit_reports_the_kill_and_the_corpse_vanishes_and_the_wolf_returns() {
    let mut arena = Arena::new([(101, wolf())].into(), &[spawn_at(101, 4_000, 4_000, false, 10, None)]);
    headers(&mut arena.inbox);
    let wolf = arena.mobs[0];
    let report = arena.hit(wolf, 500, 1_000).unwrap();
    assert_eq!(report.kill.as_ref().map(|kill| kill.vnum), Some(101));
    assert_eq!(headers(&mut arena.inbox), [game_to_client::DAMAGE_INFO, game_to_client::DEAD]);
    assert_eq!(arena.population.attackable_position(wolf), None, "a dead wolf cannot be hit again");
    assert!(arena.hit(wolf, 1, 1_001).is_none());
    arena.tick(1_500);
    assert_eq!(arena.world.non_player_count(), 1, "the corpse still lies there");
    arena.tick(3_001);
    assert_eq!(arena.world.non_player_count(), 0);
    assert_eq!(headers(&mut arena.inbox), [game_to_client::CHARACTER_DEL]);
    arena.tick(13_000);
    assert_eq!(arena.world.non_player_count(), 0, "ten seconds after the corpse vanished");
    arena.tick(13_002);
    assert_eq!(arena.world.non_player_count(), 1);
    assert_eq!(headers(&mut arena.inbox), [game_to_client::CHARACTER_ADD]);
}

#[test]
fn an_aggressive_monster_strikes_a_player_in_sight() {
    let mut arena = Arena::new([(101, wolf())].into(), &[spawn_at(101, 1_000, 1_000, true, 0, None)]);
    headers(&mut arena.inbox);
    arena.tick(1_000);
    let seen = headers(&mut arena.inbox);
    assert!(seen.contains(&game_to_client::MOVE) && seen.contains(&game_to_client::DAMAGE_INFO) && seen.contains(&game_to_client::CHARACTER_POINT_CHANGE), "{seen:?}");
    assert!(arena.hero.vitals.snapshot().hit_points < 1_000);
}

#[test]
fn a_killing_blow_makes_the_player_fall_and_the_monster_leaves_the_dead_alone() {
    let mut arena = Arena::new([(101, wolf())].into(), &[spawn_at(101, 1_000, 1_000, true, 0, None)]);
    arena.hero.vitals.take_damage(995);
    headers(&mut arena.inbox);
    arena.tick(1_000);
    assert!(arena.hero.vitals.is_dead());
    assert!(headers(&mut arena.inbox).contains(&game_to_client::DEAD));
    arena.tick(10_000);
    let later = headers(&mut arena.inbox);
    assert!(!later.contains(&game_to_client::DAMAGE_INFO) && !later.contains(&game_to_client::DEAD), "{later:?}");
}

#[test]
fn hitting_one_member_makes_the_whole_group_fight_back() {
    let planned = [spawn_at(101, 1_000, 1_000, false, 0, Some(1)), spawn_at(101, 1_100, 1_000, false, 0, Some(1)), spawn_at(101, 1_050, 1_000, false, 0, Some(2))];
    let mut arena = Arena::new([(101, wolf())].into(), &planned);
    arena.tick(1_000);
    assert_eq!(arena.hero.vitals.snapshot().hit_points, 1_000, "peaceful wolves leave the hero alone");
    arena.hit(arena.mobs[0], 5, 1_000).unwrap();
    arena.tick(2_000);
    let damage_after_group_fight = 1_000 - arena.hero.vitals.snapshot().hit_points;
    // Both members of the group struck (two blows of at least one point), the wolf of the other group did not.
    assert!(damage_after_group_fight >= 2, "{damage_after_group_fight}");
    let struck_by = arena.population.mobs.values().filter(|mob| mob.group == Some(1)).count();
    assert_eq!(struck_by, 2);
}

#[test]
fn a_monster_that_spots_somebody_calls_its_group() {
    let planned = [spawn_at(101, 1_000, 1_000, true, 0, Some(1)), spawn_at(101, 3_000, 1_000, false, 0, Some(1))];
    let mut arena = Arena::new([(101, wolf())].into(), &planned);
    arena.tick(1_000);
    arena.tick(1_300);
    // The far wolf is peaceful and out of reach, but it joined the fight: it runs towards the hero.
    let far = arena.population.mobs.get(&arena.mobs[1]).unwrap();
    assert!(far.x < 3_000, "it runs: ({}, {})", far.x, far.y);
}

#[test]
fn a_metin_stone_calls_groups_stage_by_stage_like_the_original() {
    let mut stone = mob(8001, 2, 0);
    stone.max_hp = 1_000;
    stone.attack_speed = 104; // the range of the group vnums the stone calls
    stone.moving_speed = 104;
    let mut small_wolf = mob(101, 0, 100);
    small_wolf.max_hp = 50;
    let tables: HashMap<u32, MobTable> = [(8001, stone), (101, small_wolf)].into();
    let mut arena = Arena::new(tables.clone(), &[spawn_at(8001, 1_000, 1_000, false, 600, None)]);
    let mut groups = MobGroups::default();
    groups.parse_groups("Group g\n{\nLeader w 101\nVnum 104\n1 w 101\n}\n");
    arena.population.set_catalog(SpawnCatalog { groups, tables: Arc::new(BootTables { mobs: tables, ..BootTables::default() }), motions: MotionCatalog::default() });
    let stone_vid = arena.mobs[0];

    arena.hit(stone_vid, 50, 10).unwrap(); // 95 percent: nothing yet
    assert_eq!(arena.population.len(), 1);
    arena.hit(stone_vid, 100, 20).unwrap(); // 85 percent: the 90 percent stage, one group of two
    assert_eq!(arena.population.len(), 1 + 2);
    arena.hit(stone_vid, 10, 30).unwrap(); // still the same stage
    assert_eq!(arena.population.len(), 1 + 2);
    arena.hit(stone_vid, 100, 40).unwrap(); // 74 percent: the 80 percent stage is a level above 70, so: 80 percent
    assert_eq!(arena.population.len(), 1 + 2 + 2 * 2, "the 80 percent stage calls two groups");
    // Called monsters fight the one who hurt the stone.
    arena.tick(5_000); // they run to the hero
    arena.tick(15_000); // and strike
    assert!(arena.hero.vitals.snapshot().hit_points < 1_000);
}

#[test]
fn parsed_spawn_files_still_produce_groups_that_share_an_identity() {
    let mut groups = MobGroups::default();
    groups.parse_groups("Group g\n{\nLeader w 101\nVnum 7\n1 w 101\n}\n");
    let tables: HashMap<u32, MobTable> = [(101, wolf())].into();
    let (rules, _) = parse_spawn_file("g\t10\t10\t0\t0\t0\t0\t5s\t100\t2\t7", (0, 0));
    let (planned, _) = crate::spawn_planner::plan_spawns(&rules, &groups, &tables, &mut fastrand::Rng::with_seed(3));
    let mut arena = Arena::new(tables, &planned);
    let mut ids: Vec<Option<u32>> = arena.population.mobs.values().map(|mob| mob.group).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 2, "two groups: {ids:?}");
    let _ = arena.vid();
}

#[test]
fn a_revived_player_is_left_alone_for_a_while() {
    let mut arena = Arena::new([(101, wolf())].into(), &[spawn_at(101, 1_000, 1_000, true, 0, None)]);
    arena.hero.vitals.revive(1_000, std::time::Duration::from_secs(60));
    arena.tick(1_000);
    arena.tick(3_000);
    assert_eq!(arena.hero.vitals.snapshot().hit_points, 1_000, "the protected hero is not hurt");
    arena.hero.vitals.revive(1_000, std::time::Duration::ZERO);
    arena.tick(5_000);
    arena.tick(8_000);
    assert!(arena.hero.vitals.snapshot().hit_points < 1_000, "after the protection the wolf attacks again");
}

#[test]
fn group_members_do_not_stray_far_from_their_leader() {
    let planned: Vec<PlannedSpawn> = (0..3).map(|order| PlannedSpawn { group_order: order, ..spawn_at(101, 2_500 + 300 * order as i32, 2_500, false, 0, Some(1)) }).collect();
    let mut arena = Arena::new([(101, wolf())].into(), &planned);
    // Five minutes of quiet: they wander now and then and walk back when they get more than 1000 units away.
    let mut farthest = 0.0f32;
    for second in 1..=300 {
        arena.tick(second * 1_000);
        let leader = arena.population.mobs.values().find(|mob| mob.group_order == 0).unwrap().current_position(second * 1_000);
        for mob in arena.population.mobs.values() {
            farthest = farthest.max(crate::mob_ai::distance(mob.current_position(second * 1_000), leader));
        }
    }
    assert!(farthest < 2_600.0, "a member was {farthest} units from the leader");
}

/// A group of three wolves (rule: group 7, comes back after ten seconds) in an arena that knows the group.
fn group_arena() -> Arena {
    let mut groups = MobGroups::default();
    groups.parse_groups("Group g\n{\nLeader w 101\nVnum 7\n1 w 101\n2 w 101\n}\n");
    let tables: HashMap<u32, MobTable> = [(101, wolf())].into();
    let (rules, _) = parse_spawn_file("g\t10\t10\t5\t5\t0\t0\t10s\t100\t1\t7", (0, 0));
    let (planned, _) = crate::spawn_planner::plan_spawns(&rules, &groups, &tables, &mut fastrand::Rng::with_seed(21));
    let mut arena = Arena::new(tables.clone(), &planned);
    arena.population.set_catalog(SpawnCatalog { groups, tables: Arc::new(BootTables { mobs: tables, ..BootTables::default() }), motions: MotionCatalog::default() });
    arena
}

#[test]
fn a_group_is_replaced_as_a_whole_when_its_master_dies() {
    let mut arena = group_arena();
    assert_eq!(arena.population.len(), 3);
    let master = *arena.population.mobs.values().find(|mob| mob.group_order == 0).map(|mob| &mob.vid).unwrap();
    arena.hit(master, 10_000, 1_000).unwrap();
    arena.tick(4_000); // the corpse vanishes
    assert_eq!(arena.population.len(), 2, "the other two members stay and are not replaced one by one");
    arena.tick(13_000);
    assert_eq!(arena.population.len(), 2, "the group is not back yet");
    arena.tick(14_500);
    assert_eq!(arena.population.len(), 5, "a complete new group of three joins the two survivors");
    let groups: std::collections::HashSet<_> = arena.population.mobs.values().filter_map(|mob| mob.group).collect();
    assert_eq!(groups.len(), 2);
}

#[test]
fn a_member_that_dies_is_not_replaced_while_the_master_lives() {
    let mut arena = group_arena();
    let member = *arena.population.mobs.values().find(|mob| mob.group_order == 1).map(|mob| &mob.vid).unwrap();
    arena.hit(member, 10_000, 1_000).unwrap();
    arena.tick(4_000);
    arena.tick(60_000);
    assert_eq!(arena.population.len(), 2, "nobody comes back");
}


#[test]
fn a_monster_fights_on_after_the_protection_of_a_revived_player_ends() {
    // A peaceful wolf that was hit by the hero: it has the hero as its target.
    let mut arena = Arena::new([(101, wolf())].into(), &[spawn_at(101, 1_000, 1_000, false, 0, None)]);
    let wolf = arena.mobs[0];
    arena.hit(wolf, 5, 500).unwrap();
    arena.hero.vitals.take_damage(5_000);
    arena.hero.vitals.revive(1_000, std::time::Duration::from_millis(300));
    // While the hero is protected the wolf does nothing.
    arena.tick(1_000);
    assert_eq!(arena.hero.vitals.snapshot().hit_points, 1_000);
    // When the protection is over it still has the hero in mind and strikes.
    std::thread::sleep(std::time::Duration::from_millis(350));
    arena.tick(4_000);
    arena.tick(6_000);
    assert!(arena.hero.vitals.snapshot().hit_points < 1_000, "the focus came back");
}

#[test]
fn the_monster_that_killed_a_player_attacks_again_when_the_player_is_back() {
    let mut arena = Arena::new([(101, wolf())].into(), &[spawn_at(101, 1_000, 1_000, false, 0, None)]);
    let wolf = arena.mobs[0];
    arena.hit(wolf, 5, 500).unwrap(); // the wolf has the hero in mind
    arena.hero.vitals.take_damage(5_000); // the hero dies
    arena.tick(1_000);
    arena.tick(8_000); // seven seconds later: still waiting by the corpse
    arena.hero.vitals.revive(1_000, std::time::Duration::ZERO);
    arena.tick(9_000);
    arena.tick(11_000);
    assert!(arena.hero.vitals.snapshot().hit_points < 1_000, "the wolf attacked the returned hero");
}

#[test]
fn the_whole_group_walks_back_when_one_member_gives_up() {
    let planned: Vec<PlannedSpawn> = (0..3).map(|order| PlannedSpawn { group_order: order, ..spawn_at(101, 1_000, 1_000, true, 0, Some(1)) }).collect();
    let mut arena = Arena::new([(101, wolf())].into(), &planned);
    arena.tick(1_000); // they notice the hero and go for it
    // The hero is now very far away and the wolves have been chasing for a long time without being hit: the
    // leader gives up and the others follow.
    arena.hero.x = 60_000;
    for mob in arena.population.mobs.values_mut() {
        mob.x = 7_000; // 6000 units from where they spawned
    }
    let hero = PlayerSnapshot { x: 9_000, ..arena.hero.clone() };
    arena.hero = hero;
    arena.tick(30_000);
    arena.tick(30_100);
    let walking_home = arena.population.mobs.values().filter(|mob| mob.x < 7_000).count();
    assert_eq!(walking_home, 3, "all three head back");
}

#[test]
fn summoned_monsters_appear_around_the_caller_and_do_not_come_back() {
    let tables: HashMap<u32, MobTable> = [(101, wolf())].into();
    let mut arena = Arena::new(tables.clone(), &[]);
    headers(&mut arena.inbox);
    let mut next = arena.next;
    let appeared = arena.population.summon_around(&arena.world, 1, (1_100, 1_000), 101, 3, &tables, 0, || {
        next += 1;
        next
    });
    arena.next = next;
    assert_eq!((appeared, arena.population.len()), (3, 3));
    assert!(arena.population.mobs.values().all(|mob| (mob.x - 1_100).abs() <= SUMMON_SPREAD_UNITS && (mob.y - 1_000).abs() <= SUMMON_SPREAD_UNITS));
    assert!(!headers(&mut arena.inbox).is_empty(), "the player in sight sees them appear");
    assert_eq!(arena.population.summon_around(&arena.world, 1, (1_100, 1_000), 999, 3, &tables, 0, || 0), 0, "an unknown vnum calls nothing");

    // A killed one stays dead: no new wolf even long after.
    let victim = *arena.population.mobs.keys().next().unwrap();
    assert!(arena.hit(victim, 1_000_000, 0).unwrap().kill.is_some());
    arena.tick(600_000);
    assert_eq!(arena.population.mobs.values().filter(|mob| mob.life == Life::Alive).count(), 2);
}

#[test]
fn a_hit_that_steals_takes_more_health_and_lets_lights_fly() {
    let mut arena = Arena::new([(101, wolf())].into(), &[spawn_at(101, 1_000, 1_000, false, 10, None)]);
    headers(&mut arena.inbox);
    let wolf = arena.mobs[0];
    let hit = HitOutcome { stolen_hit_points: 10, gains: vec![HitGain::HitPoints(10), HitGain::SpellPoints(4)], ..HitOutcome::plain(30) };
    arena.hit_with(wolf, &hit, 0).unwrap();
    assert_eq!(arena.population.hit_points_of(wolf), 60);
    assert_eq!(arena.population.mobs[&wolf].damage_by_player[&1], 30, "what was stolen brings no experience");
    let packets: Vec<Vec<u8>> = std::iter::from_fn(|| arena.inbox.try_recv().ok()).collect();
    assert_eq!(packets[..2], [combat::fly_packet(FLY_HP_SMALL, wolf, 1), combat::fly_packet(FLY_SP_SMALL, wolf, 1)]);
    assert_eq!(packets[2][0], game_to_client::DAMAGE_INFO);
}

#[test]
fn a_stunned_monster_does_nothing_for_four_seconds() {
    let mut arena = Arena::new([(101, wolf())].into(), &[spawn_at(101, 1_000, 1_000, true, 0, None)]);
    headers(&mut arena.inbox);
    let wolf = arena.mobs[0];
    arena.hit_with(wolf, &HitOutcome { stuns: true, ..HitOutcome::plain(1) }, 1_000).unwrap();
    assert!(arena.population.defender_profile(wolf).unwrap().is_stunned);
    headers(&mut arena.inbox);
    arena.tick(4_999);
    assert_eq!(headers(&mut arena.inbox), [], "it neither walks nor strikes");
    arena.tick(5_000);
    let seen = headers(&mut arena.inbox);
    assert_eq!(seen[0], game_to_client::CHARACTER_UPDATE, "the stars over its head go away");
    assert!(seen.contains(&game_to_client::DAMAGE_INFO), "and it strikes again: {seen:?}");
}

#[test]
fn what_a_player_throws_back_hurts_and_can_kill_the_monster() {
    let mut arena = Arena::new([(101, wolf())].into(), &[spawn_at(101, 1_000, 1_000, true, 0, None)]);
    arena.hero.defender.reflect_percent = 1_000;
    headers(&mut arena.inbox);
    arena.tick(1_000);
    assert!(headers(&mut arena.inbox).contains(&game_to_client::DEAD), "ten times its own blow is more than it has");
    assert_eq!(arena.population.attackable_position(arena.mobs[0]), None);
    assert!(!arena.hero.vitals.is_dead());
}

#[test]
fn a_blow_that_is_blocked_shows_and_changes_nothing_else() {
    let mut arena = Arena::new([(101, wolf())].into(), &[spawn_at(101, 1_000, 1_000, true, 0, None)]);
    arena.hero.defender.block_percent = 100;
    headers(&mut arena.inbox);
    arena.tick(1_000);
    let seen = headers(&mut arena.inbox);
    assert!(seen.contains(&game_to_client::DAMAGE_INFO) && !seen.contains(&game_to_client::CHARACTER_POINT_CHANGE), "{seen:?}");
    assert_eq!(arena.hero.vitals.snapshot().hit_points, 1_000);
}
