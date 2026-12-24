//! What the client knows about skills by itself: names, description, kind, icons and how far a skill can be
//! raised. Read from two tab separated tables of the locale folder, as the original client does
//! (`CPythonSkill::RegisterSkillDesc` and `RegisterSkillTable`):
//!
//! * `locale/<language>/skilldesc.txt`: one skill per line; the columns used here are the vnum, the job word, the
//!   three names (one per grade), the description, up to four condition lines, the attribute words and the icon's
//!   name.
//!   For using a skill the attribute words (what kind of skill it is), the weapon words (what has to be in the
//!   hand) and the motion number are read too.
//!   For a skill's tooltip the effect lines are read: up to four texts, each with the formulas of the one or two
//!   numbers it shows.
//! * `locale/<language>/skilltable.txt`: the server's skill table; the highest level, the formulas of the cost,
//!   the duration and the cool down and the target range are taken from it. Its formula of the skill's effect
//!   takes the place of the first effect line's formulas, so that the tooltip shows what the server does.
//!
//! What the tables say beyond that (the target count, the level a character
//! needs) is not read yet.

use std::collections::HashMap;

use anyhow::{Context, Result};

use super::code_page::CodePage;
use super::motion::motion_names::motion_name::SKILL_GRADE_GAP;
use crate::client_pack::PackCollection;

/// Columns of `skilldesc.txt` (`DESC_TOKEN_TYPE_*`).
const DESCRIPTION_VNUM_COLUMN: usize = 0;
const DESCRIPTION_JOB_COLUMN: usize = 1;
const DESCRIPTION_FIRST_NAME_COLUMN: usize = 2;
const DESCRIPTION_TEXT_COLUMN: usize = 5;
const DESCRIPTION_FIRST_CONDITION_COLUMN: usize = 6;
const DESCRIPTION_CONDITION_COUNT: usize = 4;
const DESCRIPTION_ATTRIBUTE_COLUMN: usize = 10;
const DESCRIPTION_WEAPON_COLUMN: usize = 11;
const DESCRIPTION_ICON_NAME_COLUMN: usize = 12;
const DESCRIPTION_MOTION_INDEX_COLUMN: usize = 13;
const DESCRIPTION_MOTION_GRADE_COUNT_COLUMN: usize = 14;
const DESCRIPTION_MOTION_PASS_COUNT_COLUMN: usize = 16;
/// The effect lines: for each one its text, then the formulas of the first and the second number in the text
/// (`DESC_TOKEN_TYPE_AFFECT_DESCRIPTION_1` and on, with the fourth line: `ENABLE_4TH_AFF_SKILL_DESC`).
const DESCRIPTION_FIRST_EFFECT_COLUMN: usize = 17;
const DESCRIPTION_EFFECT_COUNT: usize = 4;
const DESCRIPTION_COLUMNS_PER_EFFECT: usize = 3;
/// Columns of `skilltable.txt` (`TABLE_TOKEN_TYPE_*`) and how many a line has to have to count.
const TABLE_VNUM_COLUMN: usize = 0;
const TABLE_MAXIMUM_LEVEL_COLUMN: usize = 4;
const TABLE_EFFECT_FORMULA_COLUMN: usize = 7;
const TABLE_COST_FORMULA_COLUMN: usize = 8;
const TABLE_DURATION_FORMULA_COLUMN: usize = 9;
const TABLE_CONTINUATION_COST_FORMULA_COLUMN: usize = 10;
const TABLE_COOLDOWN_FORMULA_COLUMN: usize = 11;
const TABLE_TARGET_RANGE_COLUMN: usize = 25;
const TABLE_COLUMN_COUNT: usize = 27;

/// How many grades a skill has a name and an icon for: normal, master, grand master (`SKILL_GRADE_COUNT`). The
/// fourth grade, perfect master, is shown with the third one's.
pub const SKILL_GRADE_COUNT: usize = 3;
/// The highest level of a skill the tables say nothing else about.
const DEFAULT_MAXIMUM_LEVEL: u8 = 20;
/// The skill table's highest level counts only above this (1 is how the table writes "nothing said").
const UNSET_TABLE_MAXIMUM_LEVEL: u8 = 1;
/// The riding skill: a support skill by its job word, with one icon per grade like an active skill.
const RIDING_SKILL_VNUM: u32 = 130;
/// Separates the words of the attribute and the weapon column.
const WORD_SEPARATOR: char = '|';
/// How near the target of a melee or charge skill has to be, in centimetres, whatever the skill table says
/// (`MELEE_SKILL_TARGET_RANGE`).
const MELEE_SKILL_TARGET_RANGE: u32 = 170;
/// Grades with a motion of their own (`SKILL_EFFECT_COUNT`); a line that names more is not trusted.
const MOTION_GRADE_LIMIT: u8 = 4;
/// Skills whose first effect line keeps the formulas of the description file: the skill table's formula says
/// something else than the line shows (`USE_SKILL_PROTO = false`: one sura skill and the guild skills).
const SKILLS_KEEPING_THEIR_EFFECT_FORMULAS: [u32; 8] = [34, 151, 152, 153, 154, 155, 156, 157];
/// The skill whose table formula is the damage of one of its hits, and how many hits the tooltip shows it for.
const THREE_HIT_SKILL_VNUM: u32 = 1;
const THREE_HIT_FORMULA_SUFFIX: &str = "* 3";
/// What the skill table's effect formula calls a value that lies between two ends, and what it is called at the
/// lower and at the upper end (`OVERWRITE_SKILLPROTO_POLY`). The order matters: each is replaced in the result of
/// the one before.
const SPAN_WORDS_OF_EFFECT_FORMULA: [(&str, &str, &str); 3] = [("number", "min", "max"), ("atk", "minatk", "maxatk"), ("mwep", "minmwep", "maxmwep")];
/// Where the skill icons are; the job's folder and the icon's name follow.
const ICON_DIRECTORY: &str = "d:/ymir work/ui/skill/";
const ICON_EXTENSION: &str = ".sub";

/// `CPythonSkill::ESkillType`, as far as skills of these kinds are in the tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SkillKind {
    /// A skill of a job (or a passive one): used in a fight, three grades with a look each.
    Active,
    Support,
    Guild,
    Horse,
}

/// What kind of skill a skill is: the attribute words of `skilldesc.txt` (`SKILL_ATTRIBUTE_*`), as a set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SkillAttributes(u32);

impl SkillAttributes {
    /// Somebody has to be selected to use it on.
    pub const NEEDS_TARGET: Self = Self(1 << 0);
    /// Stays on until it is used again.
    pub const TOGGLE: Self = Self(1 << 1);
    /// Only with one of the skill's weapons in the hand.
    pub const WEAPON_LIMITATION: Self = Self(1 << 2);
    /// The character has to stand next to the target.
    pub const MELEE_ATTACK: Self = Self(1 << 3);
    /// Paid with hit points.
    pub const USES_HIT_POINTS: Self = Self(1 << 4);
    /// The character turns to what the pointer is on.
    pub const CAN_CHANGE_DIRECTION: Self = Self(1 << 5);
    /// Used where the character stands, without walking up to anybody.
    pub const STANDING_SKILL: Self = Self(1 << 6);
    /// Only for the character's own side.
    pub const ONLY_FOR_ALLIANCE: Self = Self(1 << 7);
    /// Lands on the character itself when nobody else fits.
    pub const CAN_USE_FOR_ME: Self = Self(1 << 8);
    pub const NEEDS_CORPSE: Self = Self(1 << 9);
    pub const FAN_RANGE: Self = Self(1 << 10);
    /// Can start with too few spell points (as long as there are any).
    pub const CAN_USE_IF_NOT_ENOUGH: Self = Self(1 << 11);
    pub const NEEDS_EMPTY_BOTTLE: Self = Self(1 << 12);
    pub const NEEDS_POISON_BOTTLE: Self = Self(1 << 13);
    pub const ATTACK_SKILL: Self = Self(1 << 14);
    pub const TIME_INCREASE_SKILL: Self = Self(1 << 15);
    pub const CHARGE_ATTACK: Self = Self(1 << 16);
    /// Works by itself; it is never used.
    pub const PASSIVE: Self = Self(1 << 17);
    /// No skill point can be spent on it (it grows another way).
    pub const CANNOT_LEVEL_UP: Self = Self(1 << 18);
    pub const ONLY_FOR_GUILD_WAR: Self = Self(1 << 19);
    /// The character keeps moving while the skill plays.
    pub const MOVING_SKILL: Self = Self(1 << 20);
    pub const HORSE_SKILL: Self = Self(1 << 21);
    pub const CIRCLE_RANGE: Self = Self(1 << 22);
    /// Looks for a target by itself.
    pub const SEARCHES_TARGET: Self = Self(1 << 23);
    pub const IGNORES_BLOCK: Self = Self(1 << 24);

    /// The attribute a word of the table stands for (`m_SkillAttributeIndexMap`).
    fn of_word(word: &str) -> Option<Self> {
        Some(match word {
            "NEED_TARGET" => Self::NEEDS_TARGET,
            "TOGGLE" => Self::TOGGLE,
            "WEAPON_LIMITATION" => Self::WEAPON_LIMITATION,
            "MELEE_ATTACK" => Self::MELEE_ATTACK,
            "USE_HP" => Self::USES_HIT_POINTS,
            "CAN_CHANGE_DIRECTION" => Self::CAN_CHANGE_DIRECTION,
            "STANDING_SKILL" => Self::STANDING_SKILL,
            "ONLY_FOR_ALLIANCE" => Self::ONLY_FOR_ALLIANCE,
            "CAN_USE_FOR_ME" => Self::CAN_USE_FOR_ME,
            "NEED_CORPSE" => Self::NEEDS_CORPSE,
            "FAN_RANGE" => Self::FAN_RANGE,
            "CAN_USE_IF_NOT_ENOUGH" => Self::CAN_USE_IF_NOT_ENOUGH,
            "NEED_EMPTY_BOTTLE" => Self::NEEDS_EMPTY_BOTTLE,
            "NEED_POISON_BOTTLE" => Self::NEEDS_POISON_BOTTLE,
            "ATTACK_SKILL" => Self::ATTACK_SKILL,
            "TIME_INCREASE_SKILL" => Self::TIME_INCREASE_SKILL,
            "CHARGE_ATTACK" => Self::CHARGE_ATTACK,
            "PASSIVE" => Self::PASSIVE,
            "CANNOT_LEVEL_UP" => Self::CANNOT_LEVEL_UP,
            "ONLY_FOR_GUILD_WAR" => Self::ONLY_FOR_GUILD_WAR,
            "MOVING_SKILL" => Self::MOVING_SKILL,
            "HORSE_SKILL" => Self::HORSE_SKILL,
            "CIRCLE_RANGE" => Self::CIRCLE_RANGE,
            "SEARCH_TARGET" => Self::SEARCHES_TARGET,
            "IGNORE_BLOCK" => Self::IGNORES_BLOCK,
            _ => return None,
        })
    }

    /// The attributes a column of words separated by `|` names; unknown words are left out.
    pub fn of_words(words: &str) -> Self {
        Self(words.split(WORD_SEPARATOR).filter_map(|word| Self::of_word(word.trim())).fold(0, |all, attribute| all | attribute.0))
    }

    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether every attribute of `other` is in this set.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

/// The weapons a skill with a weapon limitation can be used with: the weapon words of `skilldesc.txt`
/// (`SKILL_NEED_WEAPON_*`), as a set of weapon sub types of the item table plus the empty hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SkillWeapons(u32);

impl SkillWeapons {
    /// The bit of the empty hand; the weapon sub types take the low bits.
    const EMPTY_HAND_BIT: u32 = 1 << 31;

    /// The weapon sub type a word of the table stands for (`m_SkillNeedWeaponIndexMap`; `CItemData::WEAPON_*`).
    fn bit_of_word(word: &str) -> Option<u32> {
        Some(match word {
            "SWORD" => 1 << 0,
            // The original gives the double sword the dagger's number.
            "DAGGER" | "DOUBLE_SWORD" => 1 << 1,
            "BOW" => 1 << 2,
            "TWO_HANDED" => 1 << 3,
            "BELL" => 1 << 4,
            "FAN" => 1 << 5,
            "ARROW" => 1 << 6,
            "MOUNT_SPEAR" => 1 << 7,
            "CLAW" => 1 << 8,
            "EMPTY_HAND" => Self::EMPTY_HAND_BIT,
            _ => return None,
        })
    }

    /// The weapons a column of words separated by `|` names; unknown words are left out.
    pub fn of_words(words: &str) -> Self {
        Self(words.split(WORD_SEPARATOR).filter_map(|word| Self::bit_of_word(word.trim())).fold(0, |all, bit| all | bit))
    }

    /// Whether the weapon of this sub type (`None`: the empty hand) is one of them.
    pub fn contains(self, weapon_sub_type: Option<u8>) -> bool {
        let bit = match weapon_sub_type {
            Some(sub_type) => 1u32.checked_shl(u32::from(sub_type)).filter(|bit| *bit != Self::EMPTY_HAND_BIT).unwrap_or(0),
            None => Self::EMPTY_HAND_BIT,
        };
        self.0 & bit != 0
    }
}

/// What a job word of `skilldesc.txt` means: the kind of its skills (`m_SkillTypeIndexMap`) and the folder of
/// their icons (`m_PathNameMap`; some words have none and their skills no icon).
fn job_word_meaning(job_word: &str) -> Option<(SkillKind, Option<&'static str>)> {
    Some(match job_word.to_ascii_uppercase().as_str() {
        "WARRIOR" => (SkillKind::Active, Some("warrior")),
        "ASSASSIN" => (SkillKind::Active, Some("assassin")),
        "SURA" => (SkillKind::Active, Some("sura")),
        "SHAMAN" => (SkillKind::Active, Some("shaman")),
        "WOLFMAN" => (SkillKind::Active, Some("wolfman")),
        "PASSIVE" => (SkillKind::Active, Some("passive")),
        "78SKILL" => (SkillKind::Active, Some("78skill")),
        "MOUNT_UPGRADE" | "ACTIVE" => (SkillKind::Active, None),
        "SUPPORT" => (SkillKind::Support, Some("common/support")),
        "GUILD" => (SkillKind::Guild, Some("common/guild")),
        "HORSE" => (SkillKind::Horse, Some("common/horse")),
        _ => return None,
    })
}

/// A line of a skill's tooltip that says what the skill does at a level: a text with one or two numbers in it
/// (`TAffectData`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SkillEffectLine {
    /// The text, with a `%.0f` (or `%.1f`, `%.2f`) where each number goes.
    pub text: String,
    /// Formula of the first number over the skill's power and the character's points; empty: 0.
    pub minimum_formula: String,
    /// Formula of the second number; empty: 0.
    pub maximum_formula: String,
}

/// One skill as the client describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillEntry {
    pub vnum: u32,
    pub kind: SkillKind,
    /// The skill's name at each grade; a grade without a name of its own has the first one.
    pub grade_names: [String; SKILL_GRADE_COUNT],
    pub description: String,
    /// What the skill does and needs, a short line each.
    pub conditions: Vec<String>,
    /// The icon at each grade; `None` for a skill whose job word has no icon folder or that names no icon.
    pub grade_icon_paths: Option<[String; SKILL_GRADE_COUNT]>,
    /// The highest level skill points can raise the skill to.
    pub maximum_level: u8,
    /// No skill point can be spent on it (it grows another way).
    pub cannot_level_up: bool,
    pub attributes: SkillAttributes,
    /// What has to be in the hand; counts only with [`SkillAttributes::WEAPON_LIMITATION`].
    pub weapons: SkillWeapons,
    /// The skill's motion, counted from the first skill motion; `None` for a skill that plays none.
    pub motion_index: Option<u16>,
    /// How many grades have a motion of their own (the others play the first grade's).
    pub motion_grade_count: u8,
    /// Formula of how often the repeated part of the motion is gone through (`strMotionLoopCountFormula`), over the
    /// skill's power `SkillPoint`; empty: as the motion itself says.
    pub motion_pass_count_formula: String,
    /// Formula of what one use costs (spell points, or hit points) over the skill's power `k`; empty: nothing.
    pub cost_formula: String,
    /// Formula of the seconds until the skill can be used again, over `k`; empty: at once.
    pub cooldown_formula: String,
    /// Formula of the seconds the skill's effect lasts, over `k`; empty: it does not last.
    pub duration_formula: String,
    /// Formula of what a skill that stays on costs per second, over `k`; empty: nothing.
    pub continuation_cost_formula: String,
    /// What the skill does at a level, a line each, for its tooltip.
    pub effect_lines: Vec<SkillEffectLine>,
    /// How far the target may be, in centimetres, as the skill table says; 0 for no limit.
    pub table_target_range: u32,
}

impl SkillEntry {
    /// The skill's name without regard to grade.
    pub fn name(&self) -> &str {
        &self.grade_names[0]
    }

    /// Whether the skill can be used with the weapon of this sub type in the hand (`None`: the empty hand)
    /// (`CanUseWeaponType`).
    pub fn allows_weapon(&self, weapon_sub_type: Option<u8>) -> bool {
        !self.attributes.contains(SkillAttributes::WEAPON_LIMITATION) || self.weapons.contains(weapon_sub_type)
    }

    /// The motion a character at `grade` (0 normal .. 3 perfect master) plays for the skill, counted from the
    /// first skill motion (`GetSkillMotionIndex`).
    pub fn motion_index_at(&self, grade: u8) -> Option<u16> {
        let first = self.motion_index?;
        Some(if grade < self.motion_grade_count { first + u16::from(grade) * SKILL_GRADE_GAP } else { first })
    }

    /// How far the target may be, in centimetres; 0 for no limit (`GetTargetRange`).
    pub fn target_range(&self) -> u32 {
        let is_close_combat = self.attributes.contains(SkillAttributes::MELEE_ATTACK) || self.attributes.contains(SkillAttributes::CHARGE_ATTACK);
        if is_close_combat { MELEE_SKILL_TARGET_RANGE } else { self.table_target_range }
    }
}

/// Vnum -> skill.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkillCatalog {
    skills: HashMap<u32, SkillEntry>,
}

impl SkillCatalog {
    /// Reads `skilldesc.txt`. Lines without a vnum, with an unknown job word or without the job column are left
    /// out, as the original leaves them out.
    pub fn parse(description_file: &[u8], code_page: CodePage) -> Self {
        let text = code_page.decode(description_file);
        Self { skills: text.lines().filter_map(Self::parse_description_line).map(|skill| (skill.vnum, skill)).collect() }
    }

    fn parse_description_line(line: &str) -> Option<SkillEntry> {
        let columns: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
        let column = |index: usize| columns.get(index).map_or("", |text| text.trim());
        let vnum = column(DESCRIPTION_VNUM_COLUMN).parse::<u32>().ok().filter(|vnum| *vnum != 0)?;
        let (kind, icon_folder) = job_word_meaning(column(DESCRIPTION_JOB_COLUMN))?;
        let first_name = column(DESCRIPTION_FIRST_NAME_COLUMN);
        let grade_names = std::array::from_fn(|grade| Some(column(DESCRIPTION_FIRST_NAME_COLUMN + grade)).filter(|name| !name.is_empty()).unwrap_or(first_name).to_owned());
        let conditions = (0..DESCRIPTION_CONDITION_COUNT).map(|index| column(DESCRIPTION_FIRST_CONDITION_COLUMN + index)).filter(|condition| !condition.is_empty()).map(str::to_owned).collect();
        let icon_name = Some(column(DESCRIPTION_ICON_NAME_COLUMN)).filter(|name| !name.is_empty());
        // Active skills and riding have a picture per grade (`name_01` ...), the others one for all.
        let has_grade_icons = kind == SkillKind::Active || vnum == RIDING_SKILL_VNUM;
        let grade_icon_paths = icon_folder.zip(icon_name).map(|(folder, name)| std::array::from_fn(|grade| if has_grade_icons { format!("{ICON_DIRECTORY}{folder}/{name}_{:02}{ICON_EXTENSION}", grade + 1) } else { format!("{ICON_DIRECTORY}{folder}/{name}{ICON_EXTENSION}") }));
        let attributes = SkillAttributes::of_words(column(DESCRIPTION_ATTRIBUTE_COLUMN));
        let effect_line = |index: usize| {
            let first_column = DESCRIPTION_FIRST_EFFECT_COLUMN + index * DESCRIPTION_COLUMNS_PER_EFFECT;
            SkillEffectLine { text: column(first_column).to_owned(), minimum_formula: column(first_column + 1).to_owned(), maximum_formula: column(first_column + 2).to_owned() }
        };
        let effect_lines = (0..DESCRIPTION_EFFECT_COUNT).map(effect_line).filter(|line| !line.text.is_empty()).collect();
        // A line that ends before the motion column says nothing about a motion; the original then plays motion 0.
        let motion_index = if columns.len() > DESCRIPTION_MOTION_INDEX_COLUMN { column(DESCRIPTION_MOTION_INDEX_COLUMN).parse::<u16>().ok() } else { Some(0) };
        let motion_grade_count = column(DESCRIPTION_MOTION_GRADE_COUNT_COLUMN).parse::<u8>().ok().filter(|count| *count <= MOTION_GRADE_LIMIT).unwrap_or(0);
        Some(SkillEntry {
            vnum,
            kind,
            grade_names,
            description: column(DESCRIPTION_TEXT_COLUMN).to_owned(),
            conditions,
            grade_icon_paths,
            maximum_level: DEFAULT_MAXIMUM_LEVEL,
            cannot_level_up: attributes.contains(SkillAttributes::CANNOT_LEVEL_UP),
            attributes,
            weapons: SkillWeapons::of_words(column(DESCRIPTION_WEAPON_COLUMN)),
            motion_index,
            motion_grade_count,
            motion_pass_count_formula: column(DESCRIPTION_MOTION_PASS_COUNT_COLUMN).trim().to_owned(),
            cost_formula: String::new(),
            cooldown_formula: String::new(),
            duration_formula: String::new(),
            continuation_cost_formula: String::new(),
            effect_lines,
            table_target_range: 0,
        })
    }

    /// Takes what `skilltable.txt` says about the skills already known: the highest level (1 or less says
    /// nothing), the formulas of the cost, the duration and the cool down, the target range, and the formula of
    /// the skill's effect for the first effect line. Lines of another column count are left out.
    pub fn with_skill_table(mut self, table_file: &[u8]) -> Self {
        // Only numbers and formulas are read, and those are the same in every code page.
        for line in String::from_utf8_lossy(table_file).lines() {
            let columns: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
            if columns.len() != TABLE_COLUMN_COUNT {
                continue;
            }
            let number = |index: usize| columns[index].trim().parse::<u32>().ok();
            let Some(skill) = number(TABLE_VNUM_COLUMN).and_then(|vnum| self.skills.get_mut(&vnum)) else { continue };
            if let Some(maximum_level) = number(TABLE_MAXIMUM_LEVEL_COLUMN).and_then(|level| u8::try_from(level).ok()).filter(|level| *level > UNSET_TABLE_MAXIMUM_LEVEL) {
                skill.maximum_level = maximum_level;
            }
            // An empty column leaves what was there (nothing).
            for (formula, column) in [(&mut skill.cost_formula, TABLE_COST_FORMULA_COLUMN), (&mut skill.cooldown_formula, TABLE_COOLDOWN_FORMULA_COLUMN), (&mut skill.continuation_cost_formula, TABLE_CONTINUATION_COST_FORMULA_COLUMN)] {
                if !columns[column].trim().is_empty() {
                    *formula = columns[column].trim().to_owned();
                }
            }
            // The duration is taken as it stands, empty too.
            skill.duration_formula = columns[TABLE_DURATION_FORMULA_COLUMN].trim().to_owned();
            if !SKILLS_KEEPING_THEIR_EFFECT_FORMULAS.contains(&skill.vnum)
                && let Some(first_effect_line) = skill.effect_lines.first_mut()
            {
                (first_effect_line.minimum_formula, first_effect_line.maximum_formula) = span_formulas_of(columns[TABLE_EFFECT_FORMULA_COLUMN].trim(), skill.vnum);
            }
            if let Some(target_range) = number(TABLE_TARGET_RANGE_COLUMN) {
                skill.table_target_range = target_range;
            }
        }
        self
    }

    /// Reads the tables of `language` (the locale folder: `tr`, `en`, ...) from the packs. The descriptions are
    /// needed; a missing skill table only leaves the highest levels at their default.
    pub fn from_packs(packs: &PackCollection, language: &str) -> Result<Self> {
        let description_path = format!("locale/{language}/skilldesc.txt");
        let catalog = Self::parse(&packs.read(&description_path).with_context(|| format!("'{description_path}' okunamadı"))?, CodePage::for_language_code(language));
        Ok(match packs.read(&format!("locale/{language}/skilltable.txt")) {
            Ok(table_file) => catalog.with_skill_table(&table_file),
            Err(_) => catalog,
        })
    }

    pub fn get(&self, vnum: u32) -> Option<&SkillEntry> {
        self.skills.get(&vnum)
    }

    pub fn len(&self) -> usize {
        self.skills.len()
    }

    pub fn is_empty(&self) -> bool {
        self.skills.is_empty()
    }
}

/// The formulas of the two numbers of a skill's first effect line, made from the skill table's formula of the
/// effect (`OVERWRITE_SKILLPROTO_POLY`). A formula over a value between two ends (the character's attack, a
/// random number) gives the result at the lower and at the upper end; any other formula gives one number, and
/// the second is left without a formula.
fn span_formulas_of(effect_formula: &str, vnum: u32) -> (String, String) {
    if !SPAN_WORDS_OF_EFFECT_FORMULA.iter().any(|(word, _, _)| effect_formula.contains(word)) {
        return (effect_formula.to_owned(), String::new());
    }
    let at_end = |end_word_of: fn(&(&'static str, &'static str, &'static str)) -> &'static str| {
        let formula = SPAN_WORDS_OF_EFFECT_FORMULA.iter().fold(effect_formula.to_owned(), |formula, words| formula.replace(words.0, end_word_of(words)));
        if vnum == THREE_HIT_SKILL_VNUM { formula + THREE_HIT_FORMULA_SUFFIX } else { formula }
    };
    (at_end(|words| words.1), at_end(|words| words.2))
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/skill_catalog.rs"]
mod tests;
