//! Whether the played character can use a skill right now, on whom, and how long the skill then rests (pure).
//!
//! As in the old client the client decides this before it asks the server (`CPythonPlayer::__UseSkill`,
//! `__CheckSkillUsable`, `__RunCoolTime`); the server checks again and has the last word on cost and damage. A
//! refusal is told to the player with the old client's own sentences (`USE_SKILL_ERROR_TAIL_DICT`).
//!
//! Not here: safe zones, fishing, the bottle and arrow
//! conditions, picking a target in front of the character (`SEARCH_TARGET`), party and guild skills.

use std::collections::HashMap;

use hyunasf_assets::formats::skill_catalog::{SkillAttributes, SkillEntry};
use hyunasf_poly::Poly;

use super::world_state::SKILL_PASS_COUNT_MASK;

/// How strong a skill of each level is, in percent (`LocaleService_GetSkillPower`, the international table). The
/// formulas of the skill tables take it as `k` (or `SkillPoint`), as a fraction.
const SKILL_POWER_PERCENT_BY_LEVEL: [u8; 42] = [0, 5, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 50, 52, 54, 56, 58, 60, 63, 66, 69, 72, 82, 85, 88, 91, 94, 98, 102, 106, 110, 115, 125, 125];
/// The names the formulas know the skill's power by.
const POWER_VARIABLE_NAMES: [&str; 2] = ["k", "SkillPoint"];
/// The name a formula knows the hit rate by as a fraction, and the hit rate of a character whose whole attack lands.
const HIT_RATE_FRACTION_NAME: &str = "ar";
const HIT_RATE_PERCENT: f64 = 100.0;
/// The casting speed that leaves a cool down as the table says it.
const NORMAL_CASTING_SPEED: i64 = 100;

/// The power of a skill trained to `level`, as the fraction the formulas work with; levels the table does not
/// have are powerless.
pub fn skill_power(level: u8) -> f64 {
    SKILL_POWER_PERCENT_BY_LEVEL.get(usize::from(level)).map_or(0.0, |percent| f64::from(*percent) / 100.0)
}

/// The points of the played character the formulas of the skill tables can ask for (`ms_StatusNameMap`). The
/// attack and weapon values are the client's own reckoning ([`super::character_status`]), as in the old client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SkillFormulaValues {
    pub level: i64,
    pub strength: i64,
    pub dexterity: i64,
    pub vitality: i64,
    pub intelligence: i64,
    pub maximum_hit_points: i64,
    pub maximum_spell_points: i64,
    /// How much of the character's attack lands, in percent.
    pub hit_rate: i64,
    pub minimum_attack: i64,
    pub maximum_attack: i64,
    pub minimum_weapon_power: i64,
    pub maximum_weapon_power: i64,
    pub minimum_magic_weapon_power: i64,
    pub maximum_magic_weapon_power: i64,
    pub magic_attack_grade: i64,
    pub defence_grade: i64,
    pub attack_speed: i64,
}

impl SkillFormulaValues {
    /// Every name a formula can call a point by, with the point's value. The hit rate is a fraction under the
    /// name `ar` and a percentage under `HR`, as in the old client.
    fn named(&self) -> impl Iterator<Item = (&'static str, f64)> {
        let points: [(&'static [&'static str], i64); 17] = [
            (&["LV", "Level", "lv"], self.level),
            (&["STR", "str"], self.strength),
            (&["DEX", "dex"], self.dexterity),
            (&["CON", "con"], self.vitality),
            (&["INT", "iq"], self.intelligence),
            (&["MaxHP", "maxhp"], self.maximum_hit_points),
            (&["MaxSP", "maxsp"], self.maximum_spell_points),
            (&["HR"], self.hit_rate),
            (&["MinATK", "AttackPower", "AtkMin", "minatk"], self.minimum_attack),
            (&["MaxATK", "AtkMax", "maxatk"], self.maximum_attack),
            (&["MinMWEP", "MinWEP", "minmtk", "minwep"], self.minimum_weapon_power),
            (&["MaxMWEP", "MaxWEP", "maxmtk", "maxwep"], self.maximum_weapon_power),
            (&["minmwep"], self.minimum_magic_weapon_power),
            (&["maxmwep"], self.maximum_magic_weapon_power),
            (&["MWEP", "MagicAttackPower"], self.magic_attack_grade),
            (&["DefencePower", "DEF", "odef"], self.defence_grade),
            (&["ATKSPD"], self.attack_speed),
        ];
        let hit_rate_fraction = (HIT_RATE_FRACTION_NAME, self.hit_rate as f64 / HIT_RATE_PERCENT);
        points.into_iter().flat_map(|(names, value)| names.iter().map(move |name| (*name, value as f64))).chain([hit_rate_fraction])
    }
}

/// What a formula of the skill table gives for a skill of this `power` used by a character whose points nothing
/// is known about: every variable other than the power counts as 0.
pub fn evaluate_formula(formula: &str, power: f64) -> f64 {
    evaluate_formula_for(formula, power, None)
}

/// What a formula of the skill tables gives for a skill of this `power` used by the character with the points
/// `values` (`SSkillData::ProcessFormula`). An empty or unreadable formula gives 0; so does a name the points do
/// not have.
pub fn evaluate_formula_for(formula: &str, power: f64, values: Option<&SkillFormulaValues>) -> f64 {
    let mut poly = Poly::new();
    if formula.trim().is_empty() || !poly.analyze(formula) {
        return 0.0;
    }
    // A formula that does not use a name is not an error.
    for (name, value) in values.into_iter().flat_map(SkillFormulaValues::named) {
        poly.set_var(name, value);
    }
    for name in POWER_VARIABLE_NAMES {
        poly.set_var(name, power);
    }
    poly.eval()
}

/// How often the repeated part of `skill`'s motion is gone through by one who has trained it to `level`
/// (`SSkillData::GetMotionLoopCount`); 0 leaves it to the motion. The number travels in four bits.
pub fn motion_pass_count(skill: &SkillEntry, level: u8) -> u8 {
    evaluate_formula(&skill.motion_pass_count_formula, skill_power(level)).clamp(0.0, f64::from(SKILL_PASS_COUNT_MASK)) as u8
}

/// A cool down of `seconds` as the character's casting speed stretches or shrinks it (`__RunCoolTime`; 100 leaves
/// it unchanged, more is faster).
pub fn cooldown_with_casting_speed(seconds: f64, casting_speed: i64) -> f64 {
    let delta = NORMAL_CASTING_SPEED - casting_speed;
    let percent = match delta {
        delta if delta > 0 => 100 + delta,
        delta if delta < 0 => 10_000 / (100 - delta),
        _ => 100,
    };
    seconds * percent as f64 / 100.0
}

/// Why a skill is not used. Each one the old client tells the player about has a sentence of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillRefusal {
    /// Not a skill one uses (a passive one), or the tables make no sense for it; nothing is said.
    NotUsable,
    NotLearned,
    WrongWeapon,
    CoolingDown,
    NotEnoughHitPoints,
    NotEnoughSpellPoints,
    NeedsTarget,
    NeedsCorpse,
    CannotAttack,
    CannotUseOnSelf,
    OnlyForAlliance,
    /// The character rides, and this is no skill for riders.
    NotWhileRiding,
    /// A skill for riders, and the character is on foot.
    NeedsMount,
}

impl SkillRefusal {
    /// The interface text that tells the player (`CANNOT_SKILL_*` of `locale_game.txt`).
    pub fn text_key(self) -> Option<&'static str> {
        Some(match self {
            Self::NotUsable => return None,
            Self::NotLearned => "CANNOT_SKILL_NOT_YET_LEARN",
            Self::WrongWeapon => "CANNOT_SKILL_NOT_MATCHABLE_WEAPON",
            Self::CoolingDown => "CANNOT_SKILL_WAIT_COOLTIME",
            Self::NotEnoughHitPoints => "CANNOT_SKILL_NOT_ENOUGH_HP",
            Self::NotEnoughSpellPoints => "CANNOT_SKILL_NOT_ENOUGH_SP",
            Self::NeedsTarget => "CANNOT_SKILL_NEED_TARGET",
            Self::NeedsCorpse => "CANNOT_SKILL_ONLY_FOR_CORPSE",
            Self::CannotAttack => "CANNOT_SKILL_ATTACK",
            Self::CannotUseOnSelf => "CANNOT_SKILL_USE_SELF",
            Self::OnlyForAlliance => "CANNOT_SKILL_ONLY_FOR_ALLIANCE",
            Self::NotWhileRiding => "CANNOT_SKILL_NOT_HORSE_SKILL",
            Self::NeedsMount => "CANNOT_SKILL_HAVE_TO_RIDE",
        })
    }
}

/// What the check needs to know about the character that wants to use a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillUser {
    /// The level of the skill in question, over all grades, as the server counts it.
    pub skill_level: u8,
    pub hit_points: i64,
    pub spell_points: i64,
    /// Sub type of the weapon in the hand; `None` for the empty hand.
    pub weapon_sub_type: Option<u8>,
    pub casting_speed: i64,
    /// The skill's last use still rests.
    pub is_cooling_down: bool,
}

/// What using a skill costs the character, as far as the client keeps track of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkillPrice {
    /// Seconds until the skill can be used again; 0 for a skill without a cool down.
    pub cooldown_seconds: f64,
}

/// The skill that says how well a character uses skills on a mount, and the level from which it can at all.
pub const RIDING_SKILL_VNUM: u32 = 109;
const RIDING_SKILL_LEVEL_FOR_SKILLS: u8 = 20;

/// Whether being on a mount, or on foot, stands in the way of `skill` (`__CheckSkillUsable`, `__CanUseSkill`):
/// riders use the skills made for riders and only once they ride well enough, everybody else the others.
/// `riding_skill_level` is the level of [`RIDING_SKILL_VNUM`]. The old client says nothing at all to a rider who does
/// not ride well enough; here the one who asks for a skill of the ground is told why nothing happens.
pub fn check_riding(skill: &SkillEntry, is_riding: bool, riding_skill_level: u8) -> Result<(), SkillRefusal> {
    match (skill.attributes.contains(SkillAttributes::HORSE_SKILL), is_riding) {
        (false, true) => Err(SkillRefusal::NotWhileRiding),
        (true, false) => Err(SkillRefusal::NeedsMount),
        (true, true) if riding_skill_level < RIDING_SKILL_LEVEL_FOR_SKILLS => Err(SkillRefusal::NotUsable),
        _ => Ok(()),
    }
}

/// Whether `user` can use `skill` now and what that costs (`__CheckSkillUsable`, in the old client's order).
pub fn check_usable(skill: &SkillEntry, user: &SkillUser) -> Result<SkillPrice, SkillRefusal> {
    let has = |attribute: SkillAttributes| skill.attributes.contains(attribute);
    if has(SkillAttributes::PASSIVE) {
        return Err(SkillRefusal::NotUsable);
    }
    if user.skill_level == 0 {
        return Err(SkillRefusal::NotLearned);
    }
    if !skill.allows_weapon(user.weapon_sub_type) {
        return Err(SkillRefusal::WrongWeapon);
    }
    if user.is_cooling_down {
        return Err(SkillRefusal::CoolingDown);
    }
    let power = skill_power(user.skill_level);
    let cost = evaluate_formula(&skill.cost_formula, power) as i64;
    if has(SkillAttributes::USES_HIT_POINTS) && cost > user.hit_points {
        return Err(SkillRefusal::NotEnoughHitPoints);
    }
    // The old client looks at the spell points for every skill, also for the ones paid with hit points.
    if cost == 0 && !has(SkillAttributes::TOGGLE) {
        // A skill that costs nothing is a broken table (`__CheckShortMana`).
        return Err(SkillRefusal::NotUsable);
    }
    let is_short_of_spell_points = if has(SkillAttributes::CAN_USE_IF_NOT_ENOUGH) { user.spell_points <= 0 } else { cost > user.spell_points };
    if is_short_of_spell_points {
        return Err(SkillRefusal::NotEnoughSpellPoints);
    }
    let cooldown_seconds = evaluate_formula(&skill.cooldown_formula, power).max(0.0).floor();
    Ok(SkillPrice { cooldown_seconds: cooldown_with_casting_speed(cooldown_seconds, user.casting_speed) })
}

/// The one the character has selected, as far as aiming a skill needs to know it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectedActor {
    pub vid: u32,
    pub is_oneself: bool,
    pub is_dead: bool,
    /// Of a kind the character can attack (a monster, a stone).
    pub is_attackable: bool,
    pub is_player: bool,
    /// From the character's middle to its middle, in centimetres.
    pub distance: f32,
}

/// On whom a skill is used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SkillAim {
    /// The skill names nobody (the server is told 0).
    Nobody,
    /// The character itself.
    Oneself,
    /// The selected one, who is near enough.
    Actor { vid: u32 },
    /// The selected one, who is too far: the character has to come within `range` centimetres first
    /// (`__ReserveUseSkill`).
    ActorOutOfRange { vid: u32, range: f32 },
}

/// On whom `skill` is used when `selected` is the character's selection (`__UseSkill`, the part about the target).
pub fn choose_aim(skill: &SkillEntry, selected: Option<SelectedActor>) -> Result<SkillAim, SkillRefusal> {
    let has = |attribute: SkillAttributes| skill.attributes.contains(attribute);
    if !(has(SkillAttributes::NEEDS_TARGET) || has(SkillAttributes::CAN_CHANGE_DIRECTION) || has(SkillAttributes::SEARCHES_TARGET)) {
        return Ok(SkillAim::Nobody);
    }
    // A skill for corpses takes the dead, every other one the living.
    let needs_corpse = has(SkillAttributes::NEEDS_CORPSE);
    let Some(target) = selected.filter(|target| target.is_dead == needs_corpse) else {
        return if has(SkillAttributes::CAN_USE_FOR_ME) {
            Ok(SkillAim::Oneself)
        } else if needs_corpse {
            Err(SkillRefusal::NeedsCorpse)
        } else {
            Err(SkillRefusal::NeedsTarget)
        };
    };
    let range = skill.target_range() as f32;
    let within_range = |target: &SelectedActor| if range > 0.0 && target.distance >= range { SkillAim::ActorOutOfRange { vid: target.vid, range } } else { SkillAim::Actor { vid: target.vid } };
    if has(SkillAttributes::ONLY_FOR_ALLIANCE) {
        return if target.is_oneself {
            if has(SkillAttributes::CAN_USE_FOR_ME) { Ok(SkillAim::Oneself) } else { Err(SkillRefusal::CannotUseOnSelf) }
        } else if !target.is_attackable && target.is_player {
            Ok(within_range(&target))
        } else if has(SkillAttributes::CAN_USE_FOR_ME) {
            // An enemy is selected: the skill lands on the character instead.
            Ok(SkillAim::Oneself)
        } else {
            Err(SkillRefusal::OnlyForAlliance)
        };
    }
    if !target.is_attackable {
        return Err(SkillRefusal::CannotAttack);
    }
    Ok(within_range(&target))
}

/// The skills that rest after their last use and until when (`TSkillInstance::fCoolTime` / `fLastUsedTime`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkillCooldowns {
    /// Skill vnum -> (when it was used, how long it rests), in seconds of the game clock.
    by_vnum: HashMap<u32, (f64, f64)>,
}

impl SkillCooldowns {
    /// Notes that the skill was used at `now` and rests for `seconds`.
    pub fn start(&mut self, vnum: u32, now: f64, seconds: f64) {
        if seconds > 0.0 {
            self.by_vnum.insert(vnum, (now, seconds));
        } else {
            self.by_vnum.remove(&vnum);
        }
    }

    /// Seconds the skill still rests at `now`; 0 when it can be used.
    pub fn remaining_seconds(&self, vnum: u32, now: f64) -> f64 {
        self.by_vnum.get(&vnum).map_or(0.0, |(started_at, seconds)| (started_at + seconds - now).max(0.0))
    }

    /// How much of its rest the skill still has at `now`: 1 right after its use, 0 when it can be used.
    pub fn remaining_share(&self, vnum: u32, now: f64) -> f64 {
        self.by_vnum.get(&vnum).map_or(0.0, |(started_at, seconds)| ((started_at + seconds - now) / seconds).clamp(0.0, 1.0))
    }

    pub fn is_running(&self, vnum: u32, now: f64) -> bool {
        self.remaining_seconds(vnum, now) > 0.0
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/skill_use.rs"]
mod tests;
