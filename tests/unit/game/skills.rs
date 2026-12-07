//! Unit tests of `src/game/src/skills.rs`; compiled into that module as its `tests` child.

use super::*;
use std::collections::HashMap;

fn table() -> HashMap<u32, SkillTable> {
    let skill = |vnum: u32, kind: u8, level_limit: u8| SkillTable { vnum, kind, max_level: 20, level_limit, ..SkillTable::default() };
    let mut chained = skill(2, 1, 5);
    (chained.pre_skill_vnum, chained.pre_skill_level) = (1, 3);
    let no_points = SkillTable { flag: FLAG_DISABLE_BY_POINT_UP, ..skill(3, 1, 1) };
    [(1, skill(1, 1, 5)), (2, chained), (3, no_points), (31, skill(31, 2, 5)), (121, skill(121, 0, 1))].into()
}

fn warrior(level: u8) -> Learner {
    Learner { job: CharacterJob::Warrior, skill_group: 1, level, skill_points: 5, sub_skill_points: 5 }
}

fn levels() -> Vec<PlayerSkill> {
    vec![PlayerSkill::default(); 255]
}

#[test]
fn a_group_has_six_skills_and_support_skills_are_open_to_all() {
    assert_eq!(group_skills(CharacterJob::Warrior, 1), &[1, 2, 3, 4, 5, 6]);
    assert_eq!(group_skills(CharacterJob::Assassin, 2), &[46, 47, 48, 49, 50, 51]);
    assert!(group_skills(CharacterJob::Shaman, 0).iter().all(|vnum| *vnum == 0));
    assert!(can_use_skill(CharacterJob::Warrior, 1, 3));
    assert!(!can_use_skill(CharacterJob::Warrior, 1, 16), "the other group");
    assert!(!can_use_skill(CharacterJob::Warrior, 0, 3), "no group yet");
    assert!(can_use_skill(CharacterJob::Warrior, 0, 121), "support skills");
    assert!(!can_use_skill(CharacterJob::Warrior, 1, 0));
}

#[test]
fn a_point_raises_a_skill_and_the_rules_hold_back_what_the_original_holds_back() {
    let mut random = fastrand::Rng::with_seed(1);
    let mut skills = levels();
    let table = table();
    assert_eq!(level_up_by_point(&mut skills, &table, &warrior(10), 1, &mut random), Ok(SkillUp { pool: SkillPointPool::Skill, new_level: 1 }));
    assert_eq!(skills[1].level, 1);
    assert_eq!(level_up_by_point(&mut skills, &table, &warrior(4), 1, &mut random), Err(SkillUpRefusal::LevelTooLow));
    assert_eq!(level_up_by_point(&mut skills, &table, &warrior(10), 99, &mut random), Err(SkillUpRefusal::NoSuchSkill));
    assert_eq!(level_up_by_point(&mut skills, &table, &warrior(10), 31, &mut random), Err(SkillUpRefusal::NotLearnable), "an assassin skill");
    assert_eq!(level_up_by_point(&mut skills, &table, &warrior(10), 3, &mut random), Err(SkillUpRefusal::NotByPoints), "its flag forbids points");
    assert_eq!(level_up_by_point(&mut skills, &table, &Learner { skill_points: 0, ..warrior(10) }, 1, &mut random), Err(SkillUpRefusal::NoSkillPoint));
    assert_eq!(level_up_by_point(&mut skills, &table, &Learner { skill_group: 0, ..warrior(10) }, 1, &mut random), Err(SkillUpRefusal::NotLearnable), "no group");
    // The second skill needs the first at level 3.
    assert_eq!(level_up_by_point(&mut skills, &table, &warrior(10), 2, &mut random), Err(SkillUpRefusal::PreSkillMissing));
    skills[1].level = 3;
    assert_eq!(level_up_by_point(&mut skills, &table, &warrior(10), 2, &mut random).map(|up| up.new_level), Ok(1));
}

#[test]
fn support_skills_use_the_sub_skill_points_and_stop_at_their_maximum() {
    let mut random = fastrand::Rng::with_seed(2);
    let mut skills = levels();
    let table = table();
    let up = level_up_by_point(&mut skills, &table, &warrior(10), 121, &mut random).unwrap();
    assert_eq!(up.pool, SkillPointPool::SubSkill);
    skills[121].level = 20;
    assert_eq!(level_up_by_point(&mut skills, &table, &warrior(10), 121, &mut random), Err(SkillUpRefusal::NotLearnable));
}

#[test]
fn a_class_skill_may_jump_to_the_master_level_from_level_fifteen_and_then_points_stop() {
    let table = table();
    let mut jumps = 0;
    for seed in 0..200 {
        let mut skills = levels();
        skills[1].level = 14;
        let up = level_up_by_point(&mut skills, &table, &warrior(10), 1, &mut fastrand::Rng::with_seed(seed)).unwrap();
        if up.new_level == 20 {
            jumps += 1;
            assert_eq!(skills[1].master_type, MASTER_TYPE_MASTER);
        }
    }
    // At 15 the chance is one in six.
    assert!((15..=60).contains(&jumps), "{jumps} jumps in 200 tries");
    let mut master = levels();
    set_skill_level(&mut master[1], 20);
    assert_eq!(level_up_by_point(&mut master, &table, &warrior(10), 1, &mut fastrand::Rng::with_seed(3)), Err(SkillUpRefusal::NotByPoints));
}

#[test]
fn master_types_follow_the_levels() {
    let mut skill = PlayerSkill::default();
    for (level, master_type) in [(1, MASTER_TYPE_NORMAL), (19, MASTER_TYPE_NORMAL), (20, MASTER_TYPE_MASTER), (30, MASTER_TYPE_GRAND_MASTER), (40, MASTER_TYPE_PERFECT_MASTER), (55, MASTER_TYPE_PERFECT_MASTER)] {
        set_skill_level(&mut skill, level);
        assert_eq!(skill.master_type, master_type, "level {level}");
    }
    assert_eq!(skill.level, SKILL_MAX_LEVEL);
}
