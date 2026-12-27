//! A monster or NPC in the world: what it is, how it looks to a client, how it moves and how it thinks.
//!
//! The population (`population.rs`) owns the mobs and gives them beats; the pure helpers live in `mob_ai.rs`
//! (distances, targets, steps) and `metin_stone.rs` (stages of a stone).
//!
//! Movement is kept in real time like in the original: a walk has a start, a destination and a duration, and
//! [`NonPlayer::current_position`] says where the mob is on the way. Decisions use that position, so what the
//! server believes and what the clients animate stay together.

use hyunasf_protocol::generated::constants::{AIFLAG_AGGRESSIVE, BATTLE_TYPE_MAGIC, BATTLE_TYPE_RANGE, IMMUNE_REFLECT, IMMUNE_SLOW, IMMUNE_STUN, MOB_RESIST_POISON, WALKMODE_RUN, WALKMODE_WALK};
use hyunasf_protocol::generated::game_to_client::{CharacterAdd, CharacterAdditionalInfo, CharacterUpdate, Move, Target, WalkMode};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::MobTable;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tracing::debug;

use crate::companions::{self, CompanionKind};
use crate::ailments::{self, Ailment, AilmentKind, Ailments, SLOW_SPEED_LOSS, Throb};
use crate::combat::{AttackerProfile, DefenderProfile, ElementPercents, StrikeKind, WeaponResists};
use crate::connection::MOVE_FUNCTION_WALK;
use crate::map_regions::empire_of_map;
use crate::mob_ai::{self, ATTACK_RANGE_TOLERANCE, DEFAULT_AGGRESSIVE_SIGHT_UNITS, DEFAULT_ATTACK_RANGE_UNITS, LEASH_DISTANCE_UNITS, MAXIMUM_CHASE_STEP_UNITS, REAIM_DISTANCE_UNITS, REAIM_INTERVAL_MS, TARGET_SCAN_INTERVAL_MS, WalkPath};
use crate::mob_elements::MobElements;
use crate::motion_data::{MobMotion, calculate_duration};
use crate::spawn_planner::PlannedSpawn;
use crate::spawn_rules::SpawnArea;
use crate::world::{Heading, PlayerSnapshot};

/// Character types a mob table entry can have (original `CHAR_TYPE_*`); the client uses the same numbers.
pub const MOB_KIND_MONSTER: u8 = 0;
pub const MOB_KIND_NPC: u8 = 1;
pub const MOB_KIND_STONE: u8 = 2;
/// `FUNC_WAIT` of the move packet: the monster stands at the given place.
const MOVE_FUNCTION_WAIT: u8 = 0;
/// `FUNC_ATTACK` of the move packet: the monster plays its attack motion.
const MOVE_FUNCTION_ATTACK: u8 = 2;

/// A wandering mob walks 300 to 700 units in a random direction (original `__StateIdle_Monster`), but only one
/// idle beat in seven.
const WANDER_DISTANCE_UNITS: std::ops::RangeInclusive<i32> = 300..=700;
const WANDER_ONE_IN: u32 = 7;
/// Seconds between two idle beats: 3 to 5, and 1 to 3 for aggressive monsters (they look around more often).
const IDLE_BEAT_SECONDS: std::ops::RangeInclusive<u32> = 3..=5;
const AGGRESSIVE_IDLE_BEAT_SECONDS: std::ops::RangeInclusive<u32> = 1..=3;
/// A wandering mob drifts at most this far outside the area it spawned in (the original has no area but checks
/// the terrain, which is not read yet).
const TERRITORY_MARGIN_UNITS: i32 = 1_500;
/// How far a mob that spawned on an exact spot wanders from it.
const POINT_WANDER_RADIUS_UNITS: i32 = 600;
/// A group member that is farther than this from its leader walks back to it (original: `Follow` beyond 1000),
/// stopping 150 to 400 units short of it.
const GROUP_FOLLOW_DISTANCE_UNITS: f32 = 1_000.0;
const GROUP_FOLLOW_STOP_UNITS: std::ops::RangeInclusive<i32> = 150..=400;
/// How long a monster waits for a target that is dead or protected before it gives it up (a player that
/// restarts is back within about ten seconds).
const TARGET_MEMORY_MS: u32 = 30_000;
/// A chasing monster far from where it was last hit gives up and walks back to that place (original `Follow` and
/// `Return`): when it has not been hit for 15 seconds and is more than 5000 units from the place of the last hit.
const RETURN_AFTER_LAST_HIT_MS: u32 = 15_000;
const RETURN_FROM_LAST_HIT_UNITS: f32 = 5_000.0;
/// ... and whatever happened, a monster that got farther than 8000 units from its spawn place goes back to it
/// (original `ENABLE_AGGR_MOB_AWAY_FIX`).
const RETURN_FROM_SPAWN_UNITS: f32 = 8_000.0;
/// A rotation step of the move packet in degrees.
const ROTATION_STEP_DEGREES: f32 = 5.0;

/// `now` is at or after `deadline`, for clocks that wrap around.
pub fn time_reached(now_ms: u32, deadline_ms: u32) -> bool {
    now_ms.wrapping_sub(deadline_ms) <= u32::MAX / 2
}

/// A walk a mob starts: where to, how long it takes and which way it faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WanderStep {
    pub x: i32,
    pub y: i32,
    pub duration_ms: u32,
    pub facing_degrees: u16,
}

/// What a monster decided to do in one beat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobAction {
    /// Walk or run somewhere (wandering or chasing).
    Walk(WanderStep),
    /// Strike the player with this VID; the monster stands where it is now (`x`, `y` of the mob).
    Strike { victim: u32 },
}

/// Where a mob is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Life {
    Alive,
    /// Dead and lying there until `remove_at_ms`.
    Dying { remove_at_ms: u32 },
    /// Gone from the world, comes back at `respawn_at_ms`.
    WaitingForRespawn { respawn_at_ms: u32 },
}

/// What makes a mob the pet or the waiting mount of a player.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Companion {
    pub kind: CompanionKind,
    pub owner_vid: u32,
    /// When it looks for its owner again.
    pub next_look_at_ms: u32,
    /// Where the owner was when the pet set out after it.
    aimed_at: Option<(i32, i32)>,
    /// When the mount may wander about again.
    pub(crate) next_stroll_at_ms: u32,
    /// When the mount last picked another side of its owner to stop at (original `m_dwLastChangeAttackPositionTime`).
    changed_side_at_ms: Option<u32>,
    is_walking_mode: bool,
}

/// A monster or NPC in the world.
#[derive(Debug, Clone)]
pub struct NonPlayer {
    pub vid: u32,
    pub map_index: i32,
    /// Where the mob is going to be (the end of its walk); the world and new viewers use this.
    pub x: i32,
    pub y: i32,
    pub facing_degrees: u16,
    pub kind: u8,
    pub vnum: u32,
    pub name: FixedCString<25>,
    pub level: u8,
    pub empire: u8,
    pub moving_speed: i16,
    pub attack_speed: i16,
    pub home: SpawnArea,
    pub hit_points: u32,
    pub max_hit_points: u32,
    /// Original `POINT_DEF_GRADE` of a mob: level + constitution + the table's defense.
    pub defense_grade: i32,
    pub dexterity: i32,
    /// Running speed and attack time from the motion data.
    pub motion: MobMotion,
    /// The group this mob belongs to: when one member is attacked all of them fight the attacker.
    pub group: Option<u32>,
    /// Position in its group: 0 is the master whose death makes the group come back.
    pub group_order: u32,
    /// Which of the stages of a metin stone were reached (see `metin_stone.rs`).
    pub stone_level: u8,
    /// Where it came from and what it is, for coming back after a death.
    pub(crate) spawn: PlannedSpawn,
    pub(crate) table: MobTable,
    /// Its elements (`mob_elements.txt`); `None` for a monster without one.
    pub(crate) elements: Option<MobElements>,
    pub(crate) life: Life,
    path: Option<WalkPath>,
    /// When the next wander may start (server milliseconds); `None` for mobs that stand still.
    next_walk_at_ms: Option<u32>,
    /// Attacks on sight (the spawn rule says so, or the mob table flags it).
    aggressive: bool,
    /// The player this monster fights (its VID); set by an attack on the monster, by a group mate or by spotting
    /// somebody.
    target: Option<u32>,
    /// The monster just found a target on its own: its group is to be told.
    announce_target: bool,
    next_attack_at_ms: u32,
    next_scan_at_ms: u32,
    /// Where the current run was aimed at and when it may be aimed again.
    aimed_at: Option<(i32, i32)>,
    next_aim_at_ms: u32,
    /// Damage dealt to this mob by each player (VID), for sharing the experience.
    pub damage_by_player: std::collections::HashMap<u32, u32>,
    /// Where the monster spawned, where it stood when it was last hit, and when that was (original
    /// `m_posSpawnPosition`, `m_posLastAttacked`, `m_dwLastAttackedTime`).
    spawn_position: (i32, i32),
    last_hit_position: (i32, i32),
    last_hit_at_ms: u32,
    /// The monster gave up and is walking back to this place; its group is told to do the same.
    returned_to: Option<(i32, i32)>,
    /// A group mate told this monster to walk back to this place.
    ordered_return: Option<(i32, i32)>,
    /// Since when the target cannot be hurt (dead or just revived); the monster gives up after a while.
    waiting_since_ms: Option<u32>,
    /// Stun, poison and the like. A stunned monster neither walks nor strikes, a slowed one walks slower.
    ailments: Ailments,
    /// Set for an animal that goes with a player (see [`crate::companions`]).
    pub(crate) companion: Option<Companion>,
}

impl NonPlayer {
    /// A mob of the given table entry at its planned place. Only monsters with a moving speed wander; NPCs,
    /// metin stones, doors and the like stand where they are put.
    pub fn new(vid: u32, map_index: i32, spawn: &PlannedSpawn, table: &MobTable, motion: MobMotion, now_ms: u32, random: &mut fastrand::Rng) -> Self {
        let wanders = table.kind == MOB_KIND_MONSTER && table.moving_speed > 0;
        Self {
            vid,
            map_index,
            x: spawn.x,
            y: spawn.y,
            facing_degrees: spawn.facing_degrees,
            kind: table.kind,
            vnum: spawn.vnum,
            name: table.locale_name,
            level: table.level,
            // An NPC the table gives no empire belongs to the empire of its map (original `SpawnMob`).
            empire: if table.empire == 0 && table.kind == MOB_KIND_NPC { empire_of_map(map_index) } else { table.empire },
            moving_speed: table.moving_speed,
            attack_speed: table.attack_speed,
            home: spawn.home,
            hit_points: table.max_hp,
            max_hit_points: table.max_hp,
            defense_grade: i32::from(table.level) + i32::from(table.con) + i32::from(table.def),
            dexterity: i32::from(table.dex),
            motion,
            group: None,
            group_order: spawn.group_order,
            stone_level: 0,
            spawn: spawn.clone(),
            table: table.clone(),
            elements: None,
            life: Life::Alive,
            path: None,
            // Not all mobs start walking in the same instant.
            next_walk_at_ms: wanders.then(|| now_ms + random.u32(1_000..=5_000)),
            aggressive: spawn.aggressive || table.ai_flag & AIFLAG_AGGRESSIVE != 0,
            target: None,
            announce_target: false,
            next_attack_at_ms: now_ms,
            next_scan_at_ms: now_ms,
            aimed_at: None,
            next_aim_at_ms: now_ms,
            spawn_position: (spawn.x, spawn.y),
            last_hit_position: (spawn.x, spawn.y),
            last_hit_at_ms: 0,
            returned_to: None,
            ordered_return: None,
            waiting_since_ms: None,
            ailments: Ailments::default(),
            companion: None,
            damage_by_player: std::collections::HashMap::new(),
        }
    }

    /// Where the mob is right now: on its way between the start of its walk and the destination.
    pub fn current_position(&self, now_ms: u32) -> (i32, i32) {
        self.path.map_or((self.x, self.y), |path| path.position((self.x, self.y), now_ms))
    }

    fn is_walking(&self, now_ms: u32) -> bool {
        self.path.is_some_and(|path| path.is_underway(now_ms))
    }

    /// Starts a walk from where the mob is now to `destination`.
    fn begin_walk(&mut self, now_ms: u32, destination: (i32, i32)) -> WanderStep {
        self.begin_walk_at(now_ms, destination, self.motion.run_speed)
    }

    /// The same at `standard_speed` world units per second.
    fn begin_walk_at(&mut self, now_ms: u32, destination: (i32, i32), standard_speed: f32) -> WanderStep {
        let from = self.current_position(now_ms);
        // Original `CalculateMoveDuration`: the time at the standard speed, scaled by the moving speed.
        let standard_duration_ms = (mob_ai::distance(from, destination) / standard_speed * 1000.0) as i32;
        let duration_ms = calculate_duration(i32::from(self.current_moving_speed()), standard_duration_ms).max(0) as u32;
        let facing_degrees = mob_ai::facing_degrees(from, destination);
        self.path = Some(WalkPath { from, started_ms: now_ms, duration_ms });
        (self.x, self.y, self.facing_degrees) = (destination.0, destination.1, facing_degrees);
        WanderStep { x: destination.0, y: destination.1, duration_ms, facing_degrees }
    }

    /// The mob stops where it is.
    fn stand_still(&mut self, now_ms: u32) {
        (self.x, self.y) = self.current_position(now_ms);
        self.path = None;
        self.aimed_at = None;
    }

    /// Original `EncodeInsertPacket`: a client learns about a mob with `CHARACTER_ADD`, and NPCs additionally
    /// carry their name in `CHAR_ADDITIONAL_INFO`. The position is the end of the walk the mob is on. Clients take
    /// whoever appears for running, so a pet that walks says so right away; the original sends the mode only together
    /// with a step it is in the middle of, here the mode is part of the look the world keeps.
    pub fn appearance_packets(&self) -> Vec<u8> {
        let add = CharacterAdd {
            header: game_to_client::CHARACTER_ADD,
            vid: self.vid,
            angle: f32::from(self.facing_degrees),
            x: self.x,
            y: self.y,
            kind: self.kind,
            race_num: self.vnum,
            moving_speed: self.companion.and_then(|companion| companion.kind.shown_moving_speed()).unwrap_or(self.current_moving_speed().clamp(0, i16::from(u8::MAX)) as u8),
            attack_speed: self.attack_speed.clamp(0, i16::from(u8::MAX)) as u8,
            affect_flag: self.ailments.affect_flags(),
            ..CharacterAdd::default()
        };
        let mut bytes = add.to_wire_bytes();
        if self.kind == MOB_KIND_NPC {
            let info = CharacterAdditionalInfo { header: game_to_client::CHAR_ADDITIONAL_INFO, vid: self.vid, name: self.name, empire: self.empire, level: u32::from(self.level), ..CharacterAdditionalInfo::default() };
            bytes.extend(info.to_wire_bytes());
        }
        if self.companion.is_some_and(|companion| companion.is_walking_mode) {
            bytes.extend(self.walk_mode_packet(true));
        }
        bytes
    }

    /// Tells clients whether the mob walks or runs when it moves from now on.
    fn walk_mode_packet(&self, walks: bool) -> Vec<u8> {
        WalkMode { header: game_to_client::WALK_MODE, vid: self.vid, mode: if walks { WALKMODE_WALK } else { WALKMODE_RUN } as u8 }.to_wire_bytes()
    }

    /// The moving speed with what slowness takes off it.
    fn current_moving_speed(&self) -> i16 {
        if self.ailments.has(AilmentKind::Slow) { (self.moving_speed - SLOW_SPEED_LOSS).max(0) } else { self.moving_speed }
    }

    /// Original `UpdatePacket`: the conditions of the mob changed.
    pub fn update_packet(&self) -> Vec<u8> {
        CharacterUpdate {
            header: game_to_client::CHARACTER_UPDATE,
            vid: self.vid,
            moving_speed: self.current_moving_speed().clamp(0, i16::from(u8::MAX)) as u8,
            attack_speed: self.attack_speed.clamp(0, i16::from(u8::MAX)) as u8,
            affect_flag: self.ailments.affect_flags(),
            ..CharacterUpdate::default()
        }
        .to_wire_bytes()
    }

    pub fn is_stunned(&self) -> bool {
        self.ailments.has(AilmentKind::Stun)
    }

    /// The mob catches an ailment from a player (original `AddAffect`). Returns what clients are told, its new
    /// condition, and that it stopped walking if it was stunned; nothing when the ailment does not take.
    pub fn catch_ailment(&mut self, ailment: Ailment, attacker_vid: u32, now_ms: u32) -> Option<Vec<u8>> {
        let venom_damage = ailments::venom_damage(self.max_hit_points, self.table.rank, i32::from(self.table.resists[MOB_RESIST_POISON as usize]));
        if !self.ailments.begin(ailment, venom_damage, attacker_vid, now_ms) {
            return None;
        }
        let mut bytes = Vec::new();
        if ailment.kind() == AilmentKind::Stun {
            self.stand_still(now_ms);
            bytes = self.move_packet(MOVE_FUNCTION_WAIT, self.x, self.y, self.facing_degrees, now_ms, 0);
        }
        bytes.extend(self.update_packet());
        Some(bytes)
    }

    /// Whether an ailment of the mob is over just now; it is told only once.
    pub fn take_ended_ailments(&mut self, now_ms: u32) -> bool {
        self.ailments.take_ended(now_ms)
    }

    /// The pain of its ailments that is due.
    pub fn take_throbs(&mut self, now_ms: u32) -> Vec<Throb> {
        self.ailments.take_throbs(now_ms)
    }

    /// `GC_TARGET`: the health bar of the mob and the power of its elements (a HyunaSF field; Owsap v6.2.6 `bElement`).
    pub fn target_packet(&self) -> Vec<u8> {
        let percent = self.health_percent();
        Target { header: game_to_client::TARGET, vid: self.vid, hp_percent: percent as u8, min_hp: self.hit_points.min(i32::MAX as u32) as i32, max_hp: self.max_hit_points.min(i32::MAX as u32) as i32, elements: self.elements.unwrap_or_default().powers.0.map(|power| power.clamp(0, 100) as u8) }.to_wire_bytes()
    }

    pub fn health_percent(&self) -> u32 {
        if self.max_hit_points == 0 { 0 } else { (u64::from(self.hit_points) * 100 / u64::from(self.max_hit_points)) as u32 }
    }

    /// The packet that makes clients show the mob walking `step`.
    pub fn step_packet(&self, step: &WanderStep, now_ms: u32) -> Vec<u8> {
        self.move_packet(MOVE_FUNCTION_WALK, step.x, step.y, step.facing_degrees, now_ms, step.duration_ms)
    }

    /// The packet of the attack motion: a move packet with the attack function at the monster's place.
    pub fn attack_packet(&self, now_ms: u32) -> Vec<u8> {
        self.move_packet(MOVE_FUNCTION_ATTACK, self.x, self.y, self.facing_degrees, now_ms, 0)
    }

    fn move_packet(&self, function: u8, x: i32, y: i32, facing_degrees: u16, now_ms: u32, duration_ms: u32) -> Vec<u8> {
        Move { header: game_to_client::MOVE, func: function, arg: 0, rot: (f32::from(facing_degrees) / ROTATION_STEP_DEGREES) as u8, vid: self.vid, x, y, time: now_ms, duration: duration_ms }.to_wire_bytes()
    }

    /// The player with this VID is the one this monster fights (only monsters fight, and only one at a time).
    pub fn set_target(&mut self, player_vid: u32) {
        if self.target.is_none() && self.kind == MOB_KIND_MONSTER && self.life == Life::Alive {
            self.target = Some(player_vid);
        }
    }

    /// The VID the monster found on its own since the last call; the population tells its group.
    pub fn take_found_target(&mut self) -> Option<u32> {
        if std::mem::take(&mut self.announce_target) { self.target } else { None }
    }

    /// The monster was hit just now (original `SetLastAttacked`).
    pub fn note_hit(&mut self, now_ms: u32) {
        self.last_hit_position = self.current_position(now_ms);
        self.last_hit_at_ms = now_ms;
    }

    /// The place the monster gave up and walks back to since the last call (its group is told).
    pub fn take_returned(&mut self) -> Option<(i32, i32)> {
        self.returned_to.take()
    }

    /// A group mate gave up: this monster walks back too (original `PM_RETURN`).
    pub fn order_return(&mut self, place: (i32, i32)) {
        if self.target.is_some() {
            self.ordered_return = Some(place);
        }
    }

    /// Original `Return`: the target is forgotten and the monster walks to `place`; it wanders on from there.
    fn give_up_and_return(&mut self, now_ms: u32, place: (i32, i32), random: &mut fastrand::Rng) -> MobAction {
        debug!(monster = self.vid, ?place, "a monster gives up the chase and walks back");
        self.target = None;
        self.aimed_at = None;
        self.waiting_since_ms = None;
        let step = self.begin_walk(now_ms, place);
        self.next_walk_at_ms = Some(now_ms + step.duration_ms + self.idle_pause_ms(random));
        MobAction::Walk(step)
    }

    /// Where a chasing monster has to go back to, if it went too far (see the constants).
    fn return_place(&self, now_ms: u32, position: (i32, i32), is_leader: bool) -> Option<(i32, i32)> {
        if mob_ai::distance(position, self.spawn_position) > RETURN_FROM_SPAWN_UNITS {
            return Some(self.spawn_position);
        }
        let not_hit_for_long = now_ms.wrapping_sub(self.last_hit_at_ms) >= RETURN_AFTER_LAST_HIT_MS && time_reached(now_ms, self.last_hit_at_ms);
        (is_leader && not_hit_for_long && mob_ai::distance(self.last_hit_position, position) > RETURN_FROM_LAST_HIT_UNITS).then_some(self.last_hit_position)
    }

    /// The races this monster belongs to (the mob table's race flags).
    pub fn race_flags(&self) -> u32 {
        self.table.race_flag
    }

    /// What this monster's attacks are worth (original `CalcMeleeDamage` for NPCs).
    pub fn attacker_profile(&self) -> AttackerProfile {
        let blow = AttackerProfile::monster(i32::from(self.level), i32::from(self.table.str), self.dexterity, (self.table.damage_range[0] as i32, self.table.damage_range[1] as i32), self.table.dam_multiply);
        AttackerProfile { mob_elements: self.elements.unwrap_or_default().powers, resists_reflection: self.table.immune_flag & IMMUNE_REFLECT != 0, ..blow }
    }

    /// How this monster's hits reach their victim (original `CHARACTER::Attack`, by the battle type). The original
    /// has no plain hit for the type `SPECIAL`; here such a monster strikes in melee.
    pub fn strike_kind(&self) -> StrikeKind {
        match u32::from(self.table.battle_type) {
            BATTLE_TYPE_RANGE => StrikeKind::Range,
            BATTLE_TYPE_MAGIC => StrikeKind::Magic,
            _ => StrikeKind::Melee,
        }
    }

    /// What the damage formula needs to know about this mob as a victim; the resistances are the mob table's
    /// (original `ApplyMobAttribute`).
    pub fn defender_profile(&self) -> DefenderProfile {
        let base = match self.kind {
            MOB_KIND_STONE => DefenderProfile::metin_stone(self.dexterity, self.defense_grade, self.race_flags()),
            _ => DefenderProfile::monster(self.dexterity, self.defense_grade, self.race_flags()),
        };
        // The order of the original `MOB_RESIST_*`.
        let [sword, two_handed, dagger, bell, fan, bow, fire, electricity, magic, wind, _poison] = self.table.resists.map(i32::from);
        DefenderProfile {
            level: i32::from(self.level),
            // A claw counts as a dagger (original `USE_MOB_CLAW_AS_DAGGER`).
            weapon_resists: WeaponResists { sword, two_handed, dagger, bell, fan, claw: dagger, bow },
            magic_resist_percent: magic,
            // The monster table knows three of the elements; the element table knows all of them.
            element_resists: self.elements.map_or(ElementPercents([electricity, fire, 0, wind, 0, 0]), |elements| elements.resists),
            mob_elements: self.elements.unwrap_or_default().powers,
            is_stun_immune: self.table.immune_flag & IMMUNE_STUN != 0,
            is_slow_immune: self.table.immune_flag & IMMUNE_SLOW != 0,
            is_stunned: self.is_stunned(),
            is_slowed: self.ailments.has(AilmentKind::Slow),
            had_venom: self.ailments.had_venom(),
            ..base
        }
    }

    fn attack_range(&self) -> i32 {
        if self.table.attack_range > 0 { i32::from(self.table.attack_range) } else { DEFAULT_ATTACK_RANGE_UNITS }
    }

    fn sight(&self) -> i32 {
        if self.table.aggressive_sight > 0 { i32::from(self.table.aggressive_sight) } else { DEFAULT_AGGRESSIVE_SIGHT_UNITS }
    }

    /// One beat of thinking (original `StateIdle` / `StateBattle`): keep or give up the target, look for a new one,
    /// strike when close enough, otherwise run towards it, and without a target wander. Returns at most one action.
    pub fn think(&mut self, now_ms: u32, players: &[PlayerSnapshot], leader_position: Option<(i32, i32)>, random: &mut fastrand::Rng) -> Option<MobAction> {
        if self.life != Life::Alive || self.kind != MOB_KIND_MONSTER || self.is_stunned() {
            return None;
        }
        let position = self.current_position(now_ms);
        // A group mate gave up: walk back with it.
        if let Some(place) = self.ordered_return.take() {
            return Some(self.give_up_and_return(now_ms, place, random));
        }
        // Keep the target only while it lives, stays on the map and within the leash.
        if let Some(target_vid) = self.target {
            let reason = match players.iter().find(|player| player.vid == target_vid) {
                None => Some("it left the world"),
                Some(player) if player.map_index != self.map_index => Some("it left the map"),
                Some(player) if mob_ai::distance(position, (player.x, player.y)) >= LEASH_DISTANCE_UNITS => Some("it is too far"),
                Some(_) => None,
            };
            // A target that is dead or just stood up (half invisible) is not given up at once: the monster keeps
            // it in mind for a while and fights on when it can be hurt again. A target that camouflages itself is no
            // such case: who is chased already stays chased (original `StateBattle` does not ask for the camouflage).
            let hidden = players.iter().find(|player| player.vid == target_vid).is_some_and(|player| player.vitals.is_dead() || player.vitals.is_protected());
            let reason = if reason.is_none() && hidden {
                let waiting_since = *self.waiting_since_ms.get_or_insert(now_ms);
                (now_ms.wrapping_sub(waiting_since) > TARGET_MEMORY_MS).then_some("it stayed out of reach too long")
            } else {
                self.waiting_since_ms = None;
                reason
            };
            if let Some(reason) = reason {
                self.waiting_since_ms = None;
                debug!(monster = self.vid, target = target_vid, reason, "a monster gives up its target");
                self.target = None;
                self.aimed_at = None;
                // It goes on wandering from where it stands (the original does not send monsters home).
                self.next_walk_at_ms = (self.moving_speed > 0).then(|| now_ms + self.idle_pause_ms(random));
            }
        }
        // Aggressive monsters look around from time to time.
        if self.target.is_none() && self.aggressive && time_reached(now_ms, self.next_scan_at_ms) {
            self.next_scan_at_ms = now_ms + TARGET_SCAN_INTERVAL_MS;
            self.target = mob_ai::nearest_target(self.map_index, position, self.sight(), players).map(|player| player.vid);
            self.announce_target = self.target.is_some();
        }
        let Some(target_vid) = self.target else {
            return self.plan_wander(now_ms, leader_position, random).map(MobAction::Walk);
        };
        let target = players.iter().find(|player| player.vid == target_vid)?;
        // A dead or half invisible target: the monster waits (see above) and does nothing until it can be hurt.
        if target.vitals.is_dead() || target.vitals.is_protected() {
            return None;
        }
        let target_position = (target.x, target.y);
        let distance = mob_ai::distance(position, target_position);
        let range = self.attack_range() as f32;

        if distance <= range * ATTACK_RANGE_TOLERANCE {
            if !time_reached(now_ms, self.next_attack_at_ms) {
                return None;
            }
            self.next_attack_at_ms = now_ms + mob_ai::attack_interval_ms(self.attack_speed, self.motion.attack_duration_ms);
            self.facing_degrees = mob_ai::facing_degrees(position, target_position);
            self.stand_still(now_ms);
            return Some(MobAction::Strike { victim: target_vid });
        }
        if self.moving_speed <= 0 {
            return None; // cannot run (a monster that never moves)
        }
        // Too far from home or from where it was last hit: it gives up and goes back (and its group with it).
        if let Some(place) = self.return_place(now_ms, position, leader_position.is_none()) {
            self.returned_to = Some(place);
            return Some(self.give_up_and_return(now_ms, place, random));
        }
        // Run on; aim again when the run is over or the target moved far from where the run was aimed.
        let target_moved = self.aimed_at.is_none_or(|aim| mob_ai::distance(aim, target_position) > REAIM_DISTANCE_UNITS && time_reached(now_ms, self.next_aim_at_ms));
        if self.is_walking(now_ms) && !target_moved {
            return None;
        }
        let destination = mob_ai::approach_point(position, target_position, range * 0.5, MAXIMUM_CHASE_STEP_UNITS);
        if destination == position {
            return None;
        }
        self.aimed_at = Some(target_position);
        self.next_aim_at_ms = now_ms + REAIM_INTERVAL_MS;
        Some(MobAction::Walk(self.begin_walk(now_ms, destination)))
    }

    /// Turns the mob into a companion of the player `owner_vid`. Whatever its table says, it is nobody's enemy.
    pub(crate) fn accompany(&mut self, kind: CompanionKind, owner_vid: u32, owner_name: &str, empire: u8, now_ms: u32, first_stroll_pause_ms: u32) {
        self.kind = MOB_KIND_NPC;
        self.name = companions::companion_name(owner_name);
        self.empire = empire;
        self.companion = Some(Companion { kind, owner_vid, next_look_at_ms: now_ms.wrapping_add(companions::FOLLOW_INTERVAL_MS), aimed_at: None, next_stroll_at_ms: now_ms.wrapping_add(first_stroll_pause_ms), changed_side_at_ms: None, is_walking_mode: false });
    }

    /// The pet sets out for `destination`, beside its owner who is at `owner_position`. Returns the packets that show
    /// it, or nothing when it is on its way there already.
    pub(crate) fn follow_owner(&mut self, now_ms: u32, destination: (i32, i32), owner_position: (i32, i32), walks: bool) -> Option<Vec<u8>> {
        let is_on_its_way = self.is_walking(now_ms);
        let companion = self.companion.as_mut()?;
        if is_on_its_way && companion.aimed_at == Some(owner_position) {
            return None;
        }
        companion.aimed_at = Some(owner_position);
        Some(self.set_out(now_ms, destination, walks))
    }

    /// One look of a mount at its owner (original `CHARACTER::StateHorse`, `CHARACTER::Follow`): it goes after an owner who is
    /// away and wanders about near one who is not. Whoever sets out does not look again before it has arrived and rested.
    /// Returns the packets that show what it does.
    pub(crate) fn look_after_owner(&mut self, now_ms: u32, owner: (i32, i32), owner_heading: Option<Heading>, random: &mut fastrand::Rng) -> Option<Vec<u8>> {
        let position = self.current_position(now_ms);
        let distance = mob_ai::distance(position, owner);
        let companion = self.companion.as_mut()?;
        companion.next_look_at_ms = now_ms.wrapping_add(companions::FOLLOW_INTERVAL_MS);
        if distance < companions::MOUNT_START_FOLLOWING_UNITS {
            if !time_reached(now_ms, companion.next_stroll_at_ms) {
                return None;
            }
            let (destination, pause_ms) = companions::plan_stroll(position, random);
            companion.next_stroll_at_ms = now_ms.wrapping_add(pause_ms);
            return Some(self.set_out_and_rest(now_ms, destination, true, companions::STROLL_BEAT_MS, random));
        }
        // Between the two distances it keeps the pace it has: only a stroll makes it walk.
        let was_walking = companion.is_walking_mode;
        let walks = was_walking && distance <= companions::MOUNT_START_RUNNING_UNITS;
        let since_side_change_ms = companion.changed_side_at_ms.map(|changed_at_ms| now_ms.wrapping_sub(changed_at_ms));
        let changes_side = companions::changes_side(distance, self.attack_range(), self.table.rank, since_side_change_ms);
        let aim = companions::meeting_point(position, self.speed_at(self.standard_speed(walks)), owner, owner_heading);
        let destination = companions::place_beside(position, aim, companions::mount_approach_distance(random), changes_side, random).filter(|destination| *destination != position);
        let Some(destination) = destination else {
            // The owner comes to it: it stays, but it has made up its mind to run.
            return (walks != was_walking).then(|| self.change_gait(walks));
        };
        if changes_side && let Some(companion) = self.companion.as_mut() {
            companion.changed_side_at_ms = Some(now_ms);
        }
        Some(self.set_out_and_rest(now_ms, destination, walks, companions::FOLLOW_INTERVAL_MS, random))
    }

    /// A mount goes to `destination` and rests there before it looks at its owner again (original: the end of `StateMove`,
    /// which is noticed with a beat of `beat_ms`).
    fn set_out_and_rest(&mut self, now_ms: u32, destination: (i32, i32), walks: bool, beat_ms: u32, random: &mut fastrand::Rng) -> Vec<u8> {
        let shown = self.set_out(now_ms, destination, walks);
        let on_the_way_ms = self.path.map_or(0, |path| path.duration_ms).div_ceil(beat_ms) * beat_ms;
        if let Some(companion) = self.companion.as_mut() {
            companion.next_look_at_ms = now_ms.wrapping_add(on_the_way_ms).wrapping_add(companions::rest_after_arrival_ms(random));
        }
        shown
    }

    /// A companion walks or runs to `destination`: the packets that show it.
    fn set_out(&mut self, now_ms: u32, destination: (i32, i32), walks: bool) -> Vec<u8> {
        let mut bytes = if self.companion.is_some_and(|companion| companion.is_walking_mode != walks) { self.change_gait(walks) } else { Vec::new() };
        let step = self.begin_walk_at(now_ms, destination, self.standard_speed(walks));
        bytes.extend(self.step_packet(&step, now_ms));
        bytes
    }

    /// Original `SetNowWalking`: the companion walks or runs from now on. Returns the packet that says so.
    fn change_gait(&mut self, walks: bool) -> Vec<u8> {
        if let Some(companion) = self.companion.as_mut() {
            companion.is_walking_mode = walks;
        }
        self.walk_mode_packet(walks)
    }

    /// The pace of the walk or the run at the moving speed 100. (The original takes the run for both when it counts the time of
    /// an NPC's way, `GetMoveMotionSpeed`; here a walking companion takes the time its walk needs.)
    fn standard_speed(&self, walks: bool) -> f32 {
        if walks { self.motion.walk_speed } else { self.motion.run_speed }
    }

    /// Original `GetMoveSpeed`: world units per second at the moving speed the mob has now.
    fn speed_at(&self, standard_speed: f32) -> f32 {
        /// Any duration does, the speed is what changes it.
        const MEASURED_DURATION: i32 = 10_000;
        standard_speed * MEASURED_DURATION as f32 / calculate_duration(i32::from(self.current_moving_speed()), MEASURED_DURATION) as f32
    }

    /// The mob is at another place from one moment to the next.
    pub(crate) fn put_at(&mut self, map_index: i32, place: (i32, i32)) {
        self.path = None;
        self.map_index = map_index;
        (self.x, self.y) = place;
    }

    /// Pause until the next idle beat.
    fn idle_pause_ms(&self, random: &mut fastrand::Rng) -> u32 {
        1_000 * random.u32(if self.aggressive { AGGRESSIVE_IDLE_BEAT_SECONDS } else { IDLE_BEAT_SECONDS })
    }

    /// One idle beat of a mob without a target (original `__StateIdle_Monster`), when it is time for one:
    /// a group member that strayed more than 1000 units from its leader walks back to it, otherwise the mob
    /// walks 300 to 700 units in a random direction one beat in seven. The mob is at the destination from now on;
    /// clients animate the walk over `duration_ms`.
    pub fn plan_wander(&mut self, now_ms: u32, leader_position: Option<(i32, i32)>, random: &mut fastrand::Rng) -> Option<WanderStep> {
        let next_walk_at_ms = self.next_walk_at_ms?;
        if !time_reached(now_ms, next_walk_at_ms) || self.is_walking(now_ms) {
            return None;
        }
        self.next_walk_at_ms = Some(now_ms + self.idle_pause_ms(random));
        let position = self.current_position(now_ms);
        if let Some(leader) = leader_position.filter(|leader| mob_ai::distance(position, *leader) > GROUP_FOLLOW_DISTANCE_UNITS) {
            let destination = mob_ai::approach_point(position, leader, random.i32(GROUP_FOLLOW_STOP_UNITS) as f32, f32::MAX);
            return Some(self.begin_walk(now_ms, destination));
        }
        if random.u32(0..WANDER_ONE_IN) != 0 {
            return None;
        }
        // A random direction (the game's degrees: 0 along +y, growing towards +x) and distance.
        let (angle, distance) = (f32::from(random.u16(0..360)).to_radians(), random.i32(WANDER_DISTANCE_UNITS) as f32);
        let mut destination = (position.0 + (distance * angle.sin()) as i32, position.1 + (distance * angle.cos()) as i32);
        // Out of its territory the mob turns around: the original refuses spots it cannot walk on.
        if !self.in_territory(destination) {
            let center = self.home.center();
            destination = mob_ai::approach_point(position, center, 0.0, distance);
        }
        Some(self.begin_walk(now_ms, destination))
    }

    /// The area a wandering mob stays in: where it spawned plus a margin (a circle around an exact spawn point).
    fn in_territory(&self, spot: (i32, i32)) -> bool {
        let margin = if self.home.is_point() { POINT_WANDER_RADIUS_UNITS } else { TERRITORY_MARGIN_UNITS };
        spot.0 >= self.home.min_x - margin && spot.0 <= self.home.max_x + margin && spot.1 >= self.home.min_y - margin && spot.1 <= self.home.max_y + margin
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/non_player.rs"]
mod tests;
