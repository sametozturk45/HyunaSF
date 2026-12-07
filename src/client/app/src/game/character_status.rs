//! The fighting numbers of the played character that the server does not send: the client works them out from the
//! character's points and the weapon in its hand, as the old client does (`PythonPlayer.cpp`,
//! `__UpdateBattleStatus` and the `__Get*` functions it calls; the weapon's part is
//! `PythonNetworkStreamPhaseGameActor.cpp`, `__SetWeaponPower`).
//!
//! These numbers are for showing only: what a hit really does is decided by the server.

use hyunasf_assets::formats::client_proto::ClientItemDetails;
use hyunasf_assets::formats::motion::player_motion_table::{PlayerJob, PlayerRace};
use hyunasf_protocol::generated::constants::ITEM_WEAPON;

use super::skill_use::SkillFormulaValues;
use super::world_state::PlayerStatus;

/// Which of a weapon's values (`alValues`) hold its powers.
const WEAPON_MINIMUM_MAGIC_POWER_VALUE: usize = 1;
const WEAPON_MAXIMUM_MAGIC_POWER_VALUE: usize = 2;
const WEAPON_MINIMUM_POWER_VALUE: usize = 3;
const WEAPON_MAXIMUM_POWER_VALUE: usize = 4;
/// What the weapon's refinement adds to each of them.
const WEAPON_REFINE_BONUS_VALUE: usize = 5;

/// What the weapon in the character's hand adds to its attack; all zero with empty hands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WeaponPower {
    pub minimum: i64,
    pub maximum: i64,
    pub minimum_magic: i64,
    pub maximum_magic: i64,
    pub refine_bonus: i64,
}

impl WeaponPower {
    /// The powers of the worn item `details`; an item that is no weapon has none.
    pub fn of_item(details: &ClientItemDetails) -> Self {
        if u32::from(details.item_type) != ITEM_WEAPON {
            return Self::default();
        }
        let value = |index: usize| i64::from(details.values[index]);
        Self { minimum: value(WEAPON_MINIMUM_POWER_VALUE), maximum: value(WEAPON_MAXIMUM_POWER_VALUE), minimum_magic: value(WEAPON_MINIMUM_MAGIC_POWER_VALUE), maximum_magic: value(WEAPON_MAXIMUM_MAGIC_POWER_VALUE), refine_bonus: value(WEAPON_REFINE_BONUS_VALUE) }
    }
}

/// A span of values a hit falls into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ValueSpan {
    pub minimum: i64,
    pub maximum: i64,
}

impl ValueSpan {
    /// Written as the character window shows it: one number when both ends are the same, otherwise `low-high`.
    pub fn text(self) -> String {
        if self.minimum == self.maximum { self.minimum.to_string() } else { format!("{}-{}", self.minimum, self.maximum) }
    }
}

/// The fighting numbers of the character window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BattleValues {
    pub attack: ValueSpan,
    pub magic_attack: ValueSpan,
    pub defence: i64,
    /// How likely the character evades a hit (`POINT_EVADE_RATE` as the client shows it).
    pub evade_rate: i64,
}

impl BattleValues {
    /// The numbers of a character of `race` with the points `status` and `weapon` in its hand. A race the
    /// client does not know fights like a warrior (the old client's default).
    pub fn of(status: &PlayerStatus, race: Option<PlayerRace>, weapon: WeaponPower) -> Self {
        // What items, effects and the party add is the same for both ends of the span.
        let attack_addition = status.attack_grade_bonus + status.party_attack_grade;
        let attack_with = |weapon_power: i64| total_attack(status, race, weapon_power, weapon.refine_bonus) + attack_addition;
        let magic_attack_with = |weapon_magic_power: i64| status.magic_attack_grade + weapon_magic_power + weapon.refine_bonus;
        Self {
            attack: ValueSpan { minimum: attack_with(weapon.minimum), maximum: attack_with(weapon.maximum) },
            magic_attack: ValueSpan { minimum: magic_attack_with(weapon.minimum_magic), maximum: magic_attack_with(weapon.maximum_magic) },
            defence: status.defence_grade,
            evade_rate: evade_rate(status),
        }
    }
}

/// The points the formulas of the skill tables work with, for a character of `race` with the points `status` and
/// `weapon` in its hand (`__UpdateBattleStatus`): the attack here is the character's own, without what items,
/// effects and the party add to it.
pub fn skill_formula_values(status: &PlayerStatus, race: Option<PlayerRace>, weapon: WeaponPower) -> SkillFormulaValues {
    SkillFormulaValues {
        level: status.level,
        strength: status.strength,
        dexterity: status.dexterity,
        vitality: status.vitality,
        intelligence: status.intelligence,
        maximum_hit_points: status.maximum_hit_points,
        maximum_spell_points: status.maximum_spell_points,
        hit_rate: hit_rate(status),
        minimum_attack: total_attack(status, race, weapon.minimum, weapon.refine_bonus),
        maximum_attack: total_attack(status, race, weapon.maximum, weapon.refine_bonus),
        minimum_weapon_power: weapon.minimum + weapon.refine_bonus,
        maximum_weapon_power: weapon.maximum + weapon.refine_bonus,
        minimum_magic_weapon_power: weapon.minimum_magic + weapon.refine_bonus,
        maximum_magic_weapon_power: weapon.maximum_magic + weapon.refine_bonus,
        magic_attack_grade: status.magic_attack_grade,
        defence_grade: status.defence_grade,
        attack_speed: status.attack_speed,
    }
}

/// The stat a job fights with besides strength (`__GetRaceStat`).
fn job_stat(status: &PlayerStatus, race: Option<PlayerRace>) -> i64 {
    match race.map(PlayerRace::job) {
        Some(PlayerJob::Assassin | PlayerJob::Wolfman) => status.dexterity,
        Some(PlayerJob::Shaman) => status.intelligence,
        Some(PlayerJob::Warrior | PlayerJob::Sura) | None => status.strength,
    }
}

/// How much of the character's attack lands, in percent (`__GetHitRate`): 70 to 100.
pub fn hit_rate(status: &PlayerStatus) -> i64 {
    let skill = (status.dexterity * 4 + status.level * 2) / 6;
    100 * (skill.min(90) + 210) / 300
}

/// `__GetEvadeRate`.
pub fn evade_rate(status: &PlayerStatus) -> i64 {
    30 * (2 * status.dexterity + 5) / (status.dexterity + 95)
}

/// `__GetTotalAtk`: the level's part, plus the stats' and the weapon's parts as far as they land. The divisions
/// drop the remainder, in this order, as in the old client.
fn total_attack(status: &PlayerStatus, race: Option<PlayerRace>, weapon_power: i64, refine_bonus: i64) -> i64 {
    let level_attack = 2 * status.level;
    let stat_attack = (4 * status.strength + 2 * job_stat(status, race)) / 3;
    let weapon_attack = 2 * (weapon_power + refine_bonus);
    level_attack + (stat_attack + weapon_attack) * hit_rate(status) / 100
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/character_status.rs"]
mod tests;
