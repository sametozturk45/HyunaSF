//! Whether the played character can use a skill right now, on whom, and how long the skill then rests (pure).
//!
//! As in the old client the client decides this before it asks the server (`CPythonPlayer::__UseSkill`,
//! `__CheckSkillUsable`, `__RunCoolTime`); the server checks again and has the last word on cost and damage. A
//! refusal is told to the player with the old client's own sentences (`USE_SKILL_ERROR_TAIL_DICT`).
//!
//! Not here: riding (horse skills, skills refused on a mount), safe zones, fishing, the bottle and arrow
//! conditions, picking a target in front of the character (`SEARCH_TARGET`), party and guild skills.

use std::collections::HashMap;

use hyunasf_assets::formats::skill_catalog::{SkillAttributes, SkillEntry};
use hyunasf_poly::Poly;

/// How strong a skill of each level is, in percent (`LocaleService_GetSkillPower`, the international table). The
/// formulas of the skill tables take it as `k` (or `SkillPoint`), as a fraction.
const SKILL_POWER_PERCENT_BY_LEVEL: [u8; 42] = [0, 5, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32, 34, 36, 38, 40, 50, 52, 54, 56, 58, 60, 63, 66, 69, 72, 82, 85, 88, 91, 94, 98, 102, 106, 110, 115, 125, 125];
/// The names the formulas know the skill's power by.
const POWER_VARIABLE_NAMES: [&str; 2] = ["k", "SkillPoint"];
/// The casting speed that leaves a cool down as the table says it.
const NORMAL_CASTING_SPEED: i64 = 100;

/// The power of a skill trained to `level`, as the fraction the formulas work with; levels the table does not
/// have are powerless.
pub fn skill_power(level: u8) -> f64 {
    SKILL_POWER_PERCENT_BY_LEVEL.get(usize::from(level)).map_or(0.0, |percent| f64::from(*percent) / 100.0)
}

/// What a formula of the skill table gives for a skill of this `power` (`SSkillData::ProcessFormula`). An empty or
/// unreadable formula gives 0; variables other than the power count as 0.
pub fn evaluate_formula(formula: &str, power: f64) -> f64 {
    let mut poly = Poly::new();
    if formula.trim().is_empty() || !poly.analyze(formula) {
        return 0.0;
    }
    for name in POWER_VARIABLE_NAMES {
        // A formula that does not use the name is not an error.
        poly.set_var(name, power);
    }
    poly.eval()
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
