//! Unit tests of `src/client/app/src/game/player_skill.rs`; compiled into that module as its `tests` child.

use super::*;

const HERE: Vec2 = Vec2::new(1000.0, 1000.0);

fn situation(reserved_target: Option<ReservedTarget>) -> SkillSituation {
    SkillSituation { position: HERE, reserved_target, has_other_order: false, can_act: true }
}

fn target_at(distance: f32) -> Option<ReservedTarget> {
    Some(ReservedTarget { position: HERE + Vec2::new(distance, 0.0), is_valid: true })
}

fn cast(effect_times_seconds: &[f32], allows_moving: bool) -> SkillCast {
    SkillCast { vnum: 61, duration_seconds: 1.0, effect_times_seconds: effect_times_seconds.to_vec(), allows_moving }
}

const RESERVED: ReservedSkill = ReservedSkill { vnum: 61, target_vid: 7, range: 170.0 };

#[test]
fn nothing_in_use_asks_for_nothing() {
    assert_eq!(PlayerSkill::default().advance(0.1, &situation(None)), SkillStep::default());
}

#[test]
fn a_cast_holds_the_character_and_takes_effect_at_its_moments() {
    let mut skill = PlayerSkill::default();
    skill.begin(cast(&[0.2, 0.5], false));
    assert!(skill.is_casting() && skill.holds_character());
    assert_eq!(skill.cast_vnum(), Some(61));
    let step = skill.advance(0.1, &situation(None));
    assert_eq!((step.is_casting, step.holds_character, step.effect_count), (true, true, 0));
    assert_eq!(skill.advance(0.15, &situation(None)).effect_count, 1);
    // Every moment counts once, and a long frame takes all it passes.
    assert_eq!(skill.advance(0.05, &situation(None)).effect_count, 0);
    assert_eq!(skill.advance(0.3, &situation(None)).effect_count, 1);
    // The motion is over: the character is free again.
    let last = skill.advance(0.5, &situation(None));
    assert_eq!((last.is_casting, last.holds_character, skill.is_casting()), (false, false, false));
}

#[test]
fn the_effect_of_the_last_frame_is_not_lost() {
    let mut skill = PlayerSkill::default();
    skill.begin(cast(&[0.9], false));
    let step = skill.advance(2.0, &situation(None));
    assert_eq!((step.effect_count, step.is_casting), (1, false));
    // A skill without a motion is over at once, with its effect.
    skill.begin(SkillCast { duration_seconds: 0.0, effect_times_seconds: vec![0.0], ..cast(&[], false) });
    assert_eq!(skill.advance(0.016, &situation(None)).effect_count, 1);
    assert!(!skill.is_casting());
}

#[test]
fn a_moving_skill_leaves_the_character_free() {
    let mut skill = PlayerSkill::default();
    skill.begin(cast(&[], true));
    let step = skill.advance(0.1, &situation(None));
    assert_eq!((step.is_casting, step.holds_character, skill.holds_character()), (true, false, false));
}

#[test]
fn a_reserved_skill_walks_up_to_its_target_and_is_used_when_near() {
    let mut skill = PlayerSkill::default();
    skill.reserve(RESERVED);
    let far = skill.advance(0.1, &situation(target_at(900.0)));
    assert_eq!((far.walk_to, far.ready_to_use), (Some(HERE + Vec2::new(900.0, 0.0)), None));
    // At the range itself the target is still too far (the aim says so, too).
    assert_eq!(skill.advance(0.1, &situation(target_at(170.0))).ready_to_use, None);
    let near = skill.advance(0.1, &situation(target_at(169.0)));
    assert_eq!((near.walk_to, near.ready_to_use), (None, Some(61)));
    // Beginning the skill is the end of the reservation.
    skill.begin(cast(&[], false));
    assert_eq!(skill.reserved(), None);
}

#[test]
fn a_reserved_skill_is_given_up_with_its_target_or_on_another_order() {
    let mut skill = PlayerSkill::default();
    skill.reserve(RESERVED);
    assert_eq!(skill.advance(0.1, &situation(None)), SkillStep::default());
    assert_eq!(skill.reserved(), None);
    skill.reserve(RESERVED);
    skill.advance(0.1, &situation(Some(ReservedTarget { position: HERE, is_valid: false })));
    assert_eq!(skill.reserved(), None);
    skill.reserve(RESERVED);
    assert_eq!(skill.advance(0.1, &SkillSituation { has_other_order: true, ..situation(target_at(900.0)) }).walk_to, None);
    assert_eq!(skill.reserved(), None);
    skill.reserve(RESERVED);
    skill.cancel_reserved();
    assert_eq!(skill.reserved(), None);
}

#[test]
fn the_dead_use_nothing() {
    let mut skill = PlayerSkill::default();
    skill.begin(cast(&[0.1], false));
    skill.reserve(RESERVED);
    assert_eq!(skill.advance(0.5, &SkillSituation { can_act: false, ..situation(target_at(100.0)) }), SkillStep::default());
    assert!(!skill.is_casting() && skill.reserved().is_none());
}
