//! What the pointer on a skill says (pure): the skill's name at the character's grade, what it is, and what it
//! does, lasts, rests and costs at the level the character has it and at the next one.
//!
//! This is the old client's `SkillToolTip` (`uitooltip.py`: `SetSkillNew`, `AppendDefaultData`,
//! `AppendSkillConditionData`, `AppendSkillDataNew`, `AppendSkillLevelDescriptionNew`) with the numbers of
//! `PythonSkill.cpp` (`GetAffectDescription`, `GetDuration`, `GetSkillCoolTime`, `GetNeedSP`,
//! `GetContinuationSP`). The numbers are the client's own reckoning from the skill tables and the character's
//! points; what a skill really does is decided by the server.
//!
//! Not here: the level a character needs for a skill (no table of this client names one), what a skill needs
//! before it can be raised (the client's tables name nothing), and the tooltips of their own that leadership, horse
//! summoning and the guild skills have in the old client: those say how far they are trained, as before.

use hyunasf_assets::formats::interface_texts::{InterfaceTexts, TextArgument, format_text};
use hyunasf_assets::formats::skill_catalog::{SkillAttributes, SkillEffectLine, SkillEntry};
use hyunasf_ui::TooltipLine;

use super::item_tooltip::{line_class, split_description};
use super::skill_book::ShownSkillRank;
use super::skill_use::{SkillFormulaValues, evaluate_formula_for, skill_power};

/// The longest line of a skill's description in characters (`AppendDescription(description, 25)`).
const DESCRIPTION_LINE_LENGTH: usize = 25;
/// The last level of each grade below perfect master (`skillMaxLevelEndDict`): there the skill is as far as the
/// grade goes.
const LAST_LEVEL_OF_GRADE: [u8; 3] = [20, 10, 10];
/// The grade that is the end of a skill's training: it has no level and no next level.
const PERFECT_MASTER_GRADE: u8 = 3;
/// A number written like this in an effect line is shown without its fraction, cut off rather than rounded.
const WHOLE_NUMBER_PLACEHOLDER: &str = "%.0f";
/// What the cost formula gives for a skill that takes all the spell points there are.
const COST_OF_ALL_SPELL_POINTS: i64 = -1;

/// The interface texts of the tooltip (`locale_game.txt`).
mod text_key {
    /// The line under the name above the normal grade, by grade (1 master .. 3 perfect master); `%s` is the
    /// skill's name at the normal grade.
    pub const GRADE_NAMES: [&str; 3] = ["SKILL_GRADE_NAME_MASTER", "SKILL_GRADE_NAME_GRAND_MASTER", "SKILL_GRADE_NAME_PERFECT_MASTER"];
    pub const LEVEL: &str = "TOOLTIP_SKILL_LEVEL";
    /// The level of a skill that is as far as its grade goes.
    pub const LAST_LEVEL: &str = "TOOLTIP_SKILL_LEVEL_MASTER";
    /// The level over all grades out of the highest, for a skill that says nothing else about its levels.
    pub const LEVEL_WITH_MAXIMUM: &str = "TOOLTIP_SKILL_LEVEL_WITH_MAX";
    pub const NEXT_LEVEL: &str = "TOOLTIP_NEXT_SKILL_LEVEL_1";
    pub const DURATION: &str = "TOOLTIP_SKILL_DURATION";
    /// The seconds follow the text, a space apart (the text file ends the text with that space; the reader of
    /// the texts drops it).
    pub const COOLDOWN: &str = "TOOLTIP_SKILL_COOL_TIME";
    pub const HIT_POINT_COST: &str = "TOOLTIP_NEED_HP";
    pub const HIT_POINT_COST_PER_SECOND: &str = "TOOLTIP_NEED_HP_PER_SEC";
    pub const SPELL_POINT_COST: &str = "TOOLTIP_NEED_SP";
    pub const ALL_SPELL_POINTS_COST: &str = "TOOLTIP_NEED_ALL_SP";
    pub const SPELL_POINT_COST_PER_SECOND: &str = "TOOLTIP_NEED_SP_PER_SEC";
}

/// What a skill is like at one level: the numbers the tooltip shows for it.
struct SkillAtLevel<'skill> {
    skill: &'skill SkillEntry,
    /// The skill's power at the level, as the formulas take it.
    power: f64,
    values: &'skill SkillFormulaValues,
}

impl SkillAtLevel<'_> {
    fn formula(&self, formula: &str) -> f64 {
        evaluate_formula_for(formula, self.power, Some(self.values))
    }

    /// A formula's result as a count of something (seconds, points): whole, never below 0.
    fn count(&self, formula: &str) -> i64 {
        self.formula(formula).max(0.0) as i64
    }

    /// What one use costs; [`COST_OF_ALL_SPELL_POINTS`] stands for everything.
    fn cost(&self) -> i64 {
        self.formula(&self.skill.cost_formula) as i64
    }

    /// Whether there is anything to say about the skill at this level (`HasSkillLevelDescription`).
    fn has_description(&self) -> bool {
        !self.skill.effect_lines.is_empty() || self.count(&self.skill.cooldown_formula) > 0 || self.cost() > 0
    }

    /// An effect line with its numbers written in (`GetAffectDescription`): the numbers are shown without their
    /// sign, the text says which way they go.
    fn effect_text(&self, line: &SkillEffectLine) -> String {
        let shows_whole_numbers = line.text.contains(WHOLE_NUMBER_PLACEHOLDER);
        let number_of = |formula: &str| {
            let number = self.formula(formula).abs();
            TextArgument::Decimal(if shows_whole_numbers { number.floor() } else { number })
        };
        format_text(&line.text, &[number_of(&line.minimum_formula), number_of(&line.maximum_formula)])
    }

    /// What the skill does, how long that lasts, how long the skill rests and what it costs, a line each, all of
    /// `class` (`AppendSkillLevelDescriptionNew`).
    fn description_lines(&self, texts: &InterfaceTexts, class: &'static str) -> Vec<TooltipLine> {
        let mut texts_of_lines: Vec<String> = self.skill.effect_lines.iter().map(|line| self.effect_text(line)).collect();
        let with_count = |key: &str, count: i64| texts.format(key, &[TextArgument::Integer(count)]);
        let duration_seconds = self.count(&self.skill.duration_formula);
        if duration_seconds > 0 {
            texts_of_lines.extend(with_count(text_key::DURATION, duration_seconds));
        }
        let cooldown_seconds = self.count(&self.skill.cooldown_formula);
        if cooldown_seconds > 0 {
            texts_of_lines.extend(texts.get(text_key::COOLDOWN).map(|label| format!("{} {cooldown_seconds}", label.trim_end())));
        }
        let cost = self.cost();
        if cost != 0 {
            let (cost_key, cost_per_second_key) = if self.skill.attributes.contains(SkillAttributes::USES_HIT_POINTS) { (text_key::HIT_POINT_COST, text_key::HIT_POINT_COST_PER_SECOND) } else { (text_key::SPELL_POINT_COST, text_key::SPELL_POINT_COST_PER_SECOND) };
            let takes_all_spell_points = cost == COST_OF_ALL_SPELL_POINTS && cost_key == text_key::SPELL_POINT_COST;
            texts_of_lines.extend(if takes_all_spell_points { texts.get(text_key::ALL_SPELL_POINTS_COST).map(str::to_owned) } else { with_count(cost_key, cost) });
            let cost_per_second = self.count(&self.skill.continuation_cost_formula);
            if cost_per_second > 0 {
                texts_of_lines.extend(with_count(cost_per_second_key, cost_per_second));
            }
        }
        texts_of_lines.into_iter().map(|text| TooltipLine::classed(text, class)).collect()
    }
}

/// What the pointer on `skill` trained to `rank` says to the character with the points `values`: the name at
/// that grade, what the skill is, its conditions, and what it does at the character's level and at the next one.
/// A skill the tables say nothing about by level only says how far it is trained.
pub fn skill_tooltip_lines(skill: &SkillEntry, rank: ShownSkillRank, values: &SkillFormulaValues, texts: &InterfaceTexts) -> Vec<TooltipLine> {
    let mut lines = vec![TooltipLine::classed(skill.grade_names[rank.grade_column()].clone(), line_class::TITLE)];
    let mut add_group = |group: Vec<TooltipLine>| {
        if !group.is_empty() {
            lines.push(TooltipLine::gap());
            lines.extend(group);
        }
    };
    // Above the normal grade the grade is named, with the skill's first name.
    let grade_name_key = usize::from(rank.grade).checked_sub(1).and_then(|index| text_key::GRADE_NAMES.get(index));
    add_group(grade_name_key.and_then(|key| texts.format(key, &[TextArgument::Text(skill.name())])).map(|text| TooltipLine::classed(text, line_class::POSITIVE)).into_iter().collect());
    add_group(split_description(&skill.description, DESCRIPTION_LINE_LENGTH).into_iter().map(|line| TooltipLine::classed(line, line_class::DESCRIPTION)).collect());
    add_group(skill.conditions.iter().map(|condition| TooltipLine::classed(condition.clone(), line_class::CONDITION)).collect());

    let at_level = |overall_level: u8| SkillAtLevel { skill, power: skill_power(overall_level), values };
    let (now, next) = (at_level(rank.overall_level), at_level(rank.overall_level.saturating_add(1)));
    if !now.has_description() && !next.has_description() {
        add_group(texts.format(text_key::LEVEL_WITH_MAXIMUM, &[TextArgument::Integer(i64::from(rank.overall_level)), TextArgument::Integer(i64::from(skill.maximum_level))]).map(|text| TooltipLine::classed(text, line_class::NORMAL)).into_iter().collect());
        return lines;
    }
    let is_perfect_master = rank.grade >= PERFECT_MASTER_GRADE;
    let last_level = LAST_LEVEL_OF_GRADE.get(usize::from(rank.grade)).copied().unwrap_or(LAST_LEVEL_OF_GRADE[0]);
    let headed = |heading: Option<String>, heading_class: &'static str, description: Vec<TooltipLine>| heading.map(|text| TooltipLine::classed(text, heading_class)).into_iter().chain(description).collect::<Vec<_>>();
    // The level the character has the skill at; the perfect master has no level to name.
    if rank.level > 0 && now.has_description() {
        let level = [TextArgument::Integer(i64::from(rank.level))];
        let heading = if is_perfect_master { None } else { texts.format(if rank.level == last_level { text_key::LAST_LEVEL } else { text_key::LEVEL }, &level) };
        add_group(headed(heading, line_class::NORMAL, now.description_lines(texts, line_class::NORMAL)));
    }
    // The next level of the grade, in the colour of what is not there yet.
    if !is_perfect_master && rank.level < last_level && next.has_description() {
        let heading = texts.format(text_key::NEXT_LEVEL, &[TextArgument::Integer(i64::from(rank.level) + 1), TextArgument::Integer(i64::from(last_level))]);
        add_group(headed(heading, line_class::DISABLED, next.description_lines(texts, line_class::DISABLED)));
    }
    lines
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/skill_tooltip.rs"]
mod tests;
