//! Unit tests of `src/game/src/population.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::ailments::Ailment;
use crate::mob_ai::WalkPath;
use crate::mob_test_support::mob;
use crate::spawn_rules::parse_spawn_file;
use crate::vitals::Vitals;
use hyunasf_protocol::generated::constants::WALKMODE_WALK;
use hyunasf_protocol::generated::game_to_client::WalkMode;
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::wire::WireCodec;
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
    assert_eq!(arena.population.attackable_position(wolf, 1), None, "a dead wolf cannot be hit again");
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
fn a_monster_has_the_elements_of_the_table_and_keeps_them_when_it_comes_back() {
    let mut arena = Arena::new([(101, wolf())].into(), &[]);
    arena.population.set_elements(MobElementTable::parse("101\t0\t50\t0\t0\t0\t0\t0\t-30\t0\t0\t0\t0").unwrap());
    let tables: HashMap<u32, MobTable> = [(101, wolf())].into();
    let wolf = arena.population.spawn_map(&arena.world, 1, &[spawn_at(101, 4_000, 4_000, false, 10, None)], &tables, 0, || 70)[0];
    let fire = |arena: &Arena, vid: u32| arena.population.defender_profile(vid).map(|defender| defender.mob_elements.0[crate::combat::ELEMENT_FIRE]);
    assert_eq!(fire(&arena, wolf), Some(50));
    arena.hit(wolf, 500, 1_000).unwrap();
    arena.tick(3_001);
    arena.tick(13_002);
    let returned = *arena.population.mobs.keys().next().unwrap();
    assert_ne!(returned, wolf);
    assert_eq!(fire(&arena, returned), Some(50));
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
    assert_eq!(arena.hero.vitals.time_since_blow(), None);
    arena.hero.vitals.revive(1_000, std::time::Duration::ZERO);
    arena.tick(5_000);
    arena.tick(8_000);
    assert!(arena.hero.vitals.snapshot().hit_points < 1_000, "after the protection the wolf attacks again");
    assert!(arena.hero.vitals.time_since_blow().is_some(), "the blow is noted for the recovery of the spell points");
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
fn the_monster_of_a_chest_appears_close_by_and_attacks() {
    let tables: HashMap<u32, MobTable> = [(101, wolf())].into();
    let mut arena = Arena::new(tables.clone(), &[]);
    let vid = arena.next + 1;
    assert!(arena.population.release_from_chest(&arena.world, 1, (1_100, 1_000), 101, &tables, 0, || vid));
    let mob = &arena.population.mobs[&vid];
    assert!((mob.x - 1_100).abs() <= CHEST_MONSTER_SPREAD_UNITS && (mob.y - 1_000).abs() <= CHEST_MONSTER_SPREAD_UNITS);
    assert!(!arena.population.release_from_chest(&arena.world, 1, (1_100, 1_000), 999, &tables, 0, || 0), "an unknown one does not come");
    for now_ms in (0..30_000).step_by(200) {
        arena.tick(now_ms);
    }
    assert!(arena.hero.vitals.snapshot().hit_points < 1_000, "nobody hurt it, it attacks all the same");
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
    arena.hit_with(wolf, &HitOutcome { ailments: vec![Ailment::Stun { seconds: 4 }], ..HitOutcome::plain(1) }, 1_000).unwrap();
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
    assert_eq!(arena.population.attackable_position(arena.mobs[0], 1), None);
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

fn catching(ailment: Ailment) -> HitOutcome {
    HitOutcome { ailments: vec![ailment], ..HitOutcome::plain(1) }
}

/// A big wolf that stands still, seen by the hero from nearby.
fn arena_with_a_patient() -> (Arena, u32) {
    let patient = MobTable { max_hp: 1_000, moving_speed: 0, ..wolf() };
    let mut arena = Arena::new([(101, patient)].into(), &[spawn_at(101, 4_000, 1_000, false, 0, None)]);
    headers(&mut arena.inbox);
    let vid = arena.mobs[0];
    (arena, vid)
}

#[test]
fn poison_hurts_the_monster_in_the_name_of_the_attacker_and_leaves_it_one_hit_point() {
    let (mut arena, wolf) = arena_with_a_patient();
    arena.population.select(1, wolf).expect("it lives");
    arena.hit_with(wolf, &catching(Ailment::Poison), 1_000).unwrap();
    assert_eq!(headers(&mut arena.inbox), [game_to_client::CHARACTER_UPDATE, game_to_client::DAMAGE_INFO], "the green cloud, then the number of the hit");
    arena.tick(1_100);
    let seen: Vec<Vec<u8>> = std::iter::from_fn(|| arena.inbox.try_recv().ok()).collect();
    assert_eq!(seen[0], combat::flagged_damage_info_packet(wolf, 80, hyunasf_protocol::battle_codes::DAMAGE_FLAG_POISON), "80 thousandths of 1000");
    assert_eq!(seen[1][0], game_to_client::TARGET, "the health bar follows");
    assert_eq!(arena.population.hit_points_of(wolf), 919);
    arena.hit(wolf, 869, 1_200);
    for now_ms in (1_300..40_000).step_by(100) {
        arena.tick(now_ms);
    }
    assert_eq!(arena.population.hit_points_of(wolf), 1, "50 were left; poison does not kill");
}

#[test]
fn bleeding_and_fire_kill_and_the_attacker_gets_the_credit() {
    for ailment in [Ailment::Bleeding, Ailment::Fire { damage: 500 }] {
        let (mut arena, wolf) = arena_with_a_patient();
        let (events, mut told) = tokio::sync::mpsc::unbounded_channel();
        arena.world.attach_events(1, events);
        arena.hit(wolf, 940, 900);
        arena.hit_with(wolf, &catching(ailment), 1_000).unwrap();
        arena.tick(1_100);
        assert_eq!(arena.population.attackable_position(wolf, 1), None, "{ailment:?} killed it");
        assert!(headers(&mut arena.inbox).contains(&game_to_client::DEAD));
        assert!(matches!(told.try_recv(), Ok(PlayerEvent::KillCredit { .. })));
    }
}

#[test]
fn the_poison_of_a_player_who_left_works_on_without_a_number() {
    let (mut arena, wolf) = arena_with_a_patient();
    arena.population.hit(&arena.world, wolf, 77, &catching(Ailment::Poison), 1_000, || 0).unwrap();
    headers(&mut arena.inbox);
    arena.tick(1_100);
    assert_eq!(headers(&mut arena.inbox), []);
    assert_eq!(arena.population.hit_points_of(wolf), 919);
}

#[test]
fn the_hit_that_kills_gives_no_ailment() {
    let (mut arena, wolf) = arena_with_a_patient();
    arena.hit_with(wolf, &HitOutcome { ailments: vec![Ailment::Poison], ..HitOutcome::plain(5_000) }, 1_000).unwrap();
    assert_eq!(headers(&mut arena.inbox), [game_to_client::DAMAGE_INFO, game_to_client::DEAD]);
}

// --- pets ----------------------------------------------------------------------------------------------

impl Arena {
    /// The hero's pet, called at time 0; the packets of its arrival are read.
    fn call_pet(&mut self) -> u32 {
        let owner = CompanionOwner { vid: 1, name: "hero".into(), empire: 2, map_index: 1, x: self.hero.x, y: self.hero.y, facing_degrees: 270 };
        let vid = self.vid();
        // The table calls it a monster on purpose: a pet is nobody's enemy whatever its table says.
        self.population.summon_companion(&self.world, &owner, CompanionKind::Pet, &mob(34_437, 0, 100), 0, vid);
        assert_eq!(headers(&mut self.inbox), [game_to_client::CHARACTER_ADD], "the owner sees it (its name is in the same bytes)");
        vid
    }

    fn hero_walks_to(&mut self, x: i32, y: i32) {
        (self.hero.x, self.hero.y) = (x, y);
    }

    /// The hero gets seven metres ahead of its pet, which walks after it; the packets of that are read.
    fn pet_walks_after_the_hero(&mut self) {
        self.hero_walks_to(1_700, 1_000);
        self.tick(600);
        assert_eq!(headers(&mut self.inbox), [game_to_client::WALK_MODE]);
    }

    fn pet_position(&self, vid: u32, now_ms: u32) -> (i32, i32) {
        self.population.mobs[&vid].current_position(now_ms)
    }
}

#[test]
fn a_pet_appears_beside_its_owner_and_nobody_can_hit_it() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let pet = arena.call_pet();
    let (x, y) = arena.pet_position(pet, 0);
    assert!((x - arena.hero.x).abs() <= APPEAR_SPREAD_UNITS && (y - arena.hero.y).abs() <= APPEAR_SPREAD_UNITS);
    assert_eq!(arena.population.attackable_position(pet, 1), None);
}

#[test]
fn a_pet_waits_while_its_owner_is_near_and_walks_or_runs_after_it() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let pet = arena.call_pet();
    arena.tick(600);
    assert_eq!(headers(&mut arena.inbox), [], "the owner is right there");

    arena.hero_walks_to(1_700, 1_000);
    arena.tick(1_200);
    assert_eq!(headers(&mut arena.inbox), [game_to_client::WALK_MODE], "it turns to walking and sets out (the step is in the same bytes)");
    arena.tick(1_800);
    assert_eq!(headers(&mut arena.inbox), [], "it is on its way to the same place already");
    let arrived = arena.pet_position(pet, 20_000);
    assert!((150.0..=260.0).contains(&crate::mob_ai::distance(arrived, (1_700, 1_000))), "it stops short of the owner: {arrived:?}");

    arena.hero_walks_to(4_000, 1_000);
    arena.tick(20_000);
    assert_eq!(headers(&mut arena.inbox), [game_to_client::WALK_MODE], "far behind it runs");
}

#[test]
fn a_pet_left_far_behind_reappears_beside_its_owner() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let pet = arena.call_pet();
    arena.hero_walks_to(1_100, 9_000);
    arena.tick(600);
    let position = arena.pet_position(pet, 600);
    assert!(crate::mob_ai::distance(position, (1_100, 9_000)) <= 210.0, "{position:?}");
}

/// What a client is told about the way the pet moves when the pet appears.
fn walking_mode_packet(pet: u32) -> Vec<u8> {
    WalkMode { header: game_to_client::WALK_MODE, vid: pet, mode: WALKMODE_WALK as u8 }.to_wire_bytes()
}

#[test]
fn who_sees_a_walking_pet_later_is_told_that_it_walks() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let pet = arena.call_pet();
    let (_early, mut early_inbox) = arena.world.join(2, "early", 1, 1_100, 1_000, b"early".to_vec());
    let look = |inbox: &mut UnboundedReceiver<Vec<u8>>| std::iter::from_fn(|| inbox.try_recv().ok()).find(|bytes| bytes[0] == game_to_client::CHARACTER_ADD).expect("the pet is in sight");
    let running_look = look(&mut early_inbox);
    assert!(!running_look.ends_with(&walking_mode_packet(pet)), "it has not walked yet: clients take it for running anyway");
    headers(&mut arena.inbox);

    arena.pet_walks_after_the_hero();
    let (_late, mut late_inbox) = arena.world.join(3, "late", 1, 1_100, 1_000, b"late".to_vec());
    let walking_look = look(&mut late_inbox);
    assert_eq!(walking_look.len(), running_look.len() + walking_mode_packet(pet).len(), "the mode follows the pet and its name");
    assert!(walking_look.ends_with(&walking_mode_packet(pet)));
}

#[test]
fn a_walking_pet_that_reappears_still_walks_for_those_who_see_it() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let pet = arena.call_pet();
    arena.pet_walks_after_the_hero();

    arena.hero_walks_to(1_700, 9_000);
    arena.tick(1_200);
    let shown: Vec<Vec<u8>> = std::iter::from_fn(|| arena.inbox.try_recv().ok()).collect();
    assert_eq!(shown.iter().map(|bytes| bytes[0]).collect::<Vec<_>>(), [game_to_client::CHARACTER_DEL, game_to_client::CHARACTER_ADD]);
    assert!(shown[1].ends_with(&walking_mode_packet(pet)), "the client forgot the mode with the removal");

    // Both sides think it walks: the next walk needs no word about the mode, the next run does.
    arena.hero_walks_to(1_700, 9_600);
    arena.tick(1_800);
    assert_eq!(headers(&mut arena.inbox), [game_to_client::MOVE]);
    arena.hero_walks_to(1_700, 12_000);
    arena.tick(2_400);
    assert_eq!(headers(&mut arena.inbox), [game_to_client::WALK_MODE]);
}

#[test]
fn a_fallen_owner_is_told_that_the_pet_leaves() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    arena.world.attach_events(1, sender);
    let pet = arena.call_pet();
    arena.hero.vitals.take_damage(100_000);
    arena.tick(600);
    assert!(matches!(events.try_recv(), Ok(PlayerEvent::PetLeaves)));
    arena.population.dismiss_companion(&arena.world, pet);
    assert_eq!(headers(&mut arena.inbox), [game_to_client::CHARACTER_DEL]);
    assert_eq!(arena.population.len(), 0);
}

// --- mounts --------------------------------------------------------------------------------------------

impl Arena {
    /// The mount the hero got off a while ago: at time 0 its next stroll is due.
    fn let_mount_walk(&mut self) -> u32 {
        let vid = self.get_off_the_mount();
        self.population.mobs.get_mut(&vid).unwrap().companion.as_mut().unwrap().next_stroll_at_ms = 0;
        vid
    }

    /// The hero gets off its mount at time 0; the packets of its arrival are read.
    fn get_off_the_mount(&mut self) -> u32 {
        let owner = CompanionOwner { vid: 1, name: "hero".into(), empire: 2, map_index: 1, x: self.hero.x, y: self.hero.y, facing_degrees: 270 };
        let vid = self.vid();
        self.population.summon_companion(&self.world, &owner, CompanionKind::Mount, &mob(20_201, 1, 100), 0, vid);
        headers(&mut self.inbox);
        vid
    }
}

#[test]
fn a_mount_looks_where_its_rider_looked_and_a_pet_looks_at_its_owner() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    for _ in 0..20 {
        let (mount, pet) = (arena.let_mount_walk(), arena.call_pet());
        assert_eq!(arena.population.mobs[&mount].facing_degrees, 270);
        assert_eq!(arena.population.mobs[&pet].facing_degrees, crate::mob_ai::facing_degrees(arena.pet_position(pet, 0), (arena.hero.x, arena.hero.y)));
    }
}

#[test]
fn a_mount_stands_as_its_rider_left_it_for_five_seconds() {
    for _ in 0..20 {
        let mut arena = Arena::new(HashMap::new(), &[]);
        let mount = arena.get_off_the_mount();
        let place = arena.pet_position(mount, 0);
        for now_ms in (100..5_000).step_by(100) {
            arena.tick(now_ms);
        }
        assert_eq!((arena.pet_position(mount, 5_000), arena.population.mobs[&mount].facing_degrees), (place, 270));
    }
}

#[test]
fn a_mount_wanders_about_its_owner_and_never_gets_far() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let mount = arena.let_mount_walk();
    let mut steps = 0;
    for now_ms in (600..120_000).step_by(100) {
        arena.tick(now_ms);
        steps += headers(&mut arena.inbox).len();
        let away = crate::mob_ai::distance(arena.pet_position(mount, now_ms), (arena.hero.x, arena.hero.y));
        assert!(away <= 900.0, "{away} at {now_ms}");
    }
    assert!((10..=60).contains(&steps), "a stroll every 5 to 12 seconds and some ways back: {steps}");
}

/// The packets the hero's client gets, by the time of the beat they came with.
fn packets_by_beat(arena: &mut Arena, beats: std::ops::Range<u32>) -> Vec<(u32, u8)> {
    let mut packets = Vec::new();
    for now_ms in beats.step_by(100) {
        arena.tick(now_ms);
        packets.extend(headers(&mut arena.inbox).into_iter().map(|header| (now_ms, header)));
    }
    packets
}

impl Arena {
    /// A mount that stands still at (1000, 1000) from time 0 on and does not stroll for a while; the hero is at the same place.
    fn let_mount_stand(&mut self) -> u32 {
        self.hero_walks_to(1_000, 1_000);
        let mount = self.let_mount_walk();
        let animal = self.population.mobs.get_mut(&mount).unwrap();
        animal.put_at(1, (1_000, 1_000));
        // One stroll at the very start, taken back: the next one is at least five seconds away.
        animal.look_after_owner(0, (1_000, 1_000), None, &mut fastrand::Rng::with_seed(1)).expect("it strolls first of all");
        animal.put_at(1, (1_000, 1_000));
        animal.companion.as_mut().unwrap().next_look_at_ms = 100;
        mount
    }

    fn mount_walks(&self, mount: u32) -> bool {
        self.population.mobs[&mount].appearance_packets().ends_with(&walking_mode_packet(mount))
    }
}

// The original horse looks at its owner in its idle state only: once it is on its way it goes there, whatever its owner does.
#[test]
fn a_mount_finishes_its_stroll_and_rests_before_it_runs_after_its_owner() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let mount = arena.let_mount_walk();
    arena.tick(600);
    assert_eq!(headers(&mut arena.inbox), [game_to_client::WALK_MODE], "it strolls away from under its owner's feet");
    let arrival_ms = (600..5_000).step_by(100).find(|now_ms| arena.pet_position(mount, *now_ms) == arena.pet_position(mount, 60_000)).unwrap();

    arena.hero_walks_to(3_000, 1_000);
    let packets = packets_by_beat(&mut arena, 700..arrival_ms + 3_500);
    let &[(departure_ms, game_to_client::WALK_MODE)] = &packets[..] else { panic!("it turns to running, once: {packets:?}") };
    assert!((arrival_ms + 900..=arrival_ms + 3_300).contains(&departure_ms), "one to three seconds after {arrival_ms}: {departure_ms}");
    let arrived = crate::mob_ai::distance(arena.pet_position(mount, 60_000), (3_000, 1_000));
    assert!((140.0..=310.0).contains(&arrived), "{arrived}");
}

#[test]
fn a_running_mount_does_not_change_its_course() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let mount = arena.let_mount_stand();
    arena.hero_walks_to(4_000, 1_000);
    arena.tick(100);
    assert_eq!(headers(&mut arena.inbox).len(), 1);
    let destination = arena.pet_position(mount, 60_000);
    arena.hero_walks_to(1_000, 4_000);
    // 741 units per second: about four seconds.
    assert_eq!(packets_by_beat(&mut arena, 200..4_500), []);
    assert_eq!(arena.pet_position(mount, 60_000), destination);
}

#[test]
fn a_mount_runs_only_from_more_than_seven_metres_and_goes_on_as_it_is_below() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let mount = arena.let_mount_stand();
    assert!(arena.mount_walks(mount), "the stroll made it walk");
    let look = |arena: &mut Arena, x: i32| {
        arena.hero_walks_to(x, 1_000);
        let animal = arena.population.mobs.get_mut(&mount).unwrap();
        animal.put_at(1, (1_000, 1_000));
        animal.companion.as_mut().unwrap().next_look_at_ms = 100;
        arena.tick(100);
        headers(&mut arena.inbox)
    };
    assert_eq!(look(&mut arena, 1_399), []);
    assert_eq!(look(&mut arena, 1_400), [game_to_client::MOVE], "it follows at a walk");
    assert_eq!(look(&mut arena, 1_700), [game_to_client::MOVE], "seven metres are not enough to run");
    assert!(arena.mount_walks(mount));
    assert_eq!(look(&mut arena, 1_701), [game_to_client::WALK_MODE]);
    assert!(!arena.mount_walks(mount));
    assert_eq!(look(&mut arena, 1_500), [game_to_client::MOVE], "it runs on, also from near by");
    assert!(!arena.mount_walks(mount));
}

#[test]
fn a_mount_stops_at_another_side_every_time_but_not_twice_within_a_second() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let mount = arena.let_mount_stand();
    let owner = (3_000, 1_000);
    let mut random = fastrand::Rng::with_seed(9);
    let animal = arena.population.mobs.get_mut(&mount).unwrap();
    let mut stops_at = |now_ms: u32| {
        animal.put_at(1, (1_000, 1_000));
        animal.look_after_owner(now_ms, owner, None, &mut random).expect("it sets out");
        (animal.x, animal.y)
    };
    let comes_straight = |place: (i32, i32)| place.1 == owner.1 && place.0 < owner.0;
    let sides: Vec<(i32, i32)> = (1..=20).map(|turn| stops_at(turn * 5_000)).collect();
    assert!(sides.iter().filter(|side| comes_straight(**side)).count() <= 2, "{sides:?}");
    assert!(sides.iter().any(|side| side.0 > owner.0) && sides.iter().any(|side| side.1 > owner.1) && sides.iter().any(|side| side.1 < owner.1), "all around it: {sides:?}");
    assert!(comes_straight(stops_at(100_900)), "it changed its side 900 ms ago");
}

#[test]
fn a_mount_runs_ahead_to_an_owner_who_walks_across_its_way() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let mount = arena.let_mount_stand();
    // The hero is at (1000, 3000) in the middle of a step along the x axis, 450 units per second.
    (arena.hero.x, arena.hero.y) = (1_045, 3_000);
    arena.hero.walk = Some(WalkPath { from: (955, 3_000), started_ms: 0, duration_ms: 200 });
    arena.tick(100);
    let (x, y) = arena.pet_position(mount, 60_000);
    // Two thousand units at 741 take 2.7 seconds, in which the hero gets 1215 ahead; the way is cut to 2000 units.
    let meeting = (1_000 + 1_038, 1_000 + 1_709);
    let away = crate::mob_ai::distance((x, y), meeting);
    assert!((145.0..=305.0).contains(&away), "{x} {y}");
}

#[test]
fn an_owner_who_comes_to_its_mount_makes_it_run_on_the_spot() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let mount = arena.let_mount_stand();
    // Twice as fast as the mount and straight at it from eight metres: they meet within three metres of the mount.
    (arena.hero.x, arena.hero.y) = (1_800, 1_000);
    arena.hero.walk = Some(WalkPath { from: (4_800, 1_000), started_ms: 0, duration_ms: 101 });
    let animal = arena.population.mobs.get_mut(&mount).unwrap();
    let shown = animal.look_after_owner(100, (1_800, 1_000), arena.hero.heading(100), &mut fastrand::Rng::with_seed(1)).expect("its gait changes");
    assert_eq!(shown.len(), walking_mode_packet(mount).len(), "it does not set out");
    assert_eq!(arena.pet_position(mount, 60_000), (1_000, 1_000));
}

#[test]
fn a_mount_left_behind_in_the_middle_of_its_way_reappears_beside_its_owner() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let mount = arena.let_mount_stand();
    arena.hero_walks_to(4_000, 1_000);
    arena.tick(100);
    headers(&mut arena.inbox);
    arena.hero_walks_to(4_000, 9_000);
    arena.tick(200);
    assert_eq!(headers(&mut arena.inbox), [game_to_client::CHARACTER_DEL, game_to_client::CHARACTER_ADD]);
    let position = arena.pet_position(mount, 200);
    assert!(crate::mob_ai::distance(position, (4_000, 9_000)) <= 310.0, "{position:?}");
}

#[test]
fn a_mount_waits_beside_its_fallen_owner() {
    let mut arena = Arena::new(HashMap::new(), &[]);
    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    arena.world.attach_events(1, sender);
    arena.let_mount_walk();
    arena.hero.vitals.take_damage(100_000);
    arena.tick(600);
    assert!(events.try_recv().is_err(), "nobody is told to send it away");
}

#[test]
fn a_private_map_is_cleared_without_touching_the_map_it_was_made_of() {
    let tables = HashMap::from([(101, wolf())]);
    let mut arena = Arena::new(tables.clone(), &[spawn_at(101, 1_000, 1_000, false, 0, None)]);
    let shared = arena.mobs[0];
    // The same place in a private copy: one wolf alone and one group that comes back.
    let copy = [spawn_at(101, 1_000, 1_000, false, 10, None), spawn_at(101, 1_100, 1_000, false, 10, Some(0))];
    let mut next = 900;
    let private = arena.population.spawn_map(&arena.world, 10_000, &copy, &tables, 0, || {
        next += 1;
        next
    });
    assert!(headers(&mut arena.inbox).iter().filter(|header| **header == game_to_client::CHARACTER_ADD).count() == 1, "the hero sees the wolf of its own map only");
    assert_eq!((arena.population.attackable_position(private[0], 10_000), arena.population.attackable_position(private[0], 1)), (Some((1_000, 1_000)), None));
    assert_eq!(arena.population.attackables_around(private[0], 5_000), private);

    // The group is dead and would come back.
    arena.population.hit(&arena.world, private[1], 77, &HitOutcome::plain(1_000), 0, || 0);
    arena.tick(20_000);
    assert!(arena.population.place_of(private[1]).is_none(), "the corpse is gone");
    assert_eq!(arena.population.clear_map(&arena.world, 10_000), 1);
    assert!(arena.population.pending_groups.is_empty());
    assert!(arena.population.place_of(private[0]).is_none() && arena.population.place_of(shared).is_some());
}

#[test]
fn deaths_in_private_maps_are_reported_once_and_bring_nothing_where_rewards_are_withheld() {
    let tables = HashMap::from([(101, wolf())]);
    let mut arena = Arena::new(tables.clone(), &[spawn_at(101, 1_000, 1_000, false, 0, None)]);
    let mut next = 900;
    let mut spawn = |arena: &mut Arena, map_index| {
        arena.population.spawn_map(&arena.world, map_index, &[spawn_at(101, 1_000, 1_000, false, 0, None)], &tables, 0, || {
            next += 1;
            next
        })[0]
    };
    let (shared, private, test) = (arena.mobs[0], spawn(&mut arena, 10_000), spawn(&mut arena, 10_001));
    arena.population.withhold_rewards_on(10_001);
    let mut damage_after_fall = |vid| {
        let report = arena.population.hit(&arena.world, vid, 77, &HitOutcome::plain(1_000), 0, || 0).unwrap();
        assert_eq!(report.victim_vnum, 101);
        report.kill.unwrap().damage_by_player
    };
    assert_eq!((damage_after_fall(shared), damage_after_fall(private), damage_after_fall(test)), (vec![(77, 1_000)], vec![(77, 1_000)], vec![]));
    let fallen = [10_000, 10_001].map(|map_index| FallenMonster { map_index, vnum: 101 });
    assert_eq!((arena.population.take_fallen(), arena.population.take_fallen()), (fallen.to_vec(), vec![]));

    // The number is given out again some day: then a kill counts.
    arena.population.forget_map(&arena.world, 10_001);
    let again = spawn(&mut arena, 10_001);
    let report = arena.population.hit(&arena.world, again, 77, &HitOutcome::plain(1_000), 0, || 0).unwrap();
    assert_eq!(report.kill.unwrap().damage_by_player, [(77, 1_000)]);
}
