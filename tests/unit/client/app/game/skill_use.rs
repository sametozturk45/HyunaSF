//! Unit tests of `src/client/app/src/game/skill_use.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::skill_catalog::{SkillKind, SkillWeapons};

use super::*;

/// A skill of the sura with the cost and cool down of the finger strike; `attribute_words` and `weapon_words` as
/// `skilldesc.txt` writes them.
fn skill(attribute_words: &str, weapon_words: &str) -> SkillEntry {
    SkillEntry {
        vnum: 61,
        kind: SkillKind::Active,
        grade_names: ["Finger strike".into(), "Finger blow".into(), "Finger storm".into()],
        description: String::new(),
        conditions: Vec::new(),
        grade_icon_paths: None,
        maximum_level: 20,
        cannot_level_up: false,
        attributes: SkillAttributes::of_words(attribute_words),
        weapons: SkillWeapons::of_words(weapon_words),
        motion_index: Some(1),
        motion_grade_count: 4,
        motion_pass_count_formula: String::new(),
        cost_formula: "30+140*k".into(),
        cooldown_formula: "10".into(),
        duration_formula: String::new(),
        continuation_cost_formula: String::new(),
        effect_lines: Vec::new(),
        table_target_range: 0,
    }
}

/// A character that can use every skill: trained, healthy, rested, a sword in the hand.
const ABLE: SkillUser = SkillUser { skill_level: 2, hit_points: 500, spell_points: 200, weapon_sub_type: Some(0), casting_speed: 100, is_cooling_down: false };

fn selected(is_dead: bool, is_attackable: bool, is_player: bool, distance: f32) -> Option<SelectedActor> {
    Some(SelectedActor { vid: 7, is_oneself: false, is_dead, is_attackable, is_player, distance })
}

#[test]
fn the_power_of_a_skill_follows_its_level() {
    assert_eq!([0, 1, 2, 20, 40, 41, 200].map(skill_power), [0.0, 0.05, 0.06, 0.5, 1.25, 1.25, 0.0]);
}

#[test]
fn formulas_take_the_power_by_either_name() {
    assert_eq!(evaluate_formula("30+140*k", 0.5), 100.0);
    assert_eq!(evaluate_formula("1 + 9*SkillPoint", 0.5), 5.5);
    // Nothing written, or nothing readable, is nothing.
    assert_eq!((evaluate_formula("", 0.5), evaluate_formula("   ", 0.5)), (0.0, 0.0));
}

#[test]
fn formulas_take_the_points_of_the_character_by_the_names_of_the_tables() {
    let values = SkillFormulaValues { level: 10, strength: 20, intelligence: 30, hit_rate: 80, minimum_attack: 100, maximum_attack: 150, minimum_magic_weapon_power: 7, defence_grade: 40, ..Default::default() };
    let value_of = |formula: &str| evaluate_formula_for(formula, 0.5, Some(&values));
    // The finger strike's damage at both ends of the attack.
    assert_eq!((value_of("minatk + 2*lv + iq*2 + (2*minatk + str*4 + iq*14) * k"), value_of("maxatk + 2*lv + iq*2 + (2*maxatk + str*4 + iq*14) * k")), (530.0, 630.0));
    // The same point under its other names; the hit rate as a percentage and as a fraction.
    assert_eq!((value_of("MinATK + AtkMin + AttackPower"), value_of("STR + INT + LV"), value_of("HR"), value_of("ar"), value_of("minmwep + odef")), (300.0, 60.0, 80.0, 0.8, 47.0));
    // A name the points do not have counts as 0, and so does every point when nothing is known about the character.
    assert_eq!((value_of("horselv + 3"), evaluate_formula_for("minatk + 3*k", 0.5, None)), (3.0, 1.5));
}

#[test]
fn the_casting_speed_stretches_and_shrinks_a_cool_down() {
    assert_eq!([100, 50, 200].map(|casting_speed| cooldown_with_casting_speed(10.0, casting_speed)), [10.0, 15.0, 5.0]);
}

#[test]
fn a_skill_that_can_be_used_says_how_long_it_rests() {
    assert_eq!(check_usable(&skill("ATTACK_SKILL|NEED_TARGET", ""), &ABLE), Ok(SkillPrice { cooldown_seconds: 10.0 }));
    assert_eq!(check_usable(&skill("ATTACK_SKILL", ""), &SkillUser { casting_speed: 200, ..ABLE }), Ok(SkillPrice { cooldown_seconds: 5.0 }));
}

#[test]
fn what_stands_in_the_way_of_a_skill_is_named() {
    let refusal = |attribute_words: &str, user: SkillUser| check_usable(&skill(attribute_words, "SWORD"), &user).unwrap_err();
    assert_eq!(refusal("PASSIVE", ABLE), SkillRefusal::NotUsable);
    assert_eq!(refusal("", SkillUser { skill_level: 0, ..ABLE }), SkillRefusal::NotLearned);
    assert_eq!(refusal("WEAPON_LIMITATION", SkillUser { weapon_sub_type: Some(2), ..ABLE }), SkillRefusal::WrongWeapon);
    assert_eq!(refusal("WEAPON_LIMITATION", SkillUser { weapon_sub_type: None, ..ABLE }), SkillRefusal::WrongWeapon);
    assert_eq!(refusal("", SkillUser { is_cooling_down: true, ..ABLE }), SkillRefusal::CoolingDown);
    // Level 2 has the power 0.06: the skill costs 30 + 140 * 0.06 = 38 (cut off).
    assert_eq!(refusal("", SkillUser { spell_points: 37, ..ABLE }), SkillRefusal::NotEnoughSpellPoints);
    assert!(check_usable(&skill("", ""), &SkillUser { spell_points: 38, ..ABLE }).is_ok());
    assert_eq!(refusal("USE_HP", SkillUser { hit_points: 37, ..ABLE }), SkillRefusal::NotEnoughHitPoints);
    // The earlier obstacle is the one that is named.
    assert_eq!(refusal("", SkillUser { skill_level: 0, spell_points: 0, is_cooling_down: true, ..ABLE }), SkillRefusal::NotLearned);
}

#[test]
fn some_skills_start_with_too_few_spell_points_and_free_ones_are_broken() {
    let starts_short = skill("CAN_USE_IF_NOT_ENOUGH", "");
    assert!(check_usable(&starts_short, &SkillUser { spell_points: 1, ..ABLE }).is_ok());
    assert_eq!(check_usable(&starts_short, &SkillUser { spell_points: 0, ..ABLE }), Err(SkillRefusal::NotEnoughSpellPoints));
    // A skill without a cost is a table gone wrong, unless it is one that is switched on and off.
    let free = |attribute_words: &str| SkillEntry { cost_formula: String::new(), ..skill(attribute_words, "") };
    assert_eq!(check_usable(&free(""), &ABLE), Err(SkillRefusal::NotUsable));
    assert!(check_usable(&free("TOGGLE"), &ABLE).is_ok());
}

#[test]
fn every_refusal_the_player_hears_about_has_a_sentence() {
    assert_eq!(SkillRefusal::NotUsable.text_key(), None);
    assert_eq!((SkillRefusal::CoolingDown.text_key(), SkillRefusal::NeedsTarget.text_key()), (Some("CANNOT_SKILL_WAIT_COOLTIME"), Some("CANNOT_SKILL_NEED_TARGET")));
}

#[test]
fn a_skill_that_names_nobody_needs_nobody() {
    assert_eq!(choose_aim(&skill("ATTACK_SKILL|STANDING_SKILL", ""), selected(false, true, false, 5000.0)), Ok(SkillAim::Nobody));
    assert_eq!(choose_aim(&skill("STANDING_SKILL", ""), None), Ok(SkillAim::Nobody));
}

#[test]
fn an_attack_skill_takes_the_selected_opponent_or_walks_up_to_it() {
    // A melee skill reaches 170 centimetres.
    let melee = skill("ATTACK_SKILL|MELEE_ATTACK|NEED_TARGET", "");
    assert_eq!(choose_aim(&melee, selected(false, true, false, 169.0)), Ok(SkillAim::Actor { vid: 7 }));
    assert_eq!(choose_aim(&melee, selected(false, true, false, 170.0)), Ok(SkillAim::ActorOutOfRange { vid: 7, range: 170.0 }));
    // A skill without a range of its own is used from wherever the character stands.
    assert_eq!(choose_aim(&skill("ATTACK_SKILL|NEED_TARGET", ""), selected(false, true, false, 4000.0)), Ok(SkillAim::Actor { vid: 7 }));
    let ranged = SkillEntry { table_target_range: 1800, ..skill("ATTACK_SKILL|NEED_TARGET", "") };
    assert_eq!(choose_aim(&ranged, selected(false, true, false, 2500.0)), Ok(SkillAim::ActorOutOfRange { vid: 7, range: 1800.0 }));
}

#[test]
fn an_attack_skill_without_somebody_to_attack_is_refused() {
    let melee = skill("ATTACK_SKILL|MELEE_ATTACK|NEED_TARGET", "");
    assert_eq!(choose_aim(&melee, None), Err(SkillRefusal::NeedsTarget));
    // The dead are nobody's target, and a villager is not attacked.
    assert_eq!(choose_aim(&melee, selected(true, true, false, 100.0)), Err(SkillRefusal::NeedsTarget));
    assert_eq!(choose_aim(&melee, selected(false, false, false, 100.0)), Err(SkillRefusal::CannotAttack));
}

#[test]
fn a_blessing_goes_to_a_friend_or_comes_back_to_the_character() {
    let blessing = SkillEntry { table_target_range: 2000, ..skill("STANDING_SKILL|CAN_USE_FOR_ME|NEED_TARGET|ONLY_FOR_ALLIANCE", "") };
    assert_eq!(choose_aim(&blessing, None), Ok(SkillAim::Oneself));
    assert_eq!(choose_aim(&blessing, selected(false, false, true, 500.0)), Ok(SkillAim::Actor { vid: 7 }));
    assert_eq!(choose_aim(&blessing, selected(false, false, true, 2500.0)), Ok(SkillAim::ActorOutOfRange { vid: 7, range: 2000.0 }));
    // A monster is selected: the blessing lands on the character.
    assert_eq!(choose_aim(&blessing, selected(false, true, false, 500.0)), Ok(SkillAim::Oneself));
    let oneself = Some(SelectedActor { vid: 1, is_oneself: true, is_dead: false, is_attackable: false, is_player: true, distance: 0.0 });
    assert_eq!(choose_aim(&blessing, oneself), Ok(SkillAim::Oneself));
    // One that is for others only.
    let for_others = skill("NEED_TARGET|ONLY_FOR_ALLIANCE", "");
    assert_eq!(choose_aim(&for_others, oneself), Err(SkillRefusal::CannotUseOnSelf));
    assert_eq!(choose_aim(&for_others, selected(false, true, false, 500.0)), Err(SkillRefusal::OnlyForAlliance));
}

#[test]
fn a_skill_for_corpses_takes_the_dead_only() {
    let for_corpses = skill("NEED_TARGET|NEED_CORPSE|ATTACK_SKILL", "");
    assert_eq!(choose_aim(&for_corpses, selected(false, true, false, 100.0)), Err(SkillRefusal::NeedsCorpse));
    assert_eq!(choose_aim(&for_corpses, selected(true, true, false, 100.0)), Ok(SkillAim::Actor { vid: 7 }));
}

#[test]
fn a_used_skill_rests_until_its_cool_down_is_over() {
    let mut cooldowns = SkillCooldowns::default();
    assert!(!cooldowns.is_running(61, 100.0));
    cooldowns.start(61, 100.0, 10.0);
    assert_eq!((cooldowns.is_running(61, 109.9), cooldowns.remaining_seconds(61, 104.0), cooldowns.is_running(61, 110.0)), (true, 6.0, false));
    // Another skill is not held back, and a skill without a cool down never rests.
    assert!(!cooldowns.is_running(62, 101.0));
    cooldowns.start(61, 111.0, 0.0);
    assert!(!cooldowns.is_running(61, 111.0));
}

#[test]
fn a_resting_skill_knows_how_much_of_its_rest_is_left() {
    let mut cooldowns = SkillCooldowns::default();
    assert_eq!(cooldowns.remaining_share(61, 100.0), 0.0, "never used");
    cooldowns.start(61, 100.0, 10.0);
    assert_eq!([100.0, 102.5, 109.0, 110.0, 500.0].map(|now| cooldowns.remaining_share(61, now)), [1.0, 0.75, 0.1, 0.0, 0.0].map(|share: f64| (share * 1000.0).round() / 1000.0));
    assert_eq!(cooldowns.remaining_share(62, 101.0), 0.0);
}

#[test]
fn riders_and_walkers_have_skills_of_their_own() {
    let of_the_ground = skill("NEED_TARGET", "SWORD");
    let of_riders = skill("HORSE_SKILL", "SWORD");
    assert_eq!(check_riding(&of_the_ground, false, 0), Ok(()));
    assert_eq!(check_riding(&of_the_ground, true, 40), Err(SkillRefusal::NotWhileRiding), "however well it rides");
    assert_eq!(check_riding(&of_riders, false, 40), Err(SkillRefusal::NeedsMount));
    assert_eq!(check_riding(&of_riders, true, 19), Err(SkillRefusal::NotUsable));
    assert_eq!(check_riding(&of_riders, true, 20), Ok(()));
}

#[test]
fn a_better_archer_lets_more_arrows_go_and_the_number_fits_its_four_bits() {
    let repeated_shot = SkillEntry { motion_pass_count_formula: "2 + floor(6 * SkillPoint)".into(), ..skill("ATTACK_SKILL", "BOW") };
    // 5, 50 and 125 percent of the skill's power.
    assert_eq!([1, 20, 40].map(|level| motion_pass_count(&repeated_shot, level)), [2, 5, 9]);
    // Most skills say nothing: the motion decides.
    assert_eq!(motion_pass_count(&skill("ATTACK_SKILL", "BOW"), 40), 0);
    assert_eq!(motion_pass_count(&SkillEntry { motion_pass_count_formula: "300".into(), ..skill("", "") }, 1), 15);
}
