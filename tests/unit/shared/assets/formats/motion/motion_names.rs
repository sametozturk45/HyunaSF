//! Unit tests of `src/shared/assets/src/formats/motion/motion_names.rs`; compiled into that module as its `tests` child.

use super::motion_name::*;
use super::*;

#[test]
fn numbers_match_the_client_enums() {
    assert_eq!(SKILL_END, 305);
    assert_eq!(KISS_WITH_WARRIOR + JOB_COUNT, FRENCH_KISS_WITH_WARRIOR);
    assert_eq!(FRENCH_KISS_WITH_WARRIOR + JOB_COUNT, SLAP_HIT_WITH_WARRIOR);
    assert_eq!(SLAP_HURT_WITH_WARRIOR + JOB_COUNT, DIG);
    assert_eq!(DANCE_1 + 16 + 1, CONGRATULATION);
    assert_eq!(MotionMode::from_number(17), Some(MotionMode::Claw));
    assert_eq!(MotionMode::from_number(19), None);
    assert_eq!(MotionMode::HorseBow.number(), 13);
}

#[test]
fn names_fall_into_their_categories() {
    assert_eq!(MotionCategory::of(WAIT), MotionCategory::Wait);
    assert_eq!(MotionCategory::of(RUN), MotionCategory::Move);
    assert_eq!(MotionCategory::of(COMBO_ATTACK_8), MotionCategory::Combo);
    assert_eq!(MotionCategory::of(SKILL + 3), MotionCategory::Skill);
    assert_eq!(MotionCategory::of(HORSE_SKILL_CHARGE), MotionCategory::Skill);
    assert_eq!(MotionCategory::of(SLAP_HURT_WITH_WARRIOR + 4), MotionCategory::Event);
    assert_eq!(MotionCategory::of(DANCE_6 + 1), MotionCategory::None, "between DANCE_6 and DANCE_END nothing is named");
    assert_eq!(MotionCategory::of(FISHING_CATCH), MotionCategory::Fishing);
    assert!(MotionCategory::of(SKILL).locks_input());
    assert!(!MotionCategory::of(WALK).locks_input());
}
