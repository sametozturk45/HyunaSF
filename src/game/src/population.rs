//! Everything that lives in the world without a client: owns the monsters and NPCs, gives them beats, applies the
//! hits of players, lets monsters strike players and keeps groups and metin stones working.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use hyunasf_protocol::battle_codes::{FLY_HP_SMALL, FLY_SP_SMALL};
use hyunasf_protocol::generated::tables::MobTable;
use tracing::debug;

use crate::ailments::Throb;
use crate::boot_tables::BootTables;
use crate::companions::{APPEAR_SPREAD_UNITS, CompanionKind, FOLLOW_INTERVAL_MS, FollowStep, first_stroll_pause_ms, is_left_behind, mount_approach_distance, pet_follow_step};
use crate::combat::{self, DefenderProfile, HitGain, HitOutcome};
use crate::map_regions::{MapPlace, is_instance};
use crate::metin_stone;
use crate::mob_elements::MobElementTable;
use crate::mob_ai::approach_point;
use crate::motion_data::MotionCatalog;
use crate::non_player::{Life, MOB_KIND_MONSTER, MOB_KIND_STONE, MobAction, NonPlayer, time_reached};
use crate::party::PartyRegistry;
use crate::spawn_planner::{PlannedSpawn, place_group_members, plan_rule_instance, plan_spawns, random_point_in};
use crate::spawn_rules::{MobGroups, SpawnArea, SpawnKind, SpawnRule};
use crate::world::{PlayerEvent, PlayerSnapshot, World};

/// How long a dead mob lies on the ground before it vanishes.
const CORPSE_LINGER_MS: u32 = 2_000;

/// What a killed mob leaves behind (original `CHARACTER::Dead` / `Reward` inputs).
#[derive(Debug, Clone, PartialEq)]
pub struct KillReport {
    /// The identity of the monster, which lies there for a moment longer.
    pub vid: u32,
    pub vnum: u32,
    pub level: u8,
    pub experience: u32,
    pub gold_minimum: u32,
    pub gold_maximum: u32,
    pub drop_item_vnum: u32,
    pub x: i32,
    pub y: i32,
    /// The players that hurt it and how much (VID, damage), for sharing the experience.
    pub damage_by_player: Vec<(u32, u32)>,
    pub map_index: i32,
    /// The monster's table entry (for its drops).
    pub table: MobTable,
}

/// What a hit did.
#[derive(Debug, Clone, PartialEq)]
pub struct HitReport {
    pub victim_vnum: u32,
    pub damage: i32,
    /// `GC_TARGET` for the attacker's client: the new health bar of the victim.
    pub target_packet: Vec<u8>,
    /// Set when the hit killed the mob.
    pub kill: Option<KillReport>,
}

/// How far from the player the monster of a chest may appear (original `GiveItemFromSpecialItemGroup`).
const CHEST_MONSTER_SPREAD_UNITS: i32 = 500;
/// How far from the game master summoned monsters may appear (five metres to every side).
const SUMMON_SPREAD_UNITS: i32 = 500;
/// Degrees of a full turn: summoned monsters face a random way.
const FULL_TURN_DEGREES: u16 = 360;

/// What a population needs to create monsters while the game runs (metin stones call groups).
pub struct SpawnCatalog {
    pub groups: MobGroups,
    pub tables: Arc<BootTables>,
    pub motions: MotionCatalog,
}

pub struct Population {
    mobs: HashMap<u32, NonPlayer>,
    random: fastrand::Rng,
    catalog: Option<SpawnCatalog>,
    /// The elements the monsters get when they appear; empty until [`Self::set_elements`].
    elements: MobElementTable,
    /// Last identity handed out to a group of mobs.
    last_group_id: u32,
    /// Groups whose master died: a new group of the same rule appears when the time comes (original regen event).
    pending_groups: Vec<PendingGroup>,
    /// The monster each player has selected (player VID, monster VID): its client shows the health bar.
    selections: HashMap<u32, u32>,
    /// Members of a party share the experience of a kill.
    parties: Arc<Mutex<PartyRegistry>>,
    deaths: DeathLedger,
}

/// A monster that fell in a private copy of a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FallenMonster {
    pub map_index: i32,
    pub vnum: u32,
}

/// What a death means beyond the monster itself.
#[derive(Default)]
struct DeathLedger {
    /// Who fell in private copies of maps since the last look: the dungeons want to know.
    fallen: Vec<FallenMonster>,
    /// Private copies in which nobody gets anything for a kill (a dungeon that is only tried out).
    maps_without_reward: HashSet<i32>,
}

impl DeathLedger {
    fn enter(&mut self, kill: &mut KillReport) {
        if is_instance(kill.map_index) {
            self.fallen.push(FallenMonster { map_index: kill.map_index, vnum: kill.vnum });
        }
        // The experience and the drops go by the damage: without it nobody has earned them.
        if self.maps_without_reward.contains(&kill.map_index) {
            kill.damage_by_player.clear();
        }
    }
}

/// Whose companion it is and where that player stands.
#[derive(Debug, Clone)]
pub struct CompanionOwner {
    pub vid: u32,
    pub name: String,
    pub empire: u8,
    pub map_index: i32,
    pub x: i32,
    pub y: i32,
    /// Which way the player looks.
    pub facing_degrees: u16,
}

/// A group that is to come back.
struct PendingGroup {
    due_ms: u32,
    rule: Arc<SpawnRule>,
    map_index: i32,
}

/// Damage a player threw back at the monster that struck it.
struct Reflection {
    mob_vid: u32,
    player_vid: u32,
    damage: i32,
}

impl Default for Population {
    fn default() -> Self {
        Self::new(fastrand::Rng::new())
    }
}

impl Population {
    pub fn new(random: fastrand::Rng) -> Self {
        Self { mobs: HashMap::new(), random, catalog: None, elements: MobElementTable::default(), last_group_id: 0, pending_groups: Vec::new(), selections: HashMap::new(), parties: Arc::default(), deaths: DeathLedger::default() }
    }

    /// The parties that share the experience of the monsters.
    pub fn with_parties(self, parties: Arc<Mutex<PartyRegistry>>) -> Self {
        Self { parties, ..self }
    }

    /// Gives the population the groups and tables it needs to create monsters on its own.
    pub fn set_catalog(&mut self, catalog: SpawnCatalog) {
        self.catalog = Some(catalog);
    }

    /// The elements of the monsters that appear from now on.
    pub fn set_elements(&mut self, elements: MobElementTable) {
        self.elements = elements;
    }

    /// Creates the planned mobs of one map and lets players see them. `next_vid` hands out the identities.
    /// Mobs planned with the same group slot become one group. Returns the VIDs of the new mobs.
    pub fn spawn_map(&mut self, world: &World, map_index: i32, planned: &[PlannedSpawn], mobs: &HashMap<u32, MobTable>, now_ms: u32, mut next_vid: impl FnMut() -> u32) -> Vec<u32> {
        let mut created = Vec::with_capacity(planned.len());
        let mut group_ids: HashMap<u32, u32> = HashMap::new();
        for spawn in planned {
            let Some(table) = mobs.get(&spawn.vnum) else { continue };
            let mut mob = NonPlayer::new(next_vid(), map_index, spawn, table, self.catalog.as_ref().map(|catalog| catalog.motions.get(spawn.vnum)).unwrap_or_default(), now_ms, &mut self.random);
            mob.elements = self.elements.of(spawn.vnum);
            mob.group = spawn.group_slot.map(|slot| {
                *group_ids.entry(slot).or_insert_with(|| {
                    self.last_group_id += 1;
                    self.last_group_id
                })
            });
            world.spawn_non_player(mob.vid, map_index, mob.x, mob.y, mob.appearance_packets());
            created.push(mob.vid);
            self.mobs.insert(mob.vid, mob);
        }
        created
    }

    /// Puts the monsters of these rules on the map (original `SpawnRegen`). Returns how many appeared and the vnums that
    /// do not exist.
    pub fn spawn_rules_on(&mut self, world: &World, map_index: i32, rules: &[SpawnRule], now_ms: u32, next_vid: impl FnMut() -> u32) -> (usize, Vec<u32>) {
        let Some(catalog) = &self.catalog else { return (0, Vec::new()) };
        let tables = Arc::clone(&catalog.tables);
        let (planned, unknown) = plan_spawns(rules, &catalog.groups, &tables.mobs, &mut self.random);
        (self.spawn_map(world, map_index, &planned, &tables.mobs, now_ms, next_vid).len(), unknown)
    }

    /// Everything of the map is gone, and nothing comes back (original `DestroyPrivateMap`). Returns how many there were.
    pub fn clear_map(&mut self, world: &World, map_index: i32) -> usize {
        self.pending_groups.retain(|pending| pending.map_index != map_index);
        let vids: Vec<u32> = self.mobs.values().filter(|mob| mob.map_index == map_index).map(|mob| mob.vid).collect();
        for vid in &vids {
            self.mobs.remove(vid);
            world.despawn_non_player(*vid);
        }
        vids.len()
    }

    /// Kills on this map bring neither experience nor drops nor progress in quests (original: `Reward` returns at once when
    /// the dungeon has `test_dungeon` set).
    pub fn withhold_rewards_on(&mut self, map_index: i32) {
        self.deaths.maps_without_reward.insert(map_index);
    }

    /// The private map no longer exists: everything in it goes, and what was noted about its number too.
    pub fn forget_map(&mut self, world: &World, map_index: i32) -> usize {
        self.deaths.maps_without_reward.remove(&map_index);
        self.clear_map(world, map_index)
    }

    /// The monsters that fell in private maps since the last call, in their order.
    pub fn take_fallen(&mut self) -> Vec<FallenMonster> {
        std::mem::take(&mut self.deaths.fallen)
    }

    /// One beat of the world: monsters think (wander, chase, strike), corpses vanish and dead monsters come back.
    /// `players` are the players of the world as the beat sees them.
    pub fn tick(&mut self, world: &World, now_ms: u32, mut next_vid: impl FnMut() -> u32, players: &[PlayerSnapshot]) {
        self.lead_companions(world, now_ms, players);
        let mut vanished = Vec::new();
        let mut returning = Vec::new();
        let mut found_targets = Vec::new();
        let mut pending_groups = Vec::new();
        let mut returns = Vec::new();
        let mut reflections = Vec::new();
        let mut throbs = Vec::new();
        self.selections.retain(|player_vid, _| players.iter().any(|player| player.vid == *player_vid));
        // The leader of a group is its first member that is alive (original: the party leader); the others
        // keep within reach of it.
        let mut leaders: HashMap<u32, (u32, u32, (i32, i32))> = HashMap::new();
        for mob in self.mobs.values().filter(|mob| mob.life == Life::Alive) {
            if let Some(group) = mob.group {
                let entry = leaders.entry(group).or_insert((mob.group_order, mob.vid, mob.current_position(now_ms)));
                if mob.group_order < entry.0 {
                    *entry = (mob.group_order, mob.vid, mob.current_position(now_ms));
                }
            }
        }
        for mob in self.mobs.values_mut() {
            match mob.life {
                Life::Alive => {
                    if mob.take_ended_ailments(now_ms) {
                        world.replace_appearance(mob.vid, mob.update_packet(), mob.appearance_packets());
                    }
                    throbs.extend(mob.take_throbs(now_ms).into_iter().map(|throb| (mob.vid, throb)));
                    let leader_position = mob.group.and_then(|group| leaders.get(&group)).filter(|(_, leader_vid, _)| *leader_vid != mob.vid).map(|(_, _, position)| *position);
                    match mob.think(now_ms, players, leader_position, &mut self.random) {
                        Some(MobAction::Walk(step)) => world.move_non_player(mob.vid, mob.x, mob.y, &mob.step_packet(&step, now_ms), mob.appearance_packets()),
                        Some(MobAction::Strike { victim }) => {
                            // The attack motion goes out as the monster's movement: it stands still where it is.
                            world.move_non_player(mob.vid, mob.x, mob.y, &mob.attack_packet(now_ms), mob.appearance_packets());
                            if let Some(player) = players.iter().find(|player| player.vid == victim) {
                                reflections.extend(strike_player(world, mob, player, &mut self.random));
                            }
                        }
                        None => {}
                    }
                    if let (Some(group), Some(victim)) = (mob.group, mob.take_found_target()) {
                        found_targets.push((group, victim, mob.vid));
                    }
                    if let (Some(group), Some(place)) = (mob.group, mob.take_returned()) {
                        returns.push((group, place, mob.vid));
                    }
                }
                Life::Dying { remove_at_ms } if time_reached(now_ms, remove_at_ms) => {
                    world.despawn_non_player(mob.vid);
                    let respawn_ms = mob.spawn.respawn_seconds * 1000;
                    if mob.group.is_some() {
                        // A group comes back as a whole when its master died; the other members are not replaced
                        // one by one (original: only the master carries the regen).
                        if mob.group_order == 0 && respawn_ms > 0 {
                            pending_groups.push(PendingGroup { due_ms: now_ms + respawn_ms, rule: Arc::clone(&mob.spawn.rule), map_index: mob.map_index });
                        }
                        vanished.push(mob.vid);
                    } else if respawn_ms == 0 {
                        vanished.push(mob.vid);
                    } else {
                        mob.life = Life::WaitingForRespawn { respawn_at_ms: now_ms + respawn_ms };
                    }
                }
                Life::WaitingForRespawn { respawn_at_ms } if time_reached(now_ms, respawn_at_ms) => returning.push(mob.vid),
                _ => {}
            }
        }
        for reflection in reflections {
            let hit = HitOutcome::plain(reflection.damage);
            if let Some(kill) = self.hit(world, reflection.mob_vid, reflection.player_vid, &hit, now_ms, &mut next_vid).and_then(|report| report.kill) {
                credit_kill(world, &self.parties, &kill);
            }
        }
        for (vid, throb) in throbs {
            let attacker_is_here = players.iter().any(|player| player.vid == throb.attacker_vid);
            self.hurt_by_ailment(world, vid, &throb, attacker_is_here, now_ms, &mut next_vid);
        }
        // A monster that found somebody tells its group, which then fights the same player.
        for (group, victim, finder) in found_targets {
            self.alert_group(group, victim, finder);
        }
        // A monster that gave up tells its group to come back with it.
        for (group, place, quitter) in returns {
            for mate in self.mobs.values_mut().filter(|mate| mate.group == Some(group) && mate.vid != quitter) {
                mate.order_return(place);
            }
        }
        for vid in vanished {
            self.mobs.remove(&vid);
        }
        self.pending_groups.extend(pending_groups);
        self.bring_back_groups(world, now_ms, &mut next_vid);
        // A mob that comes back is a new object of the world with a new identity (original: a new CHARACTER).
        for old_vid in returning {
            let Some(old) = self.mobs.remove(&old_vid) else { continue };
            // A monster that comes back stands at a new random place of its area.
            let spawn = old.spawn.relocated(&mut self.random);
            let mut reborn = NonPlayer::new(next_vid(), old.map_index, &spawn, &old.table, old.motion, now_ms, &mut self.random);
            reborn.elements = old.elements;
            world.spawn_non_player(reborn.vid, reborn.map_index, reborn.x, reborn.y, reborn.appearance_packets());
            self.mobs.insert(reborn.vid, reborn);
        }
    }

    /// Groups whose master died appear again, complete, at a random place of their area.
    fn bring_back_groups(&mut self, world: &World, now_ms: u32, next_vid: &mut dyn FnMut() -> u32) {
        if self.pending_groups.iter().all(|pending| !time_reached(now_ms, pending.due_ms)) {
            return;
        }
        let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending_groups).into_iter().partition(|pending| time_reached(now_ms, pending.due_ms));
        self.pending_groups = waiting;
        let Some(catalog) = &self.catalog else { return };
        let tables = Arc::clone(&catalog.tables);
        for pending in due {
            let mut unknown = Vec::new();
            let planned = plan_rule_instance(&pending.rule, &self.catalog.as_ref().expect("checked above").groups, &tables.mobs, &mut self.random, 1, &mut unknown);
            self.spawn_map(world, pending.map_index, &planned, &tables.mobs, now_ms, &mut *next_vid);
        }
    }

    /// The members of a group (all but `except`) fight the player `victim` (original `PM_ATTACKED_BY`).
    fn alert_group(&mut self, group: u32, victim: u32, except: u32) {
        for mate in self.mobs.values_mut().filter(|mate| mate.group == Some(group) && mate.vid != except) {
            mate.set_target(victim);
        }
    }

    /// The vnum of a monster, NPC or other non-player the quests may know by vnum (original `GetRaceNum`).
    pub fn vnum_of(&self, vid: u32) -> Option<u32> {
        self.mobs.get(&vid).map(|mob| mob.vnum)
    }

    /// A non-player of this race, preferably one standing on `map_index` (original `find_npc_by_vnum`).
    pub fn find_by_vnum(&self, vnum: u32, map_index: i32) -> Option<u32> {
        let mut candidates = self.mobs.values().filter(|mob| mob.vnum == vnum);
        candidates.clone().find(|mob| mob.map_index == map_index).or_else(|| candidates.next()).map(|mob| mob.vid)
    }

    /// Where a non-player stands.
    pub fn place_of(&self, vid: u32) -> Option<MapPlace> {
        self.mobs.get(&vid).map(|mob| MapPlace { map_index: mob.map_index, x: mob.x, y: mob.y })
    }

    /// The empire an NPC belongs to (0 for none), original `GetEmpire`.
    pub fn empire_of(&self, vid: u32) -> Option<u8> {
        self.mobs.get(&vid).map(|mob| mob.empire)
    }

    /// Whether a player on the map `map_index` can attack this: a living monster or metin stone on the same map. Returns
    /// where it stands.
    pub fn attackable_position(&self, vid: u32, map_index: i32) -> Option<(i32, i32)> {
        let mob = self.mobs.get(&vid)?;
        (mob.map_index == map_index && mob.life == Life::Alive && matches!(mob.kind, MOB_KIND_MONSTER | MOB_KIND_STONE)).then_some((mob.x, mob.y))
    }

    /// The living monsters and stones within `radius` of the monster `center_vid`, the center first (original
    /// `ForEachAround` + the splash range check of `FuncSplashDamage`).
    pub fn attackables_around(&self, center_vid: u32, radius: i32) -> Vec<u32> {
        let Some(center) = self.mobs.get(&center_vid) else { return Vec::new() };
        let (center_position, map_index) = ((center.x, center.y), center.map_index);
        let mut around: Vec<u32> = self
            .mobs
            .values()
            .filter(|mob| mob.vid != center_vid && mob.map_index == map_index && mob.life == Life::Alive && matches!(mob.kind, MOB_KIND_MONSTER | MOB_KIND_STONE))
            .filter(|mob| crate::mob_ai::distance(center_position, (mob.x, mob.y)) <= radius as f32)
            .map(|mob| mob.vid)
            .collect();
        // A stable order keeps the hit limit of a skill from favouring whichever the hash map listed first.
        around.sort_unstable();
        std::iter::once(center_vid).chain(around).collect()
    }

    /// What the damage formula needs to know about the victim.
    pub fn defender_profile(&self, vid: u32) -> Option<DefenderProfile> {
        self.mobs.get(&vid).map(NonPlayer::defender_profile)
    }

    /// The hit points a mob has left; 0 for an unknown one.
    pub fn hit_points_of(&self, vid: u32) -> i64 {
        self.mobs.get(&vid).map_or(0, |mob| i64::from(mob.hit_points))
    }

    /// The player selected something: `GC_TARGET` (health bar) when it is a living mob. From now on the client is told
    /// when the ailments of the mob hurt it.
    pub fn select(&mut self, player_vid: u32, vid: u32) -> Option<Vec<u8>> {
        self.selections.insert(player_vid, vid);
        self.mobs.get(&vid).filter(|mob| mob.life == Life::Alive).map(NonPlayer::target_packet)
    }

    /// Poison, bleeding or fire takes its share (original `poison_event` and the like). It counts as damage of whoever
    /// gave it; when that player is gone nobody is told the number and nobody gets the credit for it.
    fn hurt_by_ailment(&mut self, world: &World, vid: u32, throb: &Throb, attacker_is_here: bool, now_ms: u32, next_vid: &mut dyn FnMut() -> u32) {
        let Some(mob) = self.mobs.get_mut(&vid).filter(|mob| mob.life == Life::Alive) else { return };
        let most = mob.hit_points.saturating_sub(u32::from(!throb.kind.is_deadly()));
        let damage = throb.damage.min(most.min(i32::MAX as u32) as i32);
        let hit = HitOutcome { damage, flag: throb.kind.damage_flag(), ..HitOutcome::default() };
        let (health_bar, kill) = if attacker_is_here {
            let Some(report) = self.hit(world, vid, throb.attacker_vid, &hit, now_ms, next_vid) else { return };
            (report.target_packet, report.kill)
        } else {
            mob.hit_points -= damage as u32;
            let kill = mob.fall_when_beaten(world, now_ms).map(|mut kill| {
                self.deaths.enter(&mut kill);
                kill
            });
            (mob.target_packet(), kill)
        };
        for (player_vid, _) in self.selections.iter().filter(|(_, selected)| **selected == vid) {
            world.send_to(*player_vid, health_bar.clone());
        }
        if let Some(kill) = kill {
            credit_kill(world, &self.parties, &kill);
        }
    }

    /// Applies a hit of the player `attacker_vid`: the players in sight see the damage number, the rays of a critical
    /// or penetrating hit, what flies to the attacker, what the monster catches, and the death a killing hit brings. The monster and its
    /// whole group turn on the attacker, and a metin stone that reached a new stage calls monsters that attack the
    /// same player.
    pub fn hit(&mut self, world: &World, vid: u32, attacker_vid: u32, hit: &HitOutcome, now_ms: u32, mut next_vid: impl FnMut() -> u32) -> Option<HitReport> {
        let mob = self.mobs.get_mut(&vid).filter(|mob| mob.life == Life::Alive)?;
        let damage = hit.damage;
        // What was stolen is gone too, but does not count as damage for the experience (original).
        mob.hit_points = mob.hit_points.saturating_sub(damage.max(0) as u32).saturating_sub(hit.stolen_hit_points.max(0) as u32);
        mob.note_hit(now_ms);
        *mob.damage_by_player.entry(attacker_vid).or_insert(0) += damage.max(0) as u32;
        mob.set_target(attacker_vid);
        // Nobody catches anything from the hit that kills it.
        let survived = mob.hit_points > 0;
        for ailment in hit.ailments.iter().filter(|_| survived) {
            if let Some(caught) = mob.catch_ailment(*ailment, attacker_vid, now_ms) {
                world.move_non_player(vid, mob.x, mob.y, &caught, mob.appearance_packets());
            }
        }
        for gain in &hit.gains {
            world.broadcast_around(vid, gain_packet(*gain, vid, attacker_vid));
        }
        for packet in combat::hit_packets(vid, hit) {
            world.broadcast_around(vid, packet);
        }
        let kill = mob.fall_when_beaten(world, now_ms).map(|mut kill| {
            self.deaths.enter(&mut kill);
            kill
        });
        let report = HitReport { victim_vnum: mob.vnum, damage, target_packet: mob.target_packet(), kill };

        // A stone that falls to its next stage calls groups; the others of a group stand together.
        let stage = (report.kill.is_none() && mob.kind == MOB_KIND_STONE).then(|| metin_stone::next_stage(mob.health_percent(), mob.stone_level)).flatten();
        if let Some(stage) = stage {
            mob.stone_level = stage.level;
            world.broadcast_around(vid, mob.attack_packet(now_ms));
        }
        let (group, stone_position, map_index, group_range) = (mob.group, (mob.x, mob.y), mob.map_index, (mob.attack_speed, mob.moving_speed));
        if let Some(group) = group {
            self.alert_group(group, attacker_vid, vid);
        }
        for radius in stage.map_or(&[][..], |stage| stage.radii) {
            self.summon_group_around(world, stone_position, *radius, map_index, group_range, attacker_vid, now_ms, &mut next_vid);
        }
        Some(report)
    }

    /// A metin stone calls one group at a random place around it; the group fights whoever hurt the stone. The
    /// group vnum is chosen from the range the stone's table keeps in its attack and moving speed.
    #[allow(clippy::too_many_arguments)]
    fn summon_group_around(&mut self, world: &World, center: (i32, i32), radius: i32, map_index: i32, group_range: (i16, i16), enemy_vid: u32, now_ms: u32, next_vid: &mut dyn FnMut() -> u32) {
        let Some(catalog) = &self.catalog else { return };
        let (low, high) = (group_range.0.min(group_range.1), group_range.0.max(group_range.1));
        let tables = Arc::clone(&catalog.tables);
        let group_vnum = self.random.i32(i32::from(low)..=i32::from(high)) as u32;
        let Some(members) = catalog.groups.members_of(group_vnum) else { return };
        let rule = Arc::new(SpawnRule {
            kind: SpawnKind::Group,
            aggressive: true,
            area: SpawnArea { min_x: center.0 - radius, min_y: center.1 - radius, max_x: center.0 + radius, max_y: center.1 + radius },
            facing_degrees: None,
            respawn_seconds: 0,
            percent: 100,
            count: 1,
            vnum: group_vnum,
        });
        let (mut planned, mut unknown) = (Vec::new(), Vec::new());
        place_group_members(members, &rule, Some(1), &tables.mobs, &mut self.random, &mut planned, &mut unknown);
        for vid in self.spawn_map(world, map_index, &planned, &tables.mobs, now_ms, next_vid) {
            if let Some(mob) = self.mobs.get_mut(&vid) {
                mob.set_target(enemy_vid);
            }
        }
    }

    /// A game master calls `count` monsters of one kind to random places around `center` (original `do_mob`).
    /// They do not come back when they die. Returns how many appeared (none for an unknown vnum).
    #[allow(clippy::too_many_arguments)]
    pub fn summon_around(&mut self, world: &World, map_index: i32, center: (i32, i32), vnum: u32, count: u32, mobs: &HashMap<u32, MobTable>, now_ms: u32, next_vid: impl FnMut() -> u32) -> usize {
        self.summon(world, map_index, center, SUMMON_SPREAD_UNITS, false, vnum, count, mobs, now_ms, next_vid)
    }

    /// A monster comes out of a chest that was opened at `center`: it attacks whoever it sees and does not come back when
    /// it dies. Returns whether it appeared.
    #[allow(clippy::too_many_arguments)]
    pub fn release_from_chest(&mut self, world: &World, map_index: i32, center: (i32, i32), vnum: u32, mobs: &HashMap<u32, MobTable>, now_ms: u32, next_vid: impl FnMut() -> u32) -> bool {
        self.summon(world, map_index, center, CHEST_MONSTER_SPREAD_UNITS, true, vnum, 1, mobs, now_ms, next_vid) > 0
    }

    #[allow(clippy::too_many_arguments)]
    fn summon(&mut self, world: &World, map_index: i32, center: (i32, i32), spread: i32, aggressive: bool, vnum: u32, count: u32, mobs: &HashMap<u32, MobTable>, now_ms: u32, next_vid: impl FnMut() -> u32) -> usize {
        let area = SpawnArea { min_x: center.0 - spread, min_y: center.1 - spread, max_x: center.0 + spread, max_y: center.1 + spread };
        let rule = Arc::new(SpawnRule { kind: SpawnKind::Monster, aggressive, area, facing_degrees: None, respawn_seconds: 0, percent: 100, count, vnum });
        let planned: Vec<PlannedSpawn> = (0..count)
            .map(|_| {
                let (x, y) = random_point_in(&area, &mut self.random);
                PlannedSpawn { vnum, x, y, facing_degrees: self.random.u16(0..FULL_TURN_DEGREES), home: area, aggressive, respawn_seconds: 0, group_slot: None, group_order: 0, rule: Arc::clone(&rule) }
            })
            .collect();
        self.spawn_map(world, map_index, &planned, mobs, now_ms, next_vid).len()
    }

    /// The animal `table` describes appears beside its owner and follows it from now on (original `CPetActor::Summon`,
    /// `CHARACTER::HorseSummon`). A pet looks at its owner. A mount looks where its rider looked, as it did under it (**on
    /// purpose not the original**, which turned the horse the other way; the user's wish of 2026-12-24). Returns its VID.
    pub fn summon_companion(&mut self, world: &World, owner: &CompanionOwner, kind: CompanionKind, table: &MobTable, now_ms: u32, vid: u32) -> u32 {
        let area = SpawnArea { min_x: owner.x - APPEAR_SPREAD_UNITS, min_y: owner.y - APPEAR_SPREAD_UNITS, max_x: owner.x + APPEAR_SPREAD_UNITS, max_y: owner.y + APPEAR_SPREAD_UNITS };
        let (x, y) = random_point_in(&area, &mut self.random);
        let rule = Arc::new(SpawnRule { kind: SpawnKind::Monster, aggressive: false, area, facing_degrees: None, respawn_seconds: 0, percent: 100, count: 1, vnum: table.vnum });
        let facing_degrees = match kind {
            CompanionKind::Pet => crate::mob_ai::facing_degrees((x, y), (owner.x, owner.y)),
            CompanionKind::Mount => owner.facing_degrees,
        };
        let spawn = PlannedSpawn { vnum: table.vnum, x, y, facing_degrees, home: area, aggressive: false, respawn_seconds: 0, group_slot: None, group_order: 0, rule };
        let motion = kind.motion(self.catalog.as_ref().map(|catalog| catalog.motions.get(table.vnum)).unwrap_or_default());
        let mut companion = NonPlayer::new(vid, owner.map_index, &spawn, table, motion, now_ms, &mut self.random);
        companion.accompany(kind, owner.vid, &owner.name, owner.empire, now_ms, first_stroll_pause_ms(&mut self.random));
        world.spawn_non_player(vid, companion.map_index, companion.x, companion.y, companion.appearance_packets());
        self.mobs.insert(vid, companion);
        vid
    }

    /// The companion `vid` leaves the world.
    pub fn dismiss_companion(&mut self, world: &World, vid: u32) {
        if self.mobs.get(&vid).is_some_and(|mob| mob.companion.is_some()) {
            self.mobs.remove(&vid);
            world.despawn_non_player(vid);
        }
    }

    /// Companions go with their owners, each kind in its own way.
    fn lead_companions(&mut self, world: &World, now_ms: u32, players: &[PlayerSnapshot]) {
        for animal in self.mobs.values_mut() {
            let shown = match animal.companion.map(|companion| companion.kind) {
                Some(CompanionKind::Pet) => lead_pet(animal, world, now_ms, players),
                Some(CompanionKind::Mount) => lead_mount(animal, world, now_ms, players, &mut self.random),
                None => None,
            };
            if let Some(movement) = shown {
                world.move_non_player(animal.vid, animal.x, animal.y, &movement, animal.appearance_packets());
            }
        }
    }

    pub fn len(&self) -> usize {
        self.mobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.mobs.is_empty()
    }
}

impl NonPlayer {
    /// A monster without hit points falls and everybody in sight sees it (original `CHARACTER::Dead`).
    fn fall_when_beaten(&mut self, world: &World, now_ms: u32) -> Option<KillReport> {
        (self.hit_points == 0).then(|| {
            self.life = Life::Dying { remove_at_ms: now_ms + CORPSE_LINGER_MS };
            world.broadcast_around(self.vid, combat::dead_packet(self.vid));
            KillReport { vid: self.vid, vnum: self.vnum, level: self.level, experience: self.table.exp, gold_minimum: self.table.gold_min, gold_maximum: self.table.gold_max, drop_item_vnum: self.table.drop_item_vnum, x: self.x, y: self.y, damage_by_player: self.damage_by_player.iter().map(|(player, damage)| (*player, *damage)).collect(), map_index: self.map_index, table: self.table.clone() }
        })
    }
}

/// Original `CPetActor::Update`: a pet looks where its owner is, on its way too. Returns the packets of a new walk. The pet of a
/// fallen owner leaves; the owner's connection sends it away, because the pet's item changes with it.
fn lead_pet(pet: &mut NonPlayer, world: &World, now_ms: u32, players: &[PlayerSnapshot]) -> Option<Vec<u8>> {
    let companion = pet.companion.as_mut().filter(|companion| time_reached(now_ms, companion.next_look_at_ms))?;
    companion.next_look_at_ms = now_ms.wrapping_add(FOLLOW_INTERVAL_MS);
    let owner_vid = companion.owner_vid;
    // An owner that left takes its companions along (`companions::SummonedCompanion`).
    let owner = players.iter().find(|player| player.vid == owner_vid)?;
    if owner.vitals.is_dead() {
        world.notify(owner_vid, PlayerEvent::PetLeaves);
        return None;
    }
    let owner_position = (owner.x, owner.y);
    match pet_follow_step(pet.current_position(now_ms), owner_position, pet.map_index == owner.map_index) {
        FollowStep::Stay => None,
        FollowStep::Walk { to } => pet.follow_owner(now_ms, to, owner_position, true),
        FollowStep::Run { to } => pet.follow_owner(now_ms, to, owner_position, false),
        FollowStep::Reappear { at } => {
            reappear(pet, world, owner.map_index, at);
            None
        }
    }
}

/// Original `StateHorse` with the states around it: a mount looks at its owner only between two walks. Returns the packets of a
/// new walk. Only an owner who is suddenly somewhere else interrupts it.
fn lead_mount(mount: &mut NonPlayer, world: &World, now_ms: u32, players: &[PlayerSnapshot], random: &mut fastrand::Rng) -> Option<Vec<u8>> {
    let companion = mount.companion?;
    let owner = players.iter().find(|player| player.vid == companion.owner_vid)?;
    let owner_position = owner.current_position(now_ms);
    let place = mount.current_position(now_ms);
    if mount.map_index != owner.map_index || is_left_behind(place, owner_position) {
        let at = approach_point(place, owner_position, mount_approach_distance(random), f32::MAX);
        reappear(mount, world, owner.map_index, at);
        mount.companion.as_mut()?.next_look_at_ms = now_ms.wrapping_add(FOLLOW_INTERVAL_MS);
        return None;
    }
    if !time_reached(now_ms, companion.next_look_at_ms) {
        return None;
    }
    mount.look_after_owner(now_ms, owner_position, owner.heading(now_ms), random)
}

/// The companion vanishes where it is and is at another place at once.
fn reappear(companion: &mut NonPlayer, world: &World, map_index: i32, place: (i32, i32)) {
    world.despawn_non_player(companion.vid);
    companion.put_at(map_index, place);
    world.spawn_non_player(companion.vid, companion.map_index, companion.x, companion.y, companion.appearance_packets());
}

/// The light that flies from `from_vid` to the one who gains points.
pub fn gain_packet(gain: HitGain, from_vid: u32, to_vid: u32) -> Vec<u8> {
    let kind = match gain {
        HitGain::HitPoints(_) => FLY_HP_SMALL,
        HitGain::SpellPoints(_) => FLY_SP_SMALL,
    };
    combat::fly_packet(kind, from_vid, to_vid)
}

/// Tells the players what a killed monster brings them: everybody who hurt it a share of its experience (original
/// `DistributeExp`; a party divides its share among its members), the one who did the most damage its drops (original: the attacker `DistributeExp` returns).
pub fn credit_kill(world: &World, parties: &Mutex<PartyRegistry>, kill: &KillReport) {
    debug!(vnum = kill.vnum, "a monster was killed");
    let shares = parties.lock().expect("parties poisoned").share_experience(kill.experience, &kill.damage_by_player, kill.map_index, kill.x, kill.y);
    for (player_vid, share) in shares {
        world.notify(player_vid, PlayerEvent::KillCredit { experience: share, monster_level: kill.level });
    }
    let top_attacker = kill.damage_by_player.iter().max_by_key(|(_, damage)| *damage).map(|(player_vid, _)| *player_vid);
    if let Some(player_vid) = top_attacker {
        world.notify(player_vid, PlayerEvent::Loot { kill: Box::new(kill.clone()) });
    }
}

/// A monster hits a player: everybody in sight sees the damage number, the player gets its new hit points, and
/// a killing blow makes it fall (original `CHARACTER::Attack` + `Damage`). The attack motion was sent before.
/// Returns what the player threw back at the monster.
fn strike_player(world: &World, mob: &NonPlayer, player: &PlayerSnapshot, random: &mut fastrand::Rng) -> Option<Reflection> {
    let hit = combat::plain_hit(mob.strike_kind(), &mob.attacker_profile(), &player.defender, player.vitals.snapshot().hit_points, random);
    let after = player.vitals.take_damage(i64::from(hit.damage))?;
    player.vitals.note_blow();
    for packet in combat::hit_packets(player.vid, &hit) {
        world.broadcast_around(player.vid, packet);
    }
    // A blocked or dodged blow changes nothing.
    if !hit.is_avoided() {
        world.send_to(player.vid, combat::hit_points_change_packet(player.vid, -i64::from(hit.damage), after.hit_points));
    }
    if after.killed {
        world.broadcast_around(player.vid, combat::dead_packet(player.vid));
    }
    (hit.reflected_damage > 0).then_some(Reflection { mob_vid: mob.vid, player_vid: player.vid, damage: hit.reflected_damage })
}

#[cfg(test)]
#[path = "../../../tests/unit/game/population.rs"]
mod tests;
