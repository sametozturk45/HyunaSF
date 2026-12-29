//! The damage of a hit (original `battle.cpp`: `CalcAttackRating`, `CalcMeleeDamage`, `CalcAttBonus`, `CalcDamBonus`,
//! `CalcArrowDamage`, `CalcBattleDamage`, `NormalAttackAffect`; `char_battle.cpp`: `CFuncShoot`, `CHARACTER::Damage`).
//!
//! Everything here is pure: the numbers of both sides go in as plain profiles and the random generator is passed
//! from outside, so the formulas are tested with fixed seeds. What a hit does comes back as a [`HitOutcome`]; the
//! callers carry it out. The order of the steps is the original's (F4.22 in `docs/game/phase4-game-service.md`):
//!
//! Where the original Nidavelir2 and Owsap's server v6.2.6 differ, Owsap's rule is used (the user's decision of
//! 2026-12-27, F4.28): the attack of the classes, the elements, the critical hits of skills, a penetration above a
//! hundred percent.
//!
//! 1. the attack with its bonuses, minus the defense ([`melee_damage`], for an arrow [`arrow_damage`]);
//! 2. the victim's resistance against the weapon ([`WeaponResists`]), against shots or against magic;
//! 3. what the hit leaves behind ([`crate::ailments`]), block (melee) or dodge (shots), reflection, critical,
//!    penetration, stealing;
//! 4. the bonus and the resistance for plain hits or for skill hits.
//!
//! The mana shield is not there yet.

use hyunasf_protocol::battle_codes::{DAMAGE_FLAG_BLOCK, DAMAGE_FLAG_CRITICAL, DAMAGE_FLAG_DODGE, DAMAGE_FLAG_NORMAL, DAMAGE_FLAG_PENETRATE};
use hyunasf_protocol::generated::constants::{
    RACE_FLAG_ANIMAL, RACE_FLAG_DESERT, RACE_FLAG_DEVIL, RACE_FLAG_HUMAN, RACE_FLAG_INSECT, RACE_FLAG_MILGYO, RACE_FLAG_ORC,
    RACE_FLAG_UNDEAD, SE_CRITICAL, SE_PENETRATE, WEAPON_BELL, WEAPON_CLAW, WEAPON_DAGGER, WEAPON_FAN, WEAPON_SWORD, WEAPON_TWO_HANDED,
};
use hyunasf_protocol::generated::game_to_client::{CreateFly, DamageInfo, Dead, PointChange, SpecialEffect};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::wire::WireCodec;

use crate::ailments::{self, Ailment};
use crate::job::CharacterJob;
use crate::point_types::POINT_HP;

/// `GC_DAMAGE_INFO` of a hit that was nothing special.
pub fn damage_info_packet(victim_vid: u32, damage: i32) -> Vec<u8> {
    flagged_damage_info_packet(victim_vid, damage, DAMAGE_FLAG_NORMAL)
}

/// `GC_DAMAGE_INFO`: the number floating over the one that was hit; `flag` says what kind of hit it was
/// (`DAMAGE_FLAG_*`).
pub fn flagged_damage_info_packet(victim_vid: u32, damage: i32, flag: u8) -> Vec<u8> {
    DamageInfo { header: game_to_client::DAMAGE_INFO, vid: victim_vid, flag, damage }.to_wire_bytes()
}

/// `GC_CREATE_FLY`: a light flies from one character to another (`FLY_*`).
pub fn fly_packet(kind: u8, start_vid: u32, end_vid: u32) -> Vec<u8> {
    CreateFly { header: game_to_client::CREATE_FLY, kind, start_vid, end_vid }.to_wire_bytes()
}

/// What everybody in sight of the victim is told about a hit: the rays of a critical and of a penetrating hit
/// (original `EffectPacket(SE_CRITICAL)`, `EffectPacket(SE_PENETRATE)`), then the damage number.
pub fn hit_packets(victim_vid: u32, hit: &HitOutcome) -> Vec<Vec<u8>> {
    let effect = |kind: u32| SpecialEffect { header: game_to_client::SEPCIAL_EFFECT, kind: kind as u8, vid: victim_vid }.to_wire_bytes();
    let mut packets = Vec::new();
    if hit.is_critical() {
        packets.push(effect(SE_CRITICAL));
    }
    if hit.is_penetrating() {
        packets.push(effect(SE_PENETRATE));
    }
    packets.push(flagged_damage_info_packet(victim_vid, hit.damage, hit.flag));
    packets
}

/// The rays of a critical hit around the character with this VID (original `EffectPacket(SE_CRITICAL)`).
pub fn critical_rays_packet(vid: u32) -> Vec<u8> {
    SpecialEffect { header: game_to_client::SEPCIAL_EFFECT, kind: SE_CRITICAL as u8, vid }.to_wire_bytes()
}

/// `GC_DEAD`: the one with this VID falls down.
pub fn dead_packet(vid: u32) -> Vec<u8> {
    Dead { header: game_to_client::DEAD, vid }.to_wire_bytes()
}

/// `GC_CHARACTER_POINT_CHANGE` for the hit points: `amount` is the change, `value` the new total.
pub fn hit_points_change_packet(vid: u32, amount: i64, value: i64) -> Vec<u8> {
    PointChange { header: i32::from(game_to_client::CHARACTER_POINT_CHANGE), vid, kind: POINT_HP as u8, amount, value }.to_wire_bytes()
}

/// Damage numbers of a worn weapon (original item values 3, 4 and 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WeaponStats {
    pub minimum_damage: i32,
    pub maximum_damage: i32,
    /// Bonus damage of refined weapons (original `GetValue(5)`, doubled in the formula).
    pub refine_bonus: i32,
}

/// The races of the monsters an attack bonus exists for, in the order the original asks for them (original
/// `CalcAttBonus`): a monster of several races counts as the first of them only.
pub const BONUS_RACE_FLAGS: [u32; 8] = [RACE_FLAG_ANIMAL, RACE_FLAG_UNDEAD, RACE_FLAG_DEVIL, RACE_FLAG_HUMAN, RACE_FLAG_ORC, RACE_FLAG_MILGYO, RACE_FLAG_INSECT, RACE_FLAG_DESERT];

/// Attack bonuses (percent) against the races of the monsters, one per entry of [`BONUS_RACE_FLAGS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RaceAttackBonuses(pub [i32; BONUS_RACE_FLAGS.len()]);

impl RaceAttackBonuses {
    /// The bonus against the first race of [`BONUS_RACE_FLAGS`] the monster belongs to; 0 when it has none.
    pub fn against(&self, race_flags: u32) -> i32 {
        BONUS_RACE_FLAGS.iter().zip(self.0).find(|(flag, _)| race_flags & **flag != 0).map_or(0, |(_, percent)| percent)
    }
}

/// How many elements there are: electricity, fire, ice, wind, earth and darkness (Owsap `MOB_ELEMENT_*`).
pub const ELEMENT_COUNT: usize = 6;
/// Places of the elements in [`ElementPercents`].
pub const ELEMENT_ELECTRICITY: usize = 0;
pub const ELEMENT_FIRE: usize = 1;
pub const ELEMENT_ICE: usize = 2;
pub const ELEMENT_WIND: usize = 3;
/// How much of a player's resistance against an element counts (Owsap `c_iMobElementDef`; the original Nidavelir2
/// counted 30).
const ELEMENT_RESIST_SHARE_PERCENT: i64 = 75;

/// Percents per element: somebody's power with an element or its resistance against it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ElementPercents(pub [i32; ELEMENT_COUNT]);

/// The attack of a player on a monster that has elements (Owsap `CalcAttBonus`, `__ELEMENT_SYSTEM__`). For every
/// element of the monster the attack grows by a hundred percent plus half of what the player's power is above the
/// monster's (less when it is below).
///
/// Ice follows the same rule here, a deliberate difference from Owsap (the user's decision of 2026-12-27): there an
/// older line still stands for ice, the whole difference without the hundred percent, and a strong ice monster is
/// hardly hurt without power in ice.
fn attack_on_elements(mut attack: i32, powers: &ElementPercents, monster: &ElementPercents) -> i32 {
    for (power, monster_power) in powers.0.into_iter().zip(monster.0) {
        if monster_power == 0 {
            continue;
        }
        let difference = power - monster_power;
        let percent = 100 + difference / 2;
        attack = attack.saturating_add((i64::from(attack) * i64::from(percent) / 100) as i32);
    }
    attack
}

/// The attack of a monster on a player who resists elements (Owsap `CalcAttBonus`): the first element of the monster
/// counts, however strong the monster is in it.
fn attack_through_element_resists(attack: i32, monster: &ElementPercents, resists: &ElementPercents) -> i32 {
    let percent = monster.0.iter().zip(resists.0).find(|(power, _)| **power != 0).map_or(0, |(_, percent)| percent);
    attack - (i64::from(attack) * ELEMENT_RESIST_SHARE_PERCENT * i64::from(percent) / 10_000) as i32
}

/// Resistances (percent) against the kinds of weapons (original `POINT_RESIST_SWORD` and the like). Many monsters
/// have some; a negative one makes the weapon hit harder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WeaponResists {
    pub sword: i32,
    pub two_handed: i32,
    pub dagger: i32,
    pub bell: i32,
    pub fan: i32,
    pub claw: i32,
    /// Counts on shots, whoever fires them.
    pub bow: i32,
}

impl WeaponResists {
    /// The resistance against melee hits with a weapon of this sub type (original `CalcDamBonus`); 0 for bare hands
    /// and for the weapons the original does not list (the mount spear).
    pub fn against(&self, weapon_sub_type: Option<u8>) -> i32 {
        match weapon_sub_type.map(u32::from) {
            Some(WEAPON_SWORD) => self.sword,
            Some(WEAPON_TWO_HANDED) => self.two_handed,
            Some(WEAPON_DAGGER) => self.dagger,
            Some(WEAPON_BELL) => self.bell,
            Some(WEAPON_FAN) => self.fan,
            Some(WEAPON_CLAW) => self.claw,
            _ => 0,
        }
    }
}

/// `value` raised (or lowered, for a negative percent) by `percent` of itself.
pub fn with_percent(value: i32, percent: i32) -> i32 {
    (i64::from(value) * i64::from(100 + percent) / 100) as i32
}

/// Whether a chance of `percent` out of a hundred comes true. Rolls only when there is a chance at all.
fn chance(percent: i32, random: &mut fastrand::Rng) -> bool {
    percent > 0 && random.i32(1..=100) <= percent
}

/// What the attacker brings to a hit: the same numbers for a player and for a monster.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttackerProfile {
    pub level: i32,
    /// Original `POINT_ATT_GRADE`.
    pub attack_grade: i32,
    pub dexterity: i32,
    /// Lowest and highest base damage (a weapon's values 3 and 4, or the mob table's damage range).
    pub damage_range: (i32, i32),
    /// Bonus damage of refined weapons (doubled in the formula); 0 for monsters.
    pub refine_bonus: i32,
    /// What the arrow adds to the damage of the bow (original `pkArrow->GetValue(3)`); 0 for everybody else.
    pub arrow_damage: i32,
    /// Original `GetMobDamageMultiply`; 1.0 for players.
    pub damage_multiplier: f32,
    /// The kind of the weapon in hand (`WEAPON_*`); `None` for bare hands and for monsters.
    pub weapon_sub_type: Option<u8>,
    /// Original `POINT_CRITICAL_PCT`: chance (percent) that a hit does double damage.
    pub critical_percent: i32,
    /// Original `POINT_PENETRATE_PCT`: chance (percent) that a hit ignores the victim's defense.
    pub penetrate_percent: i32,
    /// Original `POINT_ATT_BONUS` + `POINT_MELEE_MAGIC_ATT_BONUS_PER`: percent added to the attack before the defense
    /// is taken off.
    pub attack_bonus_percent: i32,
    /// Original `POINT_PARTY_ATTACKER_BONUS`: what the attacker role of a party adds, before those percent.
    pub party_attack_bonus: i32,
    /// Bonuses against the races of the monsters.
    pub race_bonuses: RaceAttackBonuses,
    /// Original `POINT_ATTBONUS_MONSTER`: percent added to the damage on every monster.
    pub monster_bonus_percent: i32,
    /// Original `POINT_NORMAL_HIT_DAMAGE_BONUS`: percent added to the damage of plain hits.
    pub normal_hit_bonus_percent: i32,
    /// Owsap `POINT_ATTBONUS_STONE`: percent added to the damage on a metin stone (`docs/plans/apply-random.md`).
    pub stone_bonus_percent: i32,
    /// Original `POINT_ENCHANT_*`: a player's power against the monsters of an element.
    pub element_bonuses: ElementPercents,
    /// The elements a monster fights with (they meet the resistances of a player); none for a player.
    pub mob_elements: ElementPercents,
    /// Original `POINT_STEAL_HP`, `POINT_STEAL_SP`: percent of a plain hit that is stolen, one hit in ten.
    pub steal_hit_points_percent: i32,
    pub steal_spell_points_percent: i32,
    /// Original `POINT_HIT_HP_RECOVERY`, `POINT_HIT_SP_RECOVERY`: percent of a plain hit that comes back, four hits in
    /// five; the victim loses nothing extra.
    pub hit_recovery_hit_points_percent: i32,
    pub hit_recovery_spell_points_percent: i32,
    /// Original `POINT_STUN_PCT`: chance (percent) that a plain hit stuns.
    pub stun_percent: i32,
    /// Original `POINT_SLOW_PCT`, `POINT_POISON_PCT`, `POINT_BLEEDING_PCT`: the same for the other ailments.
    pub slow_percent: i32,
    pub poison_percent: i32,
    pub bleeding_percent: i32,
    /// Original `IMMUNE_REFLECT`: only a third of what is reflected hurts this attacker.
    pub resists_reflection: bool,
}

impl AttackerProfile {
    /// A player: the attack grade is two per level plus the class' attribute mix (Owsap `ComputeBattlePoints`). Every
    /// class strikes with its own attribute; in the original Nidavelir2 the strength counted most for all of them.
    pub fn player(level: i32, strength: i32, dexterity: i32, constitution: i32, intelligence: i32, job: CharacterJob, weapon: Option<WeaponStats>) -> Self {
        let stat_attack = match job {
            CharacterJob::Warrior | CharacterJob::Sura => (4 * strength + 2 * dexterity) / 3,
            CharacterJob::Assassin => (5 * dexterity + strength) / 3,
            CharacterJob::Shaman => (5 * intelligence + dexterity) / 3,
            CharacterJob::Wolfman => (7 * dexterity + 2 * constitution) / 3,
        };
        let weapon = weapon.unwrap_or_default();
        Self { level, attack_grade: level * 2 + stat_attack, dexterity, damage_range: (weapon.minimum_damage, weapon.maximum_damage), refine_bonus: weapon.refine_bonus, damage_multiplier: 1.0, ..Self::WITHOUT_BONUSES }
    }

    /// The same player on a mount: there every class strikes at least as hard as its strength alone would make it
    /// (original `ComputeBattlePoints`; on foot every class mixes another attribute in).
    pub fn riding(self, strength: i32) -> Self {
        Self { attack_grade: self.attack_grade.max(self.level * 2 + 2 * strength), ..self }
    }

    /// An attacker that brings nothing: the base the constructors fill in.
    const WITHOUT_BONUSES: Self = Self {
        level: 0,
        attack_grade: 0,
        dexterity: 0,
        damage_range: (0, 0),
        refine_bonus: 0,
        arrow_damage: 0,
        damage_multiplier: 1.0,
        weapon_sub_type: None,
        critical_percent: 0,
        penetrate_percent: 0,
        attack_bonus_percent: 0,
        party_attack_bonus: 0,
        race_bonuses: RaceAttackBonuses([0; BONUS_RACE_FLAGS.len()]),
        monster_bonus_percent: 0,
        normal_hit_bonus_percent: 0,
        stone_bonus_percent: 0,
        element_bonuses: ElementPercents([0; ELEMENT_COUNT]),
        mob_elements: ElementPercents([0; ELEMENT_COUNT]),
        steal_hit_points_percent: 0,
        steal_spell_points_percent: 0,
        hit_recovery_hit_points_percent: 0,
        hit_recovery_spell_points_percent: 0,
        stun_percent: 0,
        slow_percent: 0,
        poison_percent: 0,
        bleeding_percent: 0,
        resists_reflection: false,
    };

    /// A monster: two per level plus two per strength (original `ComputeBattlePoints`, mob branch).
    pub fn monster(level: i32, strength: i32, dexterity: i32, damage_range: (i32, i32), damage_multiplier: f32) -> Self {
        Self { level, attack_grade: level * 2 + strength * 2, dexterity, damage_range, damage_multiplier, ..Self::WITHOUT_BONUSES }
    }
}

/// What the victim brings to a hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DefenderProfile {
    /// Venom hardly takes on a victim above the level of the attacker.
    pub level: i32,
    pub dexterity: i32,
    /// Original `POINT_DEF_GRADE`: for a mob level + constitution + the table's defense.
    pub defense_grade: i32,
    /// Original `POINT_RESIST_NORMAL_DAMAGE` (the blessing of the shaman): percent of the plain hits that is taken away.
    pub damage_resist_percent: i32,
    /// Original `POINT_DODGE`: chance (percent) that a shot misses. Melee hits are blocked, not dodged.
    pub dodge_percent: i32,
    /// Original `POINT_BLOCK`: chance (percent) that a plain melee hit is blocked.
    pub block_percent: i32,
    /// Original `POINT_DEF_BONUS`: percent added to the defense.
    pub defense_bonus_percent: i32,
    /// Original `POINT_NORMAL_HIT_DEFEND_BONUS`: percent taken off the plain hits.
    pub normal_hit_resist_percent: i32,
    /// Original `POINT_SKILL_DEFEND_BONUS`: percent taken off the skill hits.
    pub skill_resist_percent: i32,
    /// The race flags of a monster (the attack bonuses of the attacker look at them); `None` for a player.
    pub monster_race_flags: Option<u32>,
    /// The elements of a monster (the element powers of the attacker meet them).
    pub mob_elements: ElementPercents,
    /// A metin stone: the attacker's bonus against stones counts on it.
    pub is_metin_stone: bool,
    /// Original `POINT_RESIST_CRITICAL`, `POINT_RESIST_PENETRATE`: taken off the chances of the attacker.
    pub critical_resist_percent: i32,
    pub penetrate_resist_percent: i32,
    pub weapon_resists: WeaponResists,
    /// Original `POINT_RESIST_MAGIC`.
    pub magic_resist_percent: i32,
    /// Original `POINT_RESIST_ELEC` and the like.
    pub element_resists: ElementPercents,
    /// Original `POINT_RESIST_HUMAN`: percent taken off every attack on a player (monsters attack with it too: the
    /// original asks for it whenever the victim is a player).
    pub human_resist_percent: i32,
    /// Original `POINT_REFLECT_MELEE`: percent of a plain melee hit the attacker takes itself.
    pub reflect_percent: i32,
    /// Original `IMMUNE_STUN`.
    pub is_stun_immune: bool,
    /// Original `IMMUNE_SLOW`.
    pub is_slow_immune: bool,
    /// Already stunned / slowed: it is not stunned / slowed again before that is over.
    pub is_stunned: bool,
    pub is_slowed: bool,
    /// Poison or bleeding took once: neither does a second time.
    pub had_venom: bool,
}

impl DefenderProfile {
    /// A defender without resistance or dodge (a player without buffs and gear bonuses).
    pub fn new(dexterity: i32, defense_grade: i32) -> Self {
        Self { dexterity, defense_grade, ..Self::default() }
    }

    /// A monster: the attack bonuses against monsters and against its races count on it.
    pub fn monster(dexterity: i32, defense_grade: i32, race_flags: u32) -> Self {
        Self { monster_race_flags: Some(race_flags), ..Self::new(dexterity, defense_grade) }
    }

    /// A metin stone: a monster for the attack bonuses, and the bonus against stones counts on it too.
    pub fn metin_stone(dexterity: i32, defense_grade: i32, race_flags: u32) -> Self {
        Self { is_metin_stone: true, ..Self::monster(dexterity, defense_grade, race_flags) }
    }

    /// The defense a hit has to get through: the grade with its percent bonus.
    pub fn effective_defense(&self) -> i32 {
        with_percent(self.defense_grade, self.defense_bonus_percent)
    }
}

/// Highest value of the attack / evade rating sources.
const RATING_SOURCE_CAP: i32 = 90;

/// Original `CalcAttackRating`: hit chance scaling of the attacker minus the evade scaling of the victim. The
/// original uses the *attacker's* level for the victim as well; that is kept so numbers stay the same.
pub fn attack_rating(attacker: &AttackerProfile, defender: &DefenderProfile) -> f32 {
    let attack_source = ((attacker.dexterity * 4 + attacker.level * 2) / 6).min(RATING_SOURCE_CAP);
    let evade_source = ((defender.dexterity * 4 + attacker.level * 2) / 6).min(RATING_SOURCE_CAP);
    let attack_rating = (attack_source as f32 + 210.0) / 300.0;
    let evade_rating = ((evade_source * 2 + 5) as f32 / (evade_source + 95) as f32) * 3.0 / 10.0;
    attack_rating - evade_rating
}

/// How a plain hit reaches its victim (original `BATTLE_TYPE_*` of the attacker). A player strikes in melee; its
/// arrows go through [`arrow_hit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrikeKind {
    /// Can be blocked and reflected (original `battle_hit`, `DAMAGE_TYPE_NORMAL`).
    Melee,
    /// A shot: can be dodged and meets the resistance against arrows (original `Shoot(0)`, `DAMAGE_TYPE_NORMAL_RANGE`).
    Range,
    /// The bolt of a monster: meets the resistance against magic and counts as a skill hit from there on (original
    /// `Shoot(1)`, `DAMAGE_TYPE_MAGIC`).
    Magic,
}

/// Points the attacker gets out of a hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitGain {
    HitPoints(i32),
    SpellPoints(i32),
}

/// What a hit does.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HitOutcome {
    pub damage: i32,
    /// `DAMAGE_FLAG_*` bits for the damage packet.
    pub flag: u8,
    /// Hit points the victim loses on top of the damage because they were stolen.
    pub stolen_hit_points: i32,
    /// What the attacker gets, one entry per light that flies to it.
    pub gains: Vec<HitGain>,
    /// A skill struck with twice its force: clients see the rays of a critical hit on the *attacker*, the damage
    /// carries no flag (Owsap `EffectPacket(SE_CRITICAL)` of the wolfman skills).
    pub is_forceful: bool,
    /// Damage the attacker takes itself.
    pub reflected_damage: i32,
    /// What the victim catches.
    pub ailments: Vec<Ailment>,
}

impl HitOutcome {
    /// A hit of this much damage and nothing else.
    pub fn plain(damage: i32) -> Self {
        Self { damage, flag: DAMAGE_FLAG_NORMAL, ..Self::default() }
    }

    /// A hit that did not get through: no damage, the flag says why.
    fn avoided(flag: u8, ailments: Vec<Ailment>) -> Self {
        Self { flag, ailments, ..Self::default() }
    }

    pub fn is_critical(&self) -> bool {
        self.flag & DAMAGE_FLAG_CRITICAL != 0
    }

    pub fn is_penetrating(&self) -> bool {
        self.flag & DAMAGE_FLAG_PENETRATE != 0
    }

    pub fn is_avoided(&self) -> bool {
        self.flag & (DAMAGE_FLAG_BLOCK | DAMAGE_FLAG_DODGE) != 0
    }
}

/// The highest share of a hit the resistances against plain hits and skill hits take away (original `MIN(99, ...)`).
const HIGHEST_HIT_RESIST_PERCENT: i32 = 99;
/// One hit in this many steals (original `number(1, 10) <= 1`).
const STEAL_ONE_IN: i32 = 10;
/// Chance (percent) that points come back from a hit (original `number(0, 4) > 0`).
const HIT_RECOVERY_CHANCE_PERCENT: i32 = 80;
/// The share of the reflected damage that hurts an attacker who resists reflection (original `/ 3.0f + 0.5f`).
const REFLECTION_RESIST_DIVISOR: f32 = 3.0;

/// What a critical hit makes of the damage (percent): twice as much, in a skill hit half as much again (Owsap
/// `CHARACTER::Damage`; the original Nidavelir2 doubled both).
const CRITICAL_HIT_PERCENT: i64 = 200;
const CRITICAL_SKILL_HIT_PERCENT: i64 = 150;

/// The critical and the penetrating roll, which come after the defense was taken off: a critical hit raises what is
/// left to `critical_damage_percent`, a penetrating one gets the whole defense back on top (the defense itself is not
/// raised). What a sure penetration has above a hundred percent adds half of that to the damage (Owsap).
/// Returns the new damage and the flag of the hit.
fn roll_critical_and_penetration(mut damage: i32, critical_damage_percent: i64, critical_percent: i32, penetrate_percent: i32, defender: &DefenderProfile, random: &mut fastrand::Rng) -> (i32, u8) {
    let mut flag = DAMAGE_FLAG_NORMAL;
    if chance(critical_percent - defender.critical_resist_percent, random) {
        flag |= DAMAGE_FLAG_CRITICAL;
        damage = (i64::from(damage) * critical_damage_percent / 100).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    }
    let penetrate_percent = penetrate_percent - defender.penetrate_resist_percent;
    if chance(penetrate_percent, random) {
        flag |= DAMAGE_FLAG_PENETRATE;
        damage = damage.saturating_add(defender.effective_defense());
        damage = damage.saturating_add((i64::from(damage) * i64::from((penetrate_percent - 100).max(0)) / 200) as i32);
    }
    (damage, flag)
}

/// One plain hit (not the hit inside a skill), from the attack to what everybody sees (original `battle_hit` or
/// `CFuncShoot`, then `CHARACTER::Damage`). `victim_hit_points` are the ones it has before the hit: nobody can steal
/// more than there is.
pub fn plain_hit(kind: StrikeKind, attacker: &AttackerProfile, defender: &DefenderProfile, victim_hit_points: i64, random: &mut fastrand::Rng) -> HitOutcome {
    let damage = melee_damage(attacker, defender, random);
    land_plain_hit(kind, damage, attacker, defender, victim_hit_points, random)
}

/// A plain shot of a player (original `CFuncShoot`, type 0): [`plain_hit`] with the damage of the arrow.
pub fn arrow_hit(archer: &Archer, defender: &DefenderProfile, distance_units: i32, victim_hit_points: i64, random: &mut fastrand::Rng) -> HitOutcome {
    let damage = arrow_damage(archer, defender, distance_units, random);
    land_plain_hit(StrikeKind::Range, damage, &archer.attacker, defender, victim_hit_points, random)
}

/// Everything that happens to a plain hit once its damage behind the defense is known.
fn land_plain_hit(kind: StrikeKind, damage: i32, attacker: &AttackerProfile, defender: &DefenderProfile, victim_hit_points: i64, random: &mut fastrand::Rng) -> HitOutcome {
    // Rolled before the block: a blocked hit can stun or poison as well.
    let ailments = ailments::roll_of_plain_hit(attacker, defender, random);
    let resist = match kind {
        StrikeKind::Melee => defender.weapon_resists.against(attacker.weapon_sub_type),
        StrikeKind::Range => defender.weapon_resists.bow,
        StrikeKind::Magic => defender.magic_resist_percent.clamp(0, 100),
    };
    let damage = with_percent(damage, -resist);
    match kind {
        StrikeKind::Melee if chance(defender.block_percent, random) => return HitOutcome::avoided(DAMAGE_FLAG_BLOCK, ailments),
        StrikeKind::Range if chance(defender.dodge_percent, random) => return HitOutcome::avoided(DAMAGE_FLAG_DODGE, ailments),
        StrikeKind::Magic => {
            let blow = SkillBlow { damage, critical_percent: attacker.critical_percent, penetrate_percent: attacker.penetrate_percent, bonus_percent: 0 };
            return HitOutcome { ailments, ..skill_hit(&blow, defender, random) };
        }
        _ => {}
    }

    let damage = with_percent(damage, -defender.damage_resist_percent);
    let reflected_damage = match kind {
        StrikeKind::Melee => {
            let reflected = (i64::from(damage) * i64::from(defender.reflect_percent) / 100) as i32;
            if attacker.resists_reflection { (reflected as f32 / REFLECTION_RESIST_DIVISOR + 0.5) as i32 } else { reflected }
        }
        _ => 0,
    };
    let (damage, flag) = roll_critical_and_penetration(damage, CRITICAL_HIT_PERCENT, attacker.critical_percent, attacker.penetrate_percent, defender, random);

    let mut outcome = HitOutcome { flag, reflected_damage, ailments, ..HitOutcome::default() };
    roll_gains(&mut outcome, damage, attacker, victim_hit_points, random);
    let damage = with_percent(damage, attacker.normal_hit_bonus_percent);
    outcome.damage = with_percent(damage, -defender.normal_hit_resist_percent.min(HIGHEST_HIT_RESIST_PERCENT)).max(0);
    outcome
}

/// What the attacker draws out of a plain hit. All of it is a share of the damage before the bonus for plain hits,
/// and of no more than the victim had. From a monster, which has no spell points, spell points are "stolen" out of its
/// hit points without taking any (original).
fn roll_gains(outcome: &mut HitOutcome, damage: i32, attacker: &AttackerProfile, victim_hit_points: i64, random: &mut fastrand::Rng) {
    let base = i64::from(damage).min(victim_hit_points.max(0));
    let share = |percent: i32| (base * i64::from(percent) / 100) as i32;
    let may_steal = |amount: i32| amount > 0 && victim_hit_points >= i64::from(amount);
    if attacker.steal_hit_points_percent != 0 && random.i32(1..=STEAL_ONE_IN) == 1 {
        let stolen = share(attacker.steal_hit_points_percent);
        if may_steal(stolen) {
            outcome.stolen_hit_points = stolen;
            outcome.gains.push(HitGain::HitPoints(stolen));
        }
    }
    if attacker.steal_spell_points_percent != 0 && random.i32(1..=STEAL_ONE_IN) == 1 {
        let stolen = share(attacker.steal_spell_points_percent);
        if may_steal(stolen) {
            outcome.gains.push(HitGain::SpellPoints(stolen));
        }
    }
    for (percent, gain) in [(attacker.hit_recovery_hit_points_percent, HitGain::HitPoints as fn(i32) -> HitGain), (attacker.hit_recovery_spell_points_percent, HitGain::SpellPoints)] {
        let recovered = share(percent);
        if recovered > 0 && chance(HIT_RECOVERY_CHANCE_PERCENT, random) {
            outcome.gains.push(gain(recovered));
        }
    }
}

/// A skill hit whose formula, resistances and defense are done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillBlow {
    /// May be negative when the defense is higher than the hit: a penetrating hit adds the defense back.
    pub damage: i32,
    pub critical_percent: i32,
    pub penetrate_percent: i32,
    /// Original `POINT_SKILL_DAMAGE_BONUS`.
    pub bonus_percent: i32,
}

/// The share of a critical or penetrating chance that counts in a skill hit (original `CHARACTER::Damage`, the skill
/// damage types): half of a small one, from 10 percent on 5 percent plus a quarter of the rest.
fn chance_in_skill_hit(percent: i32) -> i32 {
    if percent >= 10 { 5 + (percent - 10) / 4 } else { percent / 2 }
}

/// The last steps of a skill hit or a magic bolt (original `CHARACTER::Damage` for `DAMAGE_TYPE_MELEE`, `_RANGE` and
/// `_MAGIC`). The damage is never below 0: the original healed a victim whose defense was higher than the hit.
pub fn skill_hit(blow: &SkillBlow, defender: &DefenderProfile, random: &mut fastrand::Rng) -> HitOutcome {
    let (damage, flag) = roll_critical_and_penetration(blow.damage, CRITICAL_SKILL_HIT_PERCENT, chance_in_skill_hit(blow.critical_percent), chance_in_skill_hit(blow.penetrate_percent), defender, random);
    let damage = with_percent(damage, blow.bonus_percent);
    let damage = with_percent(damage, -defender.skill_resist_percent.min(HIGHEST_HIT_RESIST_PERCENT));
    HitOutcome { damage: damage.max(0), flag, ..HitOutcome::default() }
}

/// The attack with every bonus that counts before the defense is taken off (Owsap `CalcAttBonus`): the one against
/// the race of the monster, the elements, then the one against all monsters on top.
pub fn with_attack_bonuses(mut attack: i32, attacker: &AttackerProfile, defender: &DefenderProfile) -> i32 {
    match defender.monster_race_flags {
        Some(race_flags) => {
            attack = with_percent(attack, attacker.race_bonuses.against(race_flags));
            attack = attack_on_elements(attack, &attacker.element_bonuses, &defender.mob_elements);
            attack = with_percent(attack, attacker.monster_bonus_percent);
            // Owsap `CalcAttBonus`: the bonus against stones comes after the one against all monsters.
            if defender.is_metin_stone {
                attack = with_percent(attack, attacker.stone_bonus_percent);
            }
            attack
        }
        None => {
            attack = with_percent(attack, -defender.human_resist_percent);
            attack_through_element_resists(attack, &attacker.mob_elements, &defender.element_resists)
        }
    }
}

/// The attack of a hit before the defense is taken off.
fn attack_value(attacker: &AttackerProfile, defender: &DefenderProfile, random: &mut fastrand::Rng) -> i32 {
    let rating = attack_rating(attacker, defender);
    let (minimum, maximum) = attacker.damage_range;
    let weapon_damage = random.i32(minimum.min(maximum)..=maximum) * 2 + attacker.arrow_damage;

    // The level part is left out of the rating multiplication and added back afterwards.
    let level_part = attacker.level * 2;
    let mut attack = attacker.attack_grade + weapon_damage - level_part;
    attack = (attack as f32 * rating) as i32;
    attack += level_part;
    attack += attacker.refine_bonus * 2;
    attack += attacker.party_attack_bonus;
    attack = with_percent(attack, attacker.attack_bonus_percent);
    attack = with_attack_bonuses(attack, attacker, defender);
    (attack as f32 * attacker.damage_multiplier) as i32
}

/// Original `CalcBattleDamage`: a tiny hit is a chip of 1 to 5.
pub fn at_least_a_chip(damage: i32, random: &mut fastrand::Rng) -> i32 {
    if damage < 3 { random.i32(1..=5) } else { damage }
}

/// Original `CalcMeleeDamage`: what is left of an attack behind the victim's defense, before anything
/// [`plain_hit`] adds.
pub fn melee_damage(attacker: &AttackerProfile, defender: &DefenderProfile, random: &mut fastrand::Rng) -> i32 {
    let damage = attack_value(attacker, defender, random) - defender.effective_defense();
    at_least_a_chip(damage, random)
}

/// Original `CalcMeleeDamage` with `bIgnoreDefense`: the `atk` the skill formulas build on. The defense is taken off
/// once, from the result of the formula.
pub fn undefended_melee_damage(attacker: &AttackerProfile, defender: &DefenderProfile, random: &mut fastrand::Rng) -> i32 {
    let damage = attack_value(attacker, defender, random);
    at_least_a_chip(damage, random)
}

/// Up to this many meters an arrow does its whole damage (original `CalcArrowDamage`).
const ARROW_FULL_DAMAGE_METERS: i32 = 5;
/// Percent of its damage an arrow loses with every meter beyond that.
const ARROW_LOSS_PERCENT_PER_METER: i32 = 5;
/// How far a shot reaches without a bonus: here the last of an arrow's damage is gone, and the old client does not
/// aim farther either (`CInstanceBase::__GetBowRange`).
const BOW_REACH_UNITS: i32 = 2_500;
const UNITS_PER_METER: i32 = 100;

/// A player who holds a bow and has arrows (original `GetArrowAndBow`): what it brings to a shot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Archer {
    /// The bow is the weapon of this profile and the arrow its [`AttackerProfile::arrow_damage`].
    pub attacker: AttackerProfile,
    /// The arrows come out of a quiver: they lose nothing on their way.
    pub shoots_from_quiver: bool,
    /// Original `POINT_BOW_DISTANCE`: meters added to the reach of the bow.
    pub reach_bonus_meters: i32,
}

impl Archer {
    /// The percent of its damage an arrow still has after this distance.
    fn damage_percent_after(&self, distance_units: i32) -> i32 {
        if self.shoots_from_quiver {
            return 100;
        }
        let meters_too_far = distance_units / UNITS_PER_METER - ARROW_FULL_DAMAGE_METERS - self.reach_bonus_meters;
        (100 - meters_too_far * ARROW_LOSS_PERCENT_PER_METER).clamp(0, 100)
    }

    /// Whether a plain shot gets this far. The original has no such limit: from beyond it an arrow did no damage of
    /// its own but still poisoned and penetrated, and one from a quiver hit whatever the client named, however far.
    pub fn reaches(&self, distance_units: i32) -> bool {
        distance_units <= BOW_REACH_UNITS + self.reach_bonus_meters * UNITS_PER_METER
    }
}

/// Original `CalcArrowDamage`: what is left of a shot behind the victim's defense and the distance. Unlike a melee
/// hit a shot that does not get through does not even chip. The original raised the defense by the `POINT_DEF_BONUS`
/// of the *archer*, so that bonus weakened its own shots; here the victim's own counts, as in melee (user decision,
/// 2026-12-23).
pub fn arrow_damage(archer: &Archer, defender: &DefenderProfile, distance_units: i32, random: &mut fastrand::Rng) -> i32 {
    arrow_damage_behind(defender.effective_defense(), archer, defender, distance_units, random)
}

/// Original `CalcArrowDamage` with `bIgnoreDefense`: the `atk` the formulas of the arrow skills build on.
pub fn undefended_arrow_damage(archer: &Archer, defender: &DefenderProfile, distance_units: i32, random: &mut fastrand::Rng) -> i32 {
    arrow_damage_behind(0, archer, defender, distance_units, random)
}

fn arrow_damage_behind(defense: i32, archer: &Archer, defender: &DefenderProfile, distance_units: i32, random: &mut fastrand::Rng) -> i32 {
    let damage = (attack_value(&archer.attacker, defender, random) - defense).max(0);
    (i64::from(damage) * i64::from(archer.damage_percent_after(distance_units)) / 100) as i32
}

/// Owsap `CHARACTER::Damage` (`__CONQUEROR_LEVEL__`): on a map that asks for more precision (`POINT_HIT_PCT`) than
/// the attacker has, this percent of its hits misses: the share of the asked precision it lacks. 0 when the map asks
/// for nothing or the attacker has enough. Not called yet: the Yohara maps and what they ask for come with the SungMa
/// system (AR6 of `docs/plans/apply-random.md`); until then no map asks for precision.
pub fn precision_miss_percent(asked: i32, precision: i32) -> i32 {
    if asked <= 0 || precision >= asked {
        return 0;
    }
    // Owsap computes in floating point and truncates; the integer division gives the same number.
    ((i64::from(asked) - i64::from(precision)) * 100 / i64::from(asked)) as i32
}

#[cfg(test)]
#[path = "../../../tests/unit/game/combat.rs"]
mod tests;
