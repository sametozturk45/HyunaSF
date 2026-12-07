//! Skills of characters (original `char_skill.cpp`: `SkillList`, `CanUseSkill`, `IsLearnableSkill`,
//! `SkillLevelUp`, `SetSkillLevel`).
//!
//! The rules here are pure: they work on the skill table of the db service and the skill levels of a
//! character and say what a skill point does. Using skills in a fight is a separate step.

use hyunasf_protocol::generated::tables::{PlayerSkill, SkillTable};

use crate::job::CharacterJob;

/// Skills of a class are in two groups (the two paths a character chooses between at level 5), six each (original
/// `SkillList`).
pub const SKILLS_PER_GROUP: usize = 6;
const SKILL_LISTS: [[[u32; SKILLS_PER_GROUP]; 2]; 5] = [
    [[1, 2, 3, 4, 5, 6], [16, 17, 18, 19, 20, 21]],
    [[31, 32, 33, 34, 35, 36], [46, 47, 48, 49, 50, 51]],
    [[61, 62, 63, 64, 65, 66], [76, 77, 78, 79, 80, 81]],
    [[91, 92, 93, 94, 95, 96], [106, 107, 108, 109, 110, 111]],
    [[170, 171, 172, 173, 174, 175], [0, 0, 0, 0, 0, 0]],
];
/// Skills every character may use whatever its class (support skills, horse skills: original `CanUseSkill`).
const COMMON_SKILLS: [u32; 26] = [121, 122, 124, 126, 127, 128, 129, 130, 131, 151, 152, 153, 154, 155, 156, 157, 158, 159, 0, 0, 0, 0, 0, 0, 0, 0];
/// The highest level a skill reaches (original `SKILL_MAX_LEVEL`).
pub const SKILL_MAX_LEVEL: u8 = 40;
/// Levels where a skill moves to the next master type (original `SetSkillLevel`).
const MASTER_LEVEL: u8 = 20;
const GRAND_MASTER_LEVEL: u8 = 30;
const PERFECT_MASTER_LEVEL: u8 = 40;
/// Master types (original `SKILL_NORMAL`, ...).
pub const MASTER_TYPE_NORMAL: u8 = 0;
pub const MASTER_TYPE_MASTER: u8 = 1;
pub const MASTER_TYPE_GRAND_MASTER: u8 = 2;
pub const MASTER_TYPE_PERFECT_MASTER: u8 = 3;
/// Skills whose table flag says they cannot be raised with skill points (original `SKILL_FLAG_DISABLE_BY_POINT_UP`).
const FLAG_DISABLE_BY_POINT_UP: u32 = 1 << 22;
/// Skill kinds that are not class skills: 0 are the support skills (they use the sub skill points), 5 the horse
/// skills.
const KIND_SUPPORT: u8 = 0;

/// The skills of a class and group (an empty list for a character that has no group yet).
pub fn group_skills(job: CharacterJob, skill_group: u8) -> &'static [u32; SKILLS_PER_GROUP] {
    const NONE: [u32; SKILLS_PER_GROUP] = [0; SKILLS_PER_GROUP];
    let job_index = match job {
        CharacterJob::Warrior => 0,
        CharacterJob::Assassin => 1,
        CharacterJob::Sura => 2,
        CharacterJob::Shaman => 3,
        CharacterJob::Wolfman => 4,
    };
    match skill_group {
        1 | 2 => &SKILL_LISTS[job_index][usize::from(skill_group) - 1],
        _ => &NONE,
    }
}

/// Whether a character of this class and group may use the skill (original `CanUseSkill`).
pub fn can_use_skill(job: CharacterJob, skill_group: u8, skill_vnum: u32) -> bool {
    skill_vnum != 0 && (group_skills(job, skill_group).contains(&skill_vnum) || COMMON_SKILLS.contains(&skill_vnum))
}

/// What a skill point can do for a skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillUpRefusal {
    NoSuchSkill,
    /// The character is not allowed to learn it (wrong class / no group).
    NotLearnable,
    /// Points cannot raise it any more (master levels are for books and quests) or its flag forbids points.
    NotByPoints,
    LevelTooLow,
    /// The skill that has to be learned first is not learned enough.
    PreSkillMissing,
    NoSkillPoint,
}

/// Which skill point pool a skill uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillPointPool {
    /// Class skills.
    Skill,
    /// Support skills.
    SubSkill,
}

/// What raising a skill by one point does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillUp {
    pub pool: SkillPointPool,
    pub new_level: u8,
}

/// Sets the level of a skill and the master type that goes with it (original `SetSkillLevel`).
pub fn set_skill_level(skill: &mut PlayerSkill, level: u8) {
    skill.level = level.min(SKILL_MAX_LEVEL);
    skill.master_type = match level {
        level if level >= PERFECT_MASTER_LEVEL => MASTER_TYPE_PERFECT_MASTER,
        level if level >= GRAND_MASTER_LEVEL => MASTER_TYPE_GRAND_MASTER,
        level if level >= MASTER_LEVEL => MASTER_TYPE_MASTER,
        _ => MASTER_TYPE_NORMAL,
    };
}

/// What the rules need to know about the character that raises a skill.
#[derive(Debug, Clone, Copy)]
pub struct Learner {
    pub job: CharacterJob,
    pub skill_group: u8,
    pub level: u8,
    pub skill_points: i64,
    pub sub_skill_points: i64,
}

fn job_index(job: CharacterJob) -> u8 {
    match job {
        CharacterJob::Warrior => 0,
        CharacterJob::Assassin => 1,
        CharacterJob::Sura => 2,
        CharacterJob::Shaman => 3,
        CharacterJob::Wolfman => 4,
    }
}

/// Raises a skill by one skill point (original `SkillLevelUp` with `SKILL_UP_BY_POINT`). `skills` are the levels
/// of the character by skill vnum; the caller takes the point out of its pool when this returns `Ok`. A class
/// skill that reaches level 15 may jump to the master level 20 (the chance grows with every level).
pub fn level_up_by_point(skills: &mut [PlayerSkill], skill_table: &std::collections::HashMap<u32, SkillTable>, learner: &Learner, vnum: u32, random: &mut fastrand::Rng) -> Result<SkillUp, SkillUpRefusal> {
    use SkillUpRefusal::*;
    let proto = skill_table.get(&vnum).ok_or(NoSuchSkill)?;
    let current = skills.get(vnum as usize).ok_or(NoSuchSkill)?.clone();
    // Learnable: a class skill of the character's class (and a group chosen), or a support skill.
    if current.level >= SKILL_MAX_LEVEL {
        return Err(NotLearnable);
    }
    let learnable = match proto.kind {
        KIND_SUPPORT => current.level < proto.max_level,
        kind @ (1..=4 | 7) => learner.skill_group != 0 && kind - 1 == job_index(learner.job),
        _ => false,
    };
    if !learnable || learner.skill_group == 0 {
        return Err(NotLearnable);
    }
    // Points only take a skill through the normal levels; master levels come from books and quests.
    if current.master_type != MASTER_TYPE_NORMAL || proto.flag & FLAG_DISABLE_BY_POINT_UP != 0 {
        return Err(NotByPoints);
    }
    if learner.level < proto.level_limit {
        return Err(LevelTooLow);
    }
    if proto.pre_skill_vnum != 0 {
        let pre = skills.get(proto.pre_skill_vnum as usize).cloned().unwrap_or_default();
        if pre.master_type == MASTER_TYPE_NORMAL && pre.level < proto.pre_skill_level {
            return Err(PreSkillMissing);
        }
    }
    let pool = if proto.kind == KIND_SUPPORT { SkillPointPool::SubSkill } else { SkillPointPool::Skill };
    let available = if pool == SkillPointPool::Skill { learner.skill_points } else { learner.sub_skill_points };
    if available < 1 {
        return Err(NoSkillPoint);
    }

    let slot = &mut skills[vnum as usize];
    set_skill_level(slot, current.level + 1);
    if proto.kind != KIND_SUPPORT && slot.master_type == MASTER_TYPE_NORMAL && slot.level >= 15 && random.u32(1..=21 - u32::from(slot.level.min(20))) == 1 {
        set_skill_level(slot, MASTER_LEVEL);
    }
    Ok(SkillUp { pool, new_level: slot.level })
}

#[cfg(test)]
#[path = "../../../tests/unit/game/skills.rs"]
mod tests;
