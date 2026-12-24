//! Unit tests of `src/client/app/src/game/skill_tooltip.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::code_page::CodePage;
use hyunasf_assets::formats::skill_catalog::SkillKind;
use hyunasf_client::events::SkillRank;

use super::*;

/// The texts of the tooltip, in English.
const TEXTS: &str = "SKILL_GRADE_NAME_MASTER\t%s Master\nSKILL_GRADE_NAME_PERFECT_MASTER\t%s Perfect Master\nTOOLTIP_SKILL_LEVEL\tLevel: %d\nTOOLTIP_SKILL_LEVEL_MASTER\tLevel: %d (Master)\nTOOLTIP_SKILL_LEVEL_WITH_MAX\tLevel: %d (Max. %d)\nTOOLTIP_NEXT_SKILL_LEVEL_1\tNext level: %d (Max. %d)\nTOOLTIP_SKILL_DURATION\tLasts: %d s\nTOOLTIP_SKILL_COOL_TIME\tRests: \nTOOLTIP_NEED_HP\tNeeds HP: %d\nTOOLTIP_NEED_HP_PER_SEC\tHP/s: %d\nTOOLTIP_NEED_SP\tNeeds SP: %d\nTOOLTIP_NEED_ALL_SP\tNeeds SP: all\nTOOLTIP_NEED_SP_PER_SEC\tSP/s: %d\n";

fn texts() -> InterfaceTexts {
    let mut texts = InterfaceTexts::default();
    texts.add_file(TEXTS.as_bytes(), CodePage::Windows1254);
    texts
}

/// A skill the tables say nothing about by level.
fn plain_skill() -> SkillEntry {
    SkillEntry { vnum: 61, kind: SkillKind::Active, grade_names: ["Finger strike".into(), "Finger blow".into(), "Finger storm".into()], description: "Strikes with one finger held out.".into(), conditions: vec!["Melee".into()], grade_icon_paths: None, maximum_level: 20, cannot_level_up: false, attributes: Default::default(), weapons: Default::default(), motion_index: Some(1), motion_grade_count: 4, motion_pass_count_formula: String::new(), cost_formula: String::new(), cooldown_formula: String::new(), duration_formula: String::new(), continuation_cost_formula: String::new(), effect_lines: Vec::new(), table_target_range: 0 }
}

fn effect_line(text: &str, minimum_formula: &str, maximum_formula: &str) -> SkillEffectLine {
    SkillEffectLine { text: text.into(), minimum_formula: minimum_formula.into(), maximum_formula: maximum_formula.into() }
}

/// An attack that hits for a span over the character's attack, weakens with a chance, rests 10 seconds and costs
/// spell points.
fn attack_skill() -> SkillEntry {
    SkillEntry { cost_formula: "30+140*k".into(), cooldown_formula: "10".into(), effect_lines: vec![effect_line("Attack value %.0f-%.0f", "-(minatk + 100*k)", "-(maxatk + 100*k)"), effect_line("Chance to pierce %.1f%%", "1 + 9*k", "")], ..plain_skill() }
}

fn shown(master_type: u8, level: u8) -> ShownSkillRank {
    ShownSkillRank::of(SkillRank { master_type, level })
}

/// The lines of the tooltip as (text, class); a gap is an empty text without a class.
fn lines_of(skill: &SkillEntry, rank: ShownSkillRank, values: &SkillFormulaValues) -> Vec<(String, Option<&'static str>)> {
    skill_tooltip_lines(skill, rank, values, &texts()).into_iter().map(|line| (line.text, line.class)).collect()
}

fn texts_of_class<'lines>(lines: &'lines [(String, Option<&'static str>)], class: &str) -> Vec<&'lines str> {
    lines.iter().filter(|(_, line_class)| *line_class == Some(class)).map(|(text, _)| text.as_str()).collect()
}

const FIGHTER: SkillFormulaValues = SkillFormulaValues { level: 0, strength: 0, dexterity: 0, vitality: 0, intelligence: 0, maximum_hit_points: 0, maximum_spell_points: 0, hit_rate: 0, minimum_attack: 50, maximum_attack: 70, minimum_weapon_power: 0, maximum_weapon_power: 0, minimum_magic_weapon_power: 0, maximum_magic_weapon_power: 0, magic_attack_grade: 0, defence_grade: 0, attack_speed: 0 };

#[test]
fn a_skill_without_numbers_says_what_it_is_and_how_far_it_is_trained() {
    let lines = lines_of(&plain_skill(), shown(1, 22), &FIGHTER);
    assert_eq!(texts_of_class(&lines, line_class::TITLE), ["Finger blow"], "the name at the master grade");
    assert_eq!(texts_of_class(&lines, line_class::POSITIVE), ["Finger strike Master"], "the grade, with the first name");
    assert_eq!(texts_of_class(&lines, line_class::DESCRIPTION), ["Strikes with one finger", "held out."], "broken into short lines");
    assert_eq!((texts_of_class(&lines, line_class::CONDITION), texts_of_class(&lines, line_class::NORMAL)), (vec!["Melee"], vec!["Level: 22 (Max. 20)"]));
    // Groups are a gap apart, and there is none at the end.
    assert_eq!(lines.iter().filter(|(text, class)| text.is_empty() && class.is_none()).count(), 4);
    assert!(lines.last().is_some_and(|(text, _)| !text.is_empty()));
}

#[test]
fn a_trained_skill_shows_its_numbers_at_its_level_and_at_the_next() {
    // Level 2 has the power 0.06, level 3 has 0.08.
    let lines = lines_of(&attack_skill(), shown(0, 2), &FIGHTER);
    // The damage is written without its sign and without its fraction (cut off: 56 and 76, 58 and 78); the chance
    // keeps one place.
    assert_eq!(texts_of_class(&lines, line_class::NORMAL), ["Level: 2", "Attack value 56-76", "Chance to pierce 1.5%", "Rests: 10", "Needs SP: 38"]);
    assert_eq!(texts_of_class(&lines, line_class::DISABLED), ["Next level: 3 (Max. 20)", "Attack value 58-78", "Chance to pierce 1.7%", "Rests: 10", "Needs SP: 41"], "what is not there yet");
    assert!(texts_of_class(&lines, line_class::POSITIVE).is_empty(), "the normal grade is not named");
}

#[test]
fn an_untrained_skill_shows_the_first_level_only_as_the_next() {
    let lines = lines_of(&attack_skill(), shown(0, 0), &FIGHTER);
    assert!(texts_of_class(&lines, line_class::NORMAL).is_empty());
    assert_eq!(texts_of_class(&lines, line_class::DISABLED)[..2], ["Next level: 1 (Max. 20)", "Attack value 55-75"]);
}

#[test]
fn the_last_level_of_a_grade_has_no_next_and_the_perfect_master_no_level() {
    // The normal grade ends at 20, a master grade at its tenth level.
    let end_of_normal = lines_of(&attack_skill(), shown(0, 20), &FIGHTER);
    assert_eq!((texts_of_class(&end_of_normal, line_class::NORMAL)[0], texts_of_class(&end_of_normal, line_class::DISABLED).len()), ("Level: 20 (Master)", 0));
    let master = lines_of(&attack_skill(), shown(1, 22), &FIGHTER);
    assert_eq!((texts_of_class(&master, line_class::NORMAL)[0], texts_of_class(&master, line_class::DISABLED)[0]), ("Level: 3", "Next level: 4 (Max. 10)"), "counted inside the grade");
    let end_of_master = lines_of(&attack_skill(), shown(1, 29), &FIGHTER);
    assert_eq!((texts_of_class(&end_of_master, line_class::NORMAL)[0], texts_of_class(&end_of_master, line_class::DISABLED).len()), ("Level: 10 (Master)", 0));
    // Level 40 has the power 1.25: 50 + 125 and 70 + 125.
    let perfect = lines_of(&attack_skill(), shown(3, 40), &FIGHTER);
    assert_eq!((texts_of_class(&perfect, line_class::POSITIVE), texts_of_class(&perfect, line_class::NORMAL)[0], texts_of_class(&perfect, line_class::DISABLED).len()), (vec!["Finger strike Perfect Master"], "Attack value 175-195", 0));
}

#[test]
fn a_lasting_skill_says_how_long_and_what_it_costs_meanwhile() {
    // A skill that stays on: level 20 has the power 0.5.
    let aura = SkillEntry { duration_formula: "50+100*k".into(), cooldown_formula: String::new(), cost_formula: "20+240*k".into(), continuation_cost_formula: "2+23*k".into(), effect_lines: vec![effect_line("Attack value: +%.1f", "7 + (5*iq+13)*k", "")], ..plain_skill() };
    let lines = lines_of(&aura, shown(0, 20), &SkillFormulaValues { intelligence: 10, ..FIGHTER });
    assert_eq!(texts_of_class(&lines, line_class::NORMAL), ["Level: 20 (Master)", "Attack value: +38.5", "Lasts: 100 s", "Needs SP: 140", "SP/s: 13"]);
    // Paid with hit points, and one that takes every spell point.
    let blood = SkillEntry { attributes: SkillAttributes::USES_HIT_POINTS, ..aura.clone() };
    assert_eq!(texts_of_class(&lines_of(&blood, shown(0, 20), &FIGHTER), line_class::NORMAL)[3..], ["Needs HP: 140", "HP/s: 13"]);
    let everything = SkillEntry { cost_formula: "-1".into(), continuation_cost_formula: String::new(), ..aura };
    assert_eq!(texts_of_class(&lines_of(&everything, shown(0, 20), &FIGHTER), line_class::NORMAL).last(), Some(&"Needs SP: all"));
}
