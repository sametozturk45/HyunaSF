//! The skill page of the character window ([`super::character_screen`]): the skills of the character's skill
//! group in rows, each with its three grades side by side, and the support skills in a grid under them.
//!
//! This is `RefreshSkill` and its helpers of the old client's `uicharacternew.py`. A skill's row shows its icon
//! at every grade; the grade the character is at is the one that counts and carries the level, the others are
//! dimmed. While the character has taken no skill group it can look at both: nothing counts then. A skill point
//! brings a button next to every skill it can be spent on.
//!
//! A secondary click on a skill uses it (`ClickSkillSlot`).
//!
//! A skill that rests after its use has its icon covered by as much as is left of the rest, as on the quick slot
//! bar. A skill that is switched on stands out (the slot part's `item-mark`; `ActivateSlot`).
//!
//! Not here yet: the horse and buffi pages (the second and third group button of a
//! character with a skill group), the party bonus buttons, language and guild skills.

use hyunasf_assets::formats::skill_catalog::SKILL_GRADE_COUNT;
use hyunasf_ui::{ScreenView, SlotItem, TooltipLine};

use crate::game::skill_book::{JOB_SKILL_COUNT, SKILL_GROUP_COUNT, ShownSkillRank};

/// The slots of a skill's row, one per grade, and the button that spends a skill point on the skill.
const GRADE_SLOT_IDS: [[&str; SKILL_GRADE_COUNT]; JOB_SKILL_COUNT] = [
    ["skill-1-normal", "skill-1-master", "skill-1-grand-master"],
    ["skill-2-normal", "skill-2-master", "skill-2-grand-master"],
    ["skill-3-normal", "skill-3-master", "skill-3-grand-master"],
    ["skill-4-normal", "skill-4-master", "skill-4-grand-master"],
    ["skill-5-normal", "skill-5-master", "skill-5-grand-master"],
    ["skill-6-normal", "skill-6-master", "skill-6-grand-master"],
];
const RAISE_BUTTON_IDS: [&str; JOB_SKILL_COUNT] = ["skill-1-raise", "skill-2-raise", "skill-3-raise", "skill-4-raise", "skill-5-raise", "skill-6-raise"];
/// The grid of the support skills.
const SUPPORT_SKILLS_ID: &str = "support-skills";
/// How many skill points are left to spend.
const SKILL_POINTS_ID: &str = "skill-points";
/// The buttons a character without a skill group looks at the two groups with, the name on each, and the text
/// that names the group once it is taken.
const GROUP_BUTTON_IDS: [&str; SKILL_GROUP_COUNT as usize] = ["skill-group-button-1", "skill-group-button-2"];
const GROUP_BUTTON_NAME_IDS: [&str; SKILL_GROUP_COUNT as usize] = ["skill-group-name-1", "skill-group-name-2"];
const GROUP_NAME_ID: &str = "skill-group-name";
/// Parts of pages that are not here yet; a theme may leave them out. They stay hidden.
const NEVER_SHOWN_IDS: [&str; 4] = ["skill-group-button-3", "buffi-skill-page", "party-bonus-page", "support-skill-point-value"];

/// The ids a theme has to have for this page.
pub(super) fn required_ids() -> impl Iterator<Item = &'static str> {
    GRADE_SLOT_IDS.into_iter().flatten().chain(RAISE_BUTTON_IDS).chain(GROUP_BUTTON_IDS).chain(GROUP_BUTTON_NAME_IDS).chain([SUPPORT_SKILLS_ID, SKILL_POINTS_ID, GROUP_NAME_ID])
}

/// A skill as the page shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct ShownSkill {
    pub vnum: u32,
    /// The skill's icon at each grade.
    pub grade_icon_paths: [String; SKILL_GRADE_COUNT],
    pub rank: ShownSkillRank,
    /// What the pointer on the skill says.
    pub tooltip: Vec<TooltipLine>,
    /// A skill point can be spent on it right now.
    pub can_be_raised: bool,
    /// How much of its rest the skill still has before it can be used again: 1 right after its use, 0 when ready.
    pub rest_share: f32,
    /// The skill is switched on right now (a skill that stays on until it is used again).
    pub is_switched_on: bool,
}

/// The skills of one skill group of the character's job.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShownSkillGroup {
    pub name: String,
    /// By row; `None` for a skill the client's tables do not describe (the row stays empty).
    pub skills: Vec<Option<ShownSkill>>,
}

/// Everything the skill page shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkillSheet {
    /// The skill group the character has taken (1 or 2); 0 while it has none.
    pub chosen_group: u8,
    /// The groups there are to show: the taken one alone, or all the job has while none is taken.
    pub groups: Vec<ShownSkillGroup>,
    /// Skill points not spent yet.
    pub skill_points: i64,
    /// The support skills, each with the cell of the support grid it lies in.
    pub support_skills: Vec<(usize, ShownSkill)>,
}

impl SkillSheet {
    /// Whether the character has taken a skill group: only then do its skills count (`__CanUseSkillNow`).
    fn has_chosen_group(&self) -> bool {
        self.chosen_group != 0
    }

    /// The group that is shown when the user looks at the `looked_at`th one: the taken group whatever was looked
    /// at before it was taken.
    fn shown_group(&self, looked_at: usize) -> Option<&ShownSkillGroup> {
        self.groups.get(if self.has_chosen_group() { 0 } else { looked_at })
    }

    /// The skill in `row` of the shown group.
    fn skill_in_row(&self, looked_at: usize, row: usize) -> Option<&ShownSkill> {
        self.shown_group(looked_at)?.skills.get(row)?.as_ref()
    }
}

/// What a click on the button `id` of this page asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SkillPageClick {
    /// Look at this group (a character without a skill group).
    LookAtGroup(usize),
    /// Spend a skill point on this skill.
    RaiseSkill(u32),
}

pub(super) fn click_on(id: &str, sheet: &SkillSheet, looked_at: usize) -> Option<SkillPageClick> {
    if let Some(group) = GROUP_BUTTON_IDS.iter().position(|button_id| *button_id == id) {
        return (!sheet.has_chosen_group() && group < sheet.groups.len()).then_some(SkillPageClick::LookAtGroup(group));
    }
    let row = RAISE_BUTTON_IDS.iter().position(|button_id| *button_id == id)?;
    sheet.skill_in_row(looked_at, row).filter(|skill| skill.can_be_raised).map(|skill| SkillPageClick::RaiseSkill(skill.vnum))
}

/// The skill a secondary click on cell `cell` of the slots part `id` uses: the skill of the row, on the grade the
/// character is at (the other grades are only shown), or the support skill in that cell.
pub(super) fn skill_used_by(id: &str, cell: usize, sheet: &SkillSheet, looked_at: usize) -> Option<u32> {
    if id == SUPPORT_SKILLS_ID {
        return sheet.support_skills.iter().find(|(skill_cell, _)| *skill_cell == cell).map(|(_, skill)| skill.vnum);
    }
    let (row, grade_column) = GRADE_SLOT_IDS.iter().enumerate().find_map(|(row, slot_ids)| Some((row, slot_ids.iter().position(|slot_id| *slot_id == id)?)))?;
    sheet.skill_in_row(looked_at, row).filter(|skill| sheet.has_chosen_group() && skill.rank.grade_column() == grade_column).map(|skill| skill.vnum)
}

/// The one item of a grade's slot: the skill's icon at that grade. The grade the character is at carries the
/// level, the cover of a skill that rests and the mark of one that is switched on; the others, and every grade
/// while no skill group is taken, are dimmed.
fn grade_slot_item(skill: &ShownSkill, grade_column: usize, counts: bool) -> SlotItem {
    let is_current = counts && skill.rank.grade_column() == grade_column;
    SlotItem { count_text: if is_current { skill.rank.level_text() } else { None }, tooltip: skill.tooltip.clone(), is_marked: is_current && skill.is_switched_on, is_dimmed: !is_current, rest_share: if is_current { skill.rest_share } else { 0.0 }, ..SlotItem::new(0, skill.grade_icon_paths[grade_column].clone()) }
}

/// Writes the page into its parts.
pub(super) fn write(view: &mut ScreenView, sheet: &SkillSheet, looked_at: usize) {
    let has_chosen_group = sheet.has_chosen_group();
    for (row, slot_ids) in GRADE_SLOT_IDS.into_iter().enumerate() {
        let skill = sheet.skill_in_row(looked_at, row);
        for (grade_column, slot_id) in slot_ids.into_iter().enumerate() {
            view.set_slot_items(slot_id, skill.map(|skill| grade_slot_item(skill, grade_column, has_chosen_group)).into_iter().collect());
        }
        view.set_hidden(RAISE_BUTTON_IDS[row], !skill.is_some_and(|skill| skill.can_be_raised));
    }
    let support_items = sheet.support_skills.iter().map(|(cell, skill)| SlotItem { count_text: skill.rank.level_text(), tooltip: skill.tooltip.clone(), is_marked: skill.is_switched_on, rest_share: skill.rest_share, ..SlotItem::new(*cell, skill.grade_icon_paths[skill.rank.grade_column()].clone()) });
    view.set_slot_items(SUPPORT_SKILLS_ID, support_items.collect());
    view.set_text(SKILL_POINTS_ID, sheet.skill_points.max(0).to_string());
    // Without a skill group: a button per group to look at. With one: its name alone.
    for (group, (button_id, name_id)) in GROUP_BUTTON_IDS.into_iter().zip(GROUP_BUTTON_NAME_IDS).enumerate() {
        let group_to_look_at = sheet.groups.get(group).filter(|_| !has_chosen_group);
        view.set_hidden(button_id, group_to_look_at.is_none());
        view.set_selected(button_id, group == looked_at);
        view.set_text(name_id, group_to_look_at.map(|group| group.name.clone()).unwrap_or_default());
    }
    view.set_hidden(GROUP_NAME_ID, !has_chosen_group);
    view.set_text(GROUP_NAME_ID, sheet.shown_group(looked_at).filter(|_| has_chosen_group).map(|group| group.name.clone()).unwrap_or_default());
    for id in NEVER_SHOWN_IDS {
        view.set_hidden(id, true);
    }
}
