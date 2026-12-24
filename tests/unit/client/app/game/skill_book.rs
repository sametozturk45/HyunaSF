//! Unit tests of `src/client/app/src/game/skill_book.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::skill_catalog::SkillKind;

use super::*;

fn skill(maximum_level: u8, cannot_level_up: bool) -> SkillEntry {
    SkillEntry { vnum: 61, kind: SkillKind::Active, grade_names: ["Finger strike".into(), "Finger blow".into(), "Finger storm".into()], description: "Strikes with one finger held out.".into(), conditions: vec!["Melee".into()], grade_icon_paths: None, maximum_level, cannot_level_up, attributes: Default::default(), weapons: Default::default(), motion_index: Some(1), motion_grade_count: 4, motion_pass_count_formula: String::new(), cost_formula: String::new(), cooldown_formula: String::new(), duration_formula: String::new(), continuation_cost_formula: String::new(), effect_lines: Vec::new(), table_target_range: 0 }
}

fn shown(master_type: u8, level: u8) -> ShownSkillRank {
    ShownSkillRank::of(SkillRank { master_type, level })
}

#[test]
fn every_job_has_six_skills_per_group_in_a_row_of_vnums() {
    assert_eq!(job_skill_vnums(PlayerJob::Sura, 1), Some([61, 62, 63, 64, 65, 66]));
    assert_eq!(job_skill_vnums(PlayerJob::Shaman, 2), Some([106, 107, 108, 109, 110, 111]));
    assert_eq!((job_skill_vnums(PlayerJob::Wolfman, 1).map(|vnums| vnums[0]), job_skill_vnums(PlayerJob::Wolfman, 2)), (Some(170), None));
    assert_eq!((job_skill_vnums(PlayerJob::Warrior, 0), job_skill_vnums(PlayerJob::Warrior, 3)), (None, None));
    assert_eq!((skill_group_name_key(PlayerJob::Assassin, 2), skill_group_name_key(PlayerJob::Sura, 0)), (Some("SKILL_GROUP_ASSASSIN_2"), None));
}

#[test]
fn a_rank_is_shown_as_a_grade_and_a_level_inside_it() {
    let texts = |master_type: u8, level: u8| (shown(master_type, level).grade, shown(master_type, level).level, shown(master_type, level).level_text());
    assert_eq!(texts(0, 0), (0, 0, None), "untrained");
    assert_eq!(texts(0, 17), (0, 17, Some("17".to_owned())));
    assert_eq!(texts(1, 20), (1, 1, Some("m1".to_owned())), "the first master level");
    assert_eq!(texts(2, 34), (2, 5, Some("g5".to_owned())));
    assert_eq!(texts(3, 40), (3, 1, Some("p1".to_owned())));
    assert_eq!([0, 1, 2, 3].map(|master_type| shown(master_type, 40).grade_column()), [0, 1, 2, 2], "perfect is shown with the grand master's look");
    assert_eq!(shown(9, 40).grade, 3, "an unknown master type is the highest");
}

#[test]
fn a_point_can_be_spent_below_the_highest_level_of_the_normal_grade() {
    assert!(can_spend_point_on(&skill(20, false), shown(0, 0)) && can_spend_point_on(&skill(20, false), shown(0, 19)));
    assert!(!can_spend_point_on(&skill(20, false), shown(0, 20)), "at the highest level");
    assert!(!can_spend_point_on(&skill(40, false), shown(1, 20)), "masters learn from books");
    assert!(!can_spend_point_on(&skill(20, true), shown(0, 3)));
}

#[test]
fn skills_lie_in_the_slots_the_quick_slot_bar_names_them_by() {
    // The skills of the taken group from slot 1 on, the support skills from slot 101 on.
    assert_eq!((skill_vnum_in_slot(PlayerJob::Sura, 1, 1), skill_vnum_in_slot(PlayerJob::Sura, 1, 6), skill_vnum_in_slot(PlayerJob::Sura, 2, 2)), (Some(61), Some(66), Some(77)));
    assert_eq!((skill_vnum_in_slot(PlayerJob::Sura, 1, 101), skill_vnum_in_slot(PlayerJob::Warrior, 0, 103), skill_vnum_in_slot(PlayerJob::Shaman, 2, 110)), (Some(122), Some(121), Some(131)));
    // No such slot, a slot without a skill, and job skills before a group is taken.
    assert_eq!((skill_vnum_in_slot(PlayerJob::Sura, 1, 0), skill_vnum_in_slot(PlayerJob::Sura, 1, 7), skill_vnum_in_slot(PlayerJob::Sura, 1, 107), skill_vnum_in_slot(PlayerJob::Sura, 1, 111), skill_vnum_in_slot(PlayerJob::Sura, 0, 1)), (None, None, None, None, None));
    // And back.
    assert_eq!((skill_slot_of(PlayerJob::Sura, 1, 61), skill_slot_of(PlayerJob::Sura, 1, 66), skill_slot_of(PlayerJob::Sura, 1, 131), skill_slot_of(PlayerJob::Sura, 0, 121)), (Some(1), Some(6), Some(110), Some(103)));
    assert_eq!((skill_slot_of(PlayerJob::Sura, 1, 76), skill_slot_of(PlayerJob::Sura, 0, 61), skill_slot_of(PlayerJob::Sura, 1, 0)), (None, None, None), "another group's skill, no group, no skill");
    // The cells of the page's support grid are the same places.
    for (cell, vnum) in SUPPORT_SKILL_CELLS {
        assert_eq!(skill_slot_of(PlayerJob::Assassin, 1, vnum), Some(101 + cell as u8));
    }
}

#[test]
fn a_skill_is_switched_on_while_the_character_carries_its_condition() {
    use hyunasf_assets::formats::skill_catalog::SkillAttributes;
    let toggled = |vnum: u32| SkillEntry { vnum, attributes: SkillAttributes::TOGGLE, ..skill(20, false) };
    // The sura's enchanted blade (63) is shown by condition 19, the warrior's strong body (19) by two.
    assert!(is_skill_switched_on(&toggled(63), |affect_bit| affect_bit == 19));
    assert!(!is_skill_switched_on(&toggled(63), |affect_bit| affect_bit == 20), "another skill's condition");
    assert!(!is_skill_switched_on(&toggled(63), |_| false));
    assert!(is_skill_switched_on(&toggled(19), |affect_bit| affect_bit == 16) && is_skill_switched_on(&toggled(19), |affect_bit| affect_bit == 33));
    // A skill that lasts but is not switched on and off is never "on", whatever the character carries.
    assert!(!is_skill_switched_on(&SkillEntry { vnum: 63, ..skill(20, false) }, |_| true));
    assert!(!is_skill_switched_on(&toggled(61), |_| true), "a skill without a condition");
}
