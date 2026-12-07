//! Which skills the played character's skill page lists and how a skill's training is shown (pure).
//!
//! The server knows skills by vnum only. Which of them belong to a job's skill group, and in which row of the
//! page each stands, is the client's own knowledge: the old client's `playersettingmodule.py`
//! (`SKILL_INDEX_DICT`, with the sixth skills on: `NEW_678TH_SKILL_ENABLE`) and `uicharacternew.py`
//! (`SHOW_LIMIT_SUPPORT_SKILL_LIST`, the support skills that are shown at all).

use hyunasf_assets::formats::interface_texts::{InterfaceTexts, TextArgument};
use hyunasf_assets::formats::motion::player_motion_table::PlayerJob;
use hyunasf_assets::formats::skill_catalog::{SKILL_GRADE_COUNT, SkillEntry};
use hyunasf_client::events::SkillRank;
use hyunasf_ui::TooltipLine;

use super::item_tooltip::{line_class, split_description};

/// How many skills a skill group of a job has; each stands in a row of its own.
pub const JOB_SKILL_COUNT: usize = 6;
/// The skill groups a job has to choose from.
pub const SKILL_GROUP_COUNT: u8 = 2;
/// The support skills the page shows and the cell of the support grid each lies in (the grid has cells for
/// support skills that are never shown).
pub const SUPPORT_SKILL_CELLS: [(usize, u32); 6] = [(0, 122), (1, 123), (2, 121), (3, 124), (5, 129), (9, 131)];

/// The slot of the character's skill table the first skill of its skill group lies in; the others follow
/// (`player.SetSkill(i + 1, ...)` in `playersettingmodule.py`). The quick slot bar names skills by these slots.
const FIRST_JOB_SKILL_SLOT: u8 = 1;
/// The slot of the first support skill (`player.SetSkill(i + 100 + 1, ...)`).
const FIRST_SUPPORT_SKILL_SLOT: u8 = 101;
/// The support skills in the order of their slots (the `SUPPORT` row of `SKILL_INDEX_DICT`, the same for every
/// job); 0 is a slot without a skill. A support skill's cell of the page's grid is its place in this list.
const SUPPORT_SKILL_VNUMS_BY_SLOT: [u32; 10] = [122, 123, 121, 124, 125, 129, 0, 0, 130, 131];

/// The skill in the slot `skill_slot` of the skill table of a character of `job` that has taken `skill_group`
/// (0: none yet, so only the support skills have slots). `None` for a slot without a skill.
pub fn skill_vnum_in_slot(job: PlayerJob, skill_group: u8, skill_slot: u8) -> Option<u32> {
    if skill_slot >= FIRST_SUPPORT_SKILL_SLOT {
        return SUPPORT_SKILL_VNUMS_BY_SLOT.get(usize::from(skill_slot - FIRST_SUPPORT_SKILL_SLOT)).copied().filter(|vnum| *vnum != 0);
    }
    let row = usize::from(skill_slot.checked_sub(FIRST_JOB_SKILL_SLOT)?);
    job_skill_vnums(job, skill_group)?.get(row).copied()
}

/// The slot of the skill table the skill `vnum` lies in; the other way round of [`skill_vnum_in_slot`].
pub fn skill_slot_of(job: PlayerJob, skill_group: u8, vnum: u32) -> Option<u8> {
    let job_skill_row = job_skill_vnums(job, skill_group).and_then(|vnums| vnums.iter().position(|job_vnum| *job_vnum == vnum));
    let support_skill_index = || SUPPORT_SKILL_VNUMS_BY_SLOT.iter().position(|support_vnum| *support_vnum == vnum && vnum != 0);
    job_skill_row.map(|row| FIRST_JOB_SKILL_SLOT + row as u8).or_else(|| support_skill_index().map(|index| FIRST_SUPPORT_SKILL_SLOT + index as u8))
}

/// Levels a skill goes through before the next master type: 20 normal levels, 10 master levels, 10 grand master
/// levels, then perfect (`CPythonPlayer::SetSkillLevel_`).
const FIRST_LEVEL_OF_MASTER_TYPE: [u8; 4] = [0, 20, 30, 40];
/// The longest line of a skill's description in characters (`AppendDescription(description, 25)`).
const DESCRIPTION_LINE_LENGTH: usize = 25;
/// The interface text for a skill's level out of its highest: `%d (Max. %d)`.
const LEVEL_WITH_MAXIMUM_TEXT_KEY: &str = "TOOLTIP_SKILL_LEVEL_WITH_MAX";

/// The skills of `job`'s skill group `skill_group` (1 or 2), first row first. `None` for a group the job does not
/// have (the wolfman has one only).
pub fn job_skill_vnums(job: PlayerJob, skill_group: u8) -> Option<[u32; JOB_SKILL_COUNT]> {
    let first_vnum = match (job, skill_group) {
        (PlayerJob::Warrior, 1) => 1,
        (PlayerJob::Warrior, 2) => 16,
        (PlayerJob::Assassin, 1) => 31,
        (PlayerJob::Assassin, 2) => 46,
        (PlayerJob::Sura, 1) => 61,
        (PlayerJob::Sura, 2) => 76,
        (PlayerJob::Shaman, 1) => 91,
        (PlayerJob::Shaman, 2) => 106,
        (PlayerJob::Wolfman, 1) => 170,
        _ => return None,
    };
    Some(std::array::from_fn(|row| first_vnum + row as u32))
}

/// The interface text that names `job`'s skill group `skill_group` (`SKILL_GROUP_NAME_DICT`).
pub fn skill_group_name_key(job: PlayerJob, skill_group: u8) -> Option<&'static str> {
    Some(match (job, skill_group) {
        (PlayerJob::Warrior, 1) => "SKILL_GROUP_WARRIOR_1",
        (PlayerJob::Warrior, 2) => "SKILL_GROUP_WARRIOR_2",
        (PlayerJob::Assassin, 1) => "SKILL_GROUP_ASSASSIN_1",
        (PlayerJob::Assassin, 2) => "SKILL_GROUP_ASSASSIN_2",
        (PlayerJob::Sura, 1) => "SKILL_GROUP_SURA_1",
        (PlayerJob::Sura, 2) => "SKILL_GROUP_SURA_2",
        (PlayerJob::Shaman, 1) => "SKILL_GROUP_SHAMAN_1",
        (PlayerJob::Shaman, 2) => "SKILL_GROUP_SHAMAN_2",
        (PlayerJob::Wolfman, 1) => "JOB_WOLFMAN1",
        (PlayerJob::Wolfman, 2) => "JOB_WOLFMAN2",
        _ => return None,
    })
}

/// A skill's training as the page shows it: the grade and the level inside that grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShownSkillRank {
    /// 0 normal, 1 master, 2 grand master, 3 perfect master.
    pub grade: u8,
    /// Counted from 1 inside a grade above normal; 0 is an untrained skill.
    pub level: u8,
    /// The level over all grades, as the server counts it.
    pub overall_level: u8,
}

impl ShownSkillRank {
    pub fn of(rank: SkillRank) -> Self {
        let grade = rank.master_type.min(FIRST_LEVEL_OF_MASTER_TYPE.len() as u8 - 1);
        let level = if grade == 0 { rank.level } else { (rank.level + 1).saturating_sub(FIRST_LEVEL_OF_MASTER_TYPE[usize::from(grade)]) };
        Self { grade, level, overall_level: rank.level }
    }

    /// The column of the page (and the name and icon of the skill) this grade is shown with: the perfect master
    /// shares the grand master's.
    pub fn grade_column(self) -> usize {
        usize::from(self.grade).min(SKILL_GRADE_COUNT - 1)
    }

    /// The number written on the skill's icon (`CSlotWindow::SetSlotCountNew`): the level, with the grade's
    /// letter before it above normal; nothing for an untrained skill.
    pub fn level_text(self) -> Option<String> {
        let grade_letter = match self.grade {
            0 => "",
            1 => "m",
            2 => "g",
            _ => "p",
        };
        (self.level > 0).then(|| format!("{grade_letter}{}", self.level))
    }
}

/// Whether a skill point can be spent on `skill` trained to `rank` (`RefreshSkillPlusButton`,
/// `skill.CanLevelUpSkill`): only at the normal grade, below the skill's highest level.
pub fn can_spend_point_on(skill: &SkillEntry, rank: ShownSkillRank) -> bool {
    rank.grade == 0 && rank.level < skill.maximum_level && !skill.cannot_level_up
}

/// What the pointer on `skill` trained to `rank` says: the name at that grade, what the skill is, its conditions
/// and how far it is trained.
pub fn skill_tooltip_lines(skill: &SkillEntry, rank: ShownSkillRank, texts: &InterfaceTexts) -> Vec<TooltipLine> {
    let mut lines = vec![TooltipLine::classed(skill.grade_names[rank.grade_column()].clone(), line_class::TITLE)];
    if !skill.description.is_empty() {
        lines.push(TooltipLine::gap());
        lines.extend(split_description(&skill.description, DESCRIPTION_LINE_LENGTH).into_iter().map(|line| TooltipLine::classed(line, line_class::DESCRIPTION)));
    }
    if !skill.conditions.is_empty() {
        lines.push(TooltipLine::gap());
        lines.extend(skill.conditions.iter().map(|condition| TooltipLine::classed(condition.clone(), line_class::CONDITION)));
    }
    if let Some(level_text) = texts.format(LEVEL_WITH_MAXIMUM_TEXT_KEY, &[TextArgument::Integer(i64::from(rank.overall_level)), TextArgument::Integer(i64::from(skill.maximum_level))]) {
        lines.push(TooltipLine::gap());
        lines.push(TooltipLine::classed(level_text, line_class::NORMAL));
    }
    lines
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/skill_book.rs"]
mod tests;
