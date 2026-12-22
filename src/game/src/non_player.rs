//! A monster or NPC in the world: what it is, how it looks to a client, how it moves and how it thinks.
//!
//! The population (`population.rs`) owns the mobs and gives them beats; the pure helpers live in `mob_ai.rs`
//! (distances, targets, steps) and `metin_stone.rs` (stages of a stone).
//!
//! Movement is kept in real time like in the original: a walk has a start, a destination and a duration, and
//! [`NonPlayer::current_position`] says where the mob is on the way. Decisions use that position, so what the
//! server believes and what the clients animate stay together.

use hyunasf_protocol::generated::constants::{AIFLAG_AGGRESSIVE, BATTLE_TYPE_MAGIC, BATTLE_TYPE_RANGE, IMMUNE_REFLECT, IMMUNE_STUN};
use hyunasf_protocol::generated::game_to_client::{CharacterAdd, CharacterAdditionalInfo, CharacterUpdate, Move, Target};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::MobTable;
use hyunasf_protocol::wire::{FixedCString, WireCodec};
use tracing::debug;

use crate::combat::{AttackerProfile, DefenderProfile, ElementPercents, StrikeKind, WeaponResists};
use crate::connection::MOVE_FUNCTION_WALK;
use crate::map_regions::empire_of_map;
use crate::mob_ai::{self, ATTACK_RANGE_TOLERANCE, DEFAULT_AGGRESSIVE_SIGHT_UNITS, DEFAULT_ATTACK_RANGE_UNITS, LEASH_DISTANCE_UNITS, MAXIMUM_CHASE_STEP_UNITS, REAIM_DISTANCE_UNITS, REAIM_INTERVAL_MS, TARGET_SCAN_INTERVAL_MS};
use crate::motion_data::{MobMotion, calculate_duration};
use crate::spawn_planner::PlannedSpawn;
use crate::spawn_rules::SpawnArea;
use crate::world::PlayerSnapshot;

/// Character types a mob table entry can have (original `CHAR_TYPE_*`); the client uses the same numbers.
pub const MOB_KIND_MONSTER: u8 = 0;
pub const MOB_KIND_NPC: u8 = 1;
pub const MOB_KIND_STONE: u8 = 2;
/// `FUNC_WAIT` of the move packet: the monster stands at the given place.
const MOVE_FUNCTION_WAIT: u8 = 0;
/// How long a player's hit stuns a monster (original `NormalAttackAffect`: four seconds, two between players).
const STUN_DURATION_MS: u32 = 4_000;
/// The affect flag of a stunned character (original `AFF_STUN`, number 6; number `n` is bit `n - 1`).
const AFFECT_FLAG_STUN: u32 = 1 << 5;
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

/// The walk a mob is on.
#[derive(Debug, Clone, Copy)]
struct MovePath {
    from: (i32, i32),
    started_ms: u32,
    duration_ms: u32,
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
    pub(crate) life: Life,
    path: Option<MovePath>,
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
    /// A stunned monster neither walks nor strikes until then.
    stunned_until_ms: Option<u32>,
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
            stunned_until_ms: None,
            damage_by_player: std::collections::HashMap::new(),
        }
    }

    /// Where the mob is right now: on its way between the start of its walk and the destination.
    pub fn current_position(&self, now_ms: u32) -> (i32, i32) {
        let Some(path) = self.path else { return (self.x, self.y) };
        let elapsed = now_ms.wrapping_sub(path.started_ms);
        if path.duration_ms == 0 || elapsed >= path.duration_ms {
            return (self.x, self.y);
        }
        let progress = elapsed as f32 / path.duration_ms as f32;
        (path.from.0 + ((self.x - path.from.0) as f32 * progress) as i32, path.from.1 + ((self.y - path.from.1) as f32 * progress) as i32)
    }

    fn is_walking(&self, now_ms: u32) -> bool {
        self.path.is_some_and(|path| now_ms.wrapping_sub(path.started_ms) < path.duration_ms)
    }

    /// Starts a walk from where the mob is now to `destination`.
    fn begin_walk(&mut self, now_ms: u32, destination: (i32, i32)) -> WanderStep {
        let from = self.current_position(now_ms);
        // Original `CalculateMoveDuration`: the time at the standard speed, scaled by the moving speed.
        let standard_duration_ms = (mob_ai::distance(from, destination) / self.motion.run_speed * 1000.0) as i32;
        let duration_ms = calculate_duration(i32::from(self.moving_speed), standard_duration_ms).max(0) as u32;
        let facing_degrees = mob_ai::facing_degrees(from, destination);
        self.path = Some(MovePath { from, started_ms: now_ms, duration_ms });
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
    /// carry their name in `CHAR_ADDITIONAL_INFO`. The position is the end of the walk the mob is on.
    pub fn appearance_packets(&self) -> Vec<u8> {
        let add = CharacterAdd {
            header: game_to_client::CHARACTER_ADD,
            vid: self.vid,
            angle: f32::from(self.facing_degrees),
            x: self.x,
            y: self.y,
            kind: self.kind,
            race_num: self.vnum,
            moving_speed: self.moving_speed.clamp(0, i16::from(u8::MAX)) as u8,
            attack_speed: self.attack_speed.clamp(0, i16::from(u8::MAX)) as u8,
            affect_flag: self.affect_flags(),
            ..CharacterAdd::default()
        };
        let mut bytes = add.to_wire_bytes();
        if self.kind == MOB_KIND_NPC {
            let info = CharacterAdditionalInfo { header: game_to_client::CHAR_ADDITIONAL_INFO, vid: self.vid, name: self.name, empire: self.empire, level: u32::from(self.level), ..CharacterAdditionalInfo::default() };
            bytes.extend(info.to_wire_bytes());
        }
        bytes
    }

    /// The conditions clients show on the mob.
    fn affect_flags(&self) -> [u32; 2] {
        [if self.is_stunned() { AFFECT_FLAG_STUN } else { 0 }, 0]
    }

    /// Original `UpdatePacket`: the conditions of the mob changed.
    pub fn update_packet(&self) -> Vec<u8> {
        CharacterUpdate {
            header: game_to_client::CHARACTER_UPDATE,
            vid: self.vid,
            moving_speed: self.moving_speed.clamp(0, i16::from(u8::MAX)) as u8,
            attack_speed: self.attack_speed.clamp(0, i16::from(u8::MAX)) as u8,
            affect_flag: self.affect_flags(),
            ..CharacterUpdate::default()
        }
        .to_wire_bytes()
    }

    pub fn is_stunned(&self) -> bool {
        self.stunned_until_ms.is_some()
    }

    /// The mob is stunned where it is (original `AddAffect(AFFECT_STUN)`). Returns what clients are told: it stops
    /// walking, and its new condition.
    pub fn stun(&mut self, now_ms: u32) -> Vec<u8> {
        self.stand_still(now_ms);
        self.stunned_until_ms = Some(now_ms + STUN_DURATION_MS);
        let mut bytes = self.move_packet(MOVE_FUNCTION_WAIT, self.x, self.y, self.facing_degrees, now_ms, 0);
        bytes.extend(self.update_packet());
        bytes
    }

    /// Whether the stun of the mob is over just now; it is told only once.
    pub fn take_stun_end(&mut self, now_ms: u32) -> bool {
        self.stunned_until_ms.take_if(|until| time_reached(now_ms, *until)).is_some()
    }

    /// `GC_TARGET`: the health bar of the mob.
    pub fn target_packet(&self) -> Vec<u8> {
        let percent = self.health_percent();
        Target { header: game_to_client::TARGET, vid: self.vid, hp_percent: percent as u8, min_hp: self.hit_points.min(i32::MAX as u32) as i32, max_hp: self.max_hit_points.min(i32::MAX as u32) as i32 }.to_wire_bytes()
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
        AttackerProfile { race_flags: self.race_flags(), resists_reflection: self.table.immune_flag & IMMUNE_REFLECT != 0, ..blow }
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
            // A claw counts as a dagger (original `USE_MOB_CLAW_AS_DAGGER`).
            weapon_resists: WeaponResists { sword, two_handed, dagger, bell, fan, claw: dagger, bow },
            magic_resist_percent: magic,
            // In the order of `combat::ELEMENT_RACE_FLAGS`; the table knows three of the elements.
            element_resists: ElementPercents([electricity, fire, 0, wind, 0, 0]),
            is_stun_immune: self.table.immune_flag & IMMUNE_STUN != 0,
            is_stunned: self.is_stunned(),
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
            // it in mind for a while and fights on when it can be hurt again.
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
