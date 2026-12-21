//! Melee damage (original `battle.cpp`: `CalcAttackRating`, `CalcMeleeDamage`, `CalcBattleDamage`).
//!
//! Everything here is pure: the numbers of both sides go in as plain profiles and the random generator is passed
//! from outside, so the formulas are tested with fixed seeds. The percent bonuses of items and effects are part
//! of the profiles (rules of F4.17a in `docs/game/phase4-game-service.md`); status effects (poison, stun, slow),
//! the stealing of health and the weapon / magic resistances are not there yet and count as zero.

use hyunasf_protocol::generated::constants::{RACE_FLAG_ANIMAL, RACE_FLAG_DESERT, RACE_FLAG_DEVIL, RACE_FLAG_HUMAN, RACE_FLAG_INSECT, RACE_FLAG_MILGYO, RACE_FLAG_ORC, RACE_FLAG_UNDEAD};
use hyunasf_protocol::generated::game_to_client::{DamageInfo, Dead, PointChange};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::wire::WireCodec;

use crate::job::CharacterJob;
use crate::point_types::POINT_HP;

/// `DAMAGE_FLAG_NORMAL`: a plain hit (the others are block, dodge, critical, penetrate, ...).
pub const DAMAGE_FLAG_NORMAL: u8 = 1 << 0;

/// `GC_DAMAGE_INFO`: the number floating over the one that was hit.
pub fn damage_info_packet(victim_vid: u32, damage: i32) -> Vec<u8> {
    DamageInfo { header: game_to_client::DAMAGE_INFO, vid: victim_vid, flag: DAMAGE_FLAG_NORMAL, damage }.to_wire_bytes()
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
    /// Original `GetMobDamageMultiply`; 1.0 for players.
    pub damage_multiplier: f32,
    /// Original `POINT_CRITICAL_PCT`: chance (percent) that a hit does double damage.
    pub critical_percent: i32,
    /// Original `POINT_PENETRATE_PCT`: chance (percent) that a hit ignores the victim's defense.
    pub penetrate_percent: i32,
    /// Original `POINT_ATT_BONUS`: percent added to the attack before the defense is taken off.
    pub attack_bonus_percent: i32,
    /// Bonuses against the races of the monsters.
    pub race_bonuses: RaceAttackBonuses,
    /// Original `POINT_ATTBONUS_MONSTER`: percent added to the damage on every monster.
    pub monster_bonus_percent: i32,
    /// Original `POINT_NORMAL_HIT_DAMAGE_BONUS`: percent added to the damage of plain hits.
    pub normal_hit_bonus_percent: i32,
    /// Owsap `POINT_ATTBONUS_STONE`: percent added to the damage on a metin stone (`docs/plans/apply-random.md`).
    pub stone_bonus_percent: i32,
}

impl AttackerProfile {
    /// A player: the attack grade is two per level plus the class' attribute mix (original `ComputeBattlePoints`).
    pub fn player(level: i32, strength: i32, dexterity: i32, intelligence: i32, job: CharacterJob, weapon: Option<WeaponStats>) -> Self {
        let stat_attack = match job {
            CharacterJob::Warrior | CharacterJob::Sura | CharacterJob::Wolfman => 2 * strength,
            CharacterJob::Assassin => (4 * strength + 2 * dexterity) / 3,
            CharacterJob::Shaman => (4 * strength + 2 * intelligence) / 3,
        };
        let weapon = weapon.unwrap_or_default();
        Self { level, attack_grade: level * 2 + stat_attack, dexterity, damage_range: (weapon.minimum_damage, weapon.maximum_damage), refine_bonus: weapon.refine_bonus, damage_multiplier: 1.0, ..Self::WITHOUT_BONUSES }
    }

    /// An attacker that brings nothing: the base the constructors fill in.
    const WITHOUT_BONUSES: Self = Self {
        level: 0,
        attack_grade: 0,
        dexterity: 0,
        damage_range: (0, 0),
        refine_bonus: 0,
        damage_multiplier: 1.0,
        critical_percent: 0,
        penetrate_percent: 0,
        attack_bonus_percent: 0,
        race_bonuses: RaceAttackBonuses([0; BONUS_RACE_FLAGS.len()]),
        monster_bonus_percent: 0,
        normal_hit_bonus_percent: 0,
        stone_bonus_percent: 0,
    };

    /// A monster: two per level plus two per strength (original `ComputeBattlePoints`, mob branch).
    pub fn monster(level: i32, strength: i32, dexterity: i32, damage_range: (i32, i32), damage_multiplier: f32) -> Self {
        Self { level, attack_grade: level * 2 + strength * 2, dexterity, damage_range, damage_multiplier, ..Self::WITHOUT_BONUSES }
    }
}

/// What the victim brings to a hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefenderProfile {
    pub dexterity: i32,
    /// Original `POINT_DEF_GRADE`: for a mob level + constitution + the table's defense.
    pub defense_grade: i32,
    /// Original `POINT_RESIST_NORMAL_DAMAGE`: percent of every hit that is taken away.
    pub damage_resist_percent: i32,
    /// Original `POINT_DODGE`: chance (percent) that a hit misses.
    pub dodge_percent: i32,
    /// Original `POINT_BLOCK`: chance (percent) that a plain hit is blocked.
    pub block_percent: i32,
    /// Original `POINT_DEF_BONUS`: percent added to the defense.
    pub defense_bonus_percent: i32,
    /// Original `POINT_NORMAL_HIT_DEFEND_BONUS`: percent taken off the plain hits.
    pub normal_hit_resist_percent: i32,
    /// Original `POINT_SKILL_DEFEND_BONUS`: percent taken off the skill hits.
    pub skill_resist_percent: i32,
    /// The race flags of a monster (the attack bonuses of the attacker look at them); `None` for a player.
    pub monster_race_flags: Option<u32>,
    /// A metin stone: the attacker's bonus against stones counts on it.
    pub is_metin_stone: bool,
}

impl DefenderProfile {
    /// A defender without resistance or dodge (a player without buffs and gear bonuses).
    pub const fn new(dexterity: i32, defense_grade: i32) -> Self {
        Self { dexterity, defense_grade, damage_resist_percent: 0, dodge_percent: 0, block_percent: 0, defense_bonus_percent: 0, normal_hit_resist_percent: 0, skill_resist_percent: 0, monster_race_flags: None, is_metin_stone: false }
    }

    /// A monster: the attack bonuses against monsters and against its races count on it.
    pub const fn monster(dexterity: i32, defense_grade: i32, race_flags: u32) -> Self {
        Self { monster_race_flags: Some(race_flags), ..Self::new(dexterity, defense_grade) }
    }

    /// A metin stone: a monster for the attack bonuses, and the bonus against stones counts on it too.
    pub const fn metin_stone(dexterity: i32, defense_grade: i32, race_flags: u32) -> Self {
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

/// Damage of one plain hit (not the hit inside a skill): the melee damage, unless the victim blocks it, with the
/// attacker's bonus for plain hits added and the victim's resistance against them taken off.
pub fn normal_hit_damage(attacker: &AttackerProfile, defender: &DefenderProfile, random: &mut fastrand::Rng) -> i32 {
    if chance(defender.block_percent, random) {
        return 0;
    }
    let damage = melee_damage(attacker, defender, random);
    if damage == 0 {
        return 0;
    }
    let damage = with_percent(damage, attacker.normal_hit_bonus_percent);
    with_percent(damage, -defender.normal_hit_resist_percent.clamp(0, 100)).max(1)
}

/// Damage of one melee hit of a player. Never negative; tiny results become 1..=5 (original `CalcBattleDamage`).
pub fn melee_damage(attacker: &AttackerProfile, defender: &DefenderProfile, random: &mut fastrand::Rng) -> i32 {
    // A dodged hit does nothing.
    if defender.dodge_percent > 0 && random.i32(1..=100) <= defender.dodge_percent {
        return 0;
    }
    let rating = attack_rating(attacker, defender);
    let (minimum, maximum) = attacker.damage_range;
    let weapon_damage = random.i32(minimum.min(maximum)..=maximum) * 2;

    // The level part is left out of the rating multiplication and added back afterwards.
    let level_part = attacker.level * 2;
    let mut attack = attacker.attack_grade + weapon_damage - level_part;
    attack = (attack as f32 * rating) as i32;
    attack += level_part;
    attack += attacker.refine_bonus * 2;
    attack = (attack as f32 * attacker.damage_multiplier) as i32;
    attack = with_percent(attack, attacker.attack_bonus_percent);
    // The bonuses against monsters raise the attack before the defense is taken off (original `CalcAttBonus`):
    // first the one against the race of this monster, then the one against all monsters on top of it.
    if let Some(race_flags) = defender.monster_race_flags {
        attack = with_percent(attack, attacker.race_bonuses.against(race_flags));
        attack = with_percent(attack, attacker.monster_bonus_percent);
        // Owsap `CalcAttBonus`: the bonus against stones comes after the one against all monsters.
        if defender.is_metin_stone {
            attack = with_percent(attack, attacker.stone_bonus_percent);
        }
    }
    // A critical hit doubles the attack before the defense is taken off.
    if attacker.critical_percent > 0 && random.i32(1..=100) <= attacker.critical_percent {
        attack *= 2;
    }

    // A penetrating hit goes through as if the victim had no defense.
    let defense = if chance(attacker.penetrate_percent, random) { 0 } else { defender.effective_defense() };
    let damage = (attack - defense).max(0);
    let damage = if damage < 3 { random.i32(1..=5) } else { damage };
    // Blessing and the like: a share of the hit is taken away.
    (damage * (100 - defender.damage_resist_percent.clamp(0, 100)) / 100).max(i32::from(defender.damage_resist_percent < 100))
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
