//! Unit tests of `src/game/src/skill_casting.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_protocol::wire::FixedCString;

fn caster() -> SkillCaster {
    SkillCaster {
        level: 30,
        strength: 40,
        dexterity: 30,
        constitution: 30,
        intelligence: 20,
        defense_grade: 10,
        max_hit_points: 1_000,
        hit_points: 1_000,
        max_spell_points: 300,
        spell_points: 300,
        casting_speed: 100,
        skill_level: 20,
        master_type: 1,
        has_skill_group: true,
        skill_damage_bonus_percent: 0,
        weapon: Some(WeaponNumbers { sub_type: 0, physical: (20, 20), magical: (10, 10), refine_bonus: 0 }),
    }
}

fn damage_skill() -> SkillTable {
    SkillTable {
        vnum: 5,
        max_level: 20,
        flag: FLAG_ATTACK | FLAG_USE_MELEE_DAMAGE,
        skill_attr_type: ATTRIBUTE_MELEE,
        point_poly: FixedCString::from_text("-(2 * atk + k * 100)"),
        sp_cost_poly: FixedCString::from_text("40 + 10 * k"),
        cooldown_poly: FixedCString::from_text("10"),
        splash_around_damage_adjust_poly: FixedCString::from_text("0.5"),
        ..SkillTable::default()
    }
}

fn victim(defense_grade: i32, is_main_target: bool) -> SkillVictim {
    SkillVictim { defender: DefenderProfile::new(10, defense_grade), is_main_target }
}

#[test]
fn skill_power_follows_the_table_and_needs_a_skill_group() {
    assert_eq!(skill_power(0, true), 0);
    assert_eq!(skill_power(20, true), 50);
    assert_eq!(skill_power(40, true), 125);
    assert_eq!(skill_power(99, true), 125, "levels above the maximum count as the maximum");
    assert_eq!(skill_power(20, false), 0);
    assert!((power_factor(&damage_skill(), 50) - 10.0).abs() < 1e-9);
}

#[test]
fn casting_speed_shortens_a_duration() {
    assert_eq!(duration_with_speed(100, 10_000), 10_000);
    assert_eq!(duration_with_speed(200, 10_000), 5_000, "twice as fast takes half the time");
    assert_eq!(duration_with_speed(50, 10_000), 15_000);
}

#[test]
fn a_cast_costs_the_formula_and_cools_down() {
    let cost = cast_cost(&damage_skill(), &caster(), &mut fastrand::Rng::with_seed(1));
    // k = 50 * 20 / 100 = 10.
    assert_eq!(cost, CastCost { amount: 140, pays_with_hit_points: false, cooldown_ms: 10_000 });
}

#[test]
fn a_skill_cannot_start_while_it_cools_down() {
    let mut usage = SkillUsage::default();
    assert!(usage.begin(5, 77, 10_000, 3, 1_000));
    assert!(!usage.begin(5, 77, 10_000, 3, 5_000), "the cooldown runs until 11 seconds");
    assert!(usage.begin(5, 77, 10_000, 3, 12_000));
    assert_eq!(usage.main_target(5), 77);
}

#[test]
fn hits_are_counted_per_use_and_per_target() {
    let mut usage = SkillUsage::default();
    assert!(!usage.accept_target_hit(5, 9), "an unused skill cannot hit");
    usage.begin(5, 9, 10_000, 2, 0);
    assert!(usage.accept_target_hit(5, 9));
    assert!(!usage.accept_target_hit(5, 9), "a normal skill hits a victim once per use");
    assert!(usage.take_hit(5, 100));
    assert!(usage.take_hit(5, 100));
    assert!(!usage.take_hit(5, 100), "only two hits were allowed");
    // A skill that hits one victim three times.
    usage.begin(SKILL_SAMYEON, 9, 0, 0, 0);
    assert!((0..3).all(|_| usage.accept_target_hit(SKILL_SAMYEON, 9)));
    assert!(!usage.accept_target_hit(SKILL_SAMYEON, 9));
    assert!(usage.take_hit(SKILL_SAMYEON, 1_000_000), "a skill without cooldown or hit limit never runs out");
}

#[test]
fn hits_after_the_cooldown_window_are_refused() {
    let mut usage = SkillUsage::default();
    usage.begin(5, 9, 1_000, -1, 0);
    assert!(usage.take_hit(5, 900));
    assert!(!usage.take_hit(5, 1_500));
}

#[test]
fn damage_follows_the_formula_and_the_defense() {
    let skill = damage_skill();
    let melee = AttackerProfile::player(30, 40, 30, 20, crate::job::CharacterJob::Warrior, None);
    let mut random = fastrand::Rng::with_seed(7);
    let soft = attack_skill_damage(&skill, &caster(), Some(&melee), &victim(0, true), &mut random);
    let armored = attack_skill_damage(&skill, &caster(), Some(&melee), &victim(50, true), &mut random);
    assert!(soft >= 100, "k * 100 alone is 1000, the plain hit comes on top: {soft}");
    assert!(armored < soft, "defense is subtracted for melee skills");
}

#[test]
fn the_ones_around_the_main_target_take_a_share() {
    let skill = damage_skill();
    let melee = AttackerProfile::player(30, 40, 30, 20, crate::job::CharacterJob::Warrior, None);
    let main = attack_skill_damage(&skill, &caster(), Some(&melee), &victim(0, true), &mut fastrand::Rng::with_seed(3));
    let around = attack_skill_damage(&skill, &caster(), Some(&melee), &victim(0, false), &mut fastrand::Rng::with_seed(3));
    assert!(around < main && around > 0);
}

#[test]
fn a_formula_that_gives_no_damage_still_chips() {
    let skill = SkillTable { point_poly: FixedCString::from_text("0"), ..damage_skill() };
    let damage = attack_skill_damage(&skill, &caster(), None, &victim(0, true), &mut fastrand::Rng::with_seed(5));
    assert!((1..=5).contains(&damage));
}

#[test]
fn the_dagger_skills_hit_harder_with_a_dagger() {
    let dagger = Some(WeaponNumbers { sub_type: WEAPON_DAGGER, physical: (1, 1), magical: (1, 1), refine_bonus: 0 });
    assert_eq!(weapon_adjustment(SKILL_AMSEOP, dagger), 1.5);
    assert_eq!(weapon_adjustment(SKILL_AMSEOP, None), 1.0);
    assert_eq!(weapon_adjustment(SKILL_GONGDAB, dagger), 1.0);
}

fn buff_skill() -> SkillTable {
    SkillTable {
        vnum: 7,
        max_level: 20,
        point_on: FixedCString::from_text("ATT_SPEED"),
        point_poly: FixedCString::from_text("20 + 2 * k"),
        duration_poly: FixedCString::from_text("60 + 10 * k"),
        affect_flag: 9,
        ..SkillTable::default()
    }
}

#[test]
fn a_buff_is_one_timed_effect_that_replaces_the_last_cast() {
    let effects = support_effects(&buff_skill(), &caster(), &mut fastrand::Rng::with_seed(1));
    // k = 10: amount 40, duration 160 seconds.
    assert_eq!(effects, [SkillEffect::Timed { apply_on: 17, amount: 40, flag: 9, duration_seconds: 160, sp_cost: 0, replaces: true }]);
}

#[test]
fn a_skill_with_two_points_clears_its_old_effects_and_adds_both() {
    let skill = SkillTable {
        point_on2: FixedCString::from_text("MOV_SPEED"),
        point_poly2: FixedCString::from_text("10"),
        duration_poly2: FixedCString::from_text("30"),
        ..buff_skill()
    };
    let effects = support_effects(&skill, &caster(), &mut fastrand::Rng::with_seed(1));
    assert_eq!(effects.len(), 3);
    assert_eq!(effects[0], SkillEffect::ClearOwn);
    assert!(matches!(effects[1], SkillEffect::Timed { apply_on: 19, amount: 10, duration_seconds: 30, replaces: false, .. }));
    assert!(matches!(effects[2], SkillEffect::Timed { apply_on: 17, replaces: false, .. }));
}

#[test]
fn a_heal_without_duration_changes_the_points_at_once() {
    let heal = SkillTable { point_on: FixedCString::from_text("HP"), point_poly: FixedCString::from_text("100 + k"), duration_poly: FixedCString::from_text("0"), ..SkillTable::default() };
    let effects = support_effects(&SkillTable { max_level: 20, ..heal }, &caster(), &mut fastrand::Rng::with_seed(1));
    assert_eq!(effects, [SkillEffect::Immediate { point: 5, amount: 110 }]);
}

#[test]
fn the_third_point_needs_a_grand_master() {
    let skill = SkillTable { point_on3: FixedCString::from_text("DODGE"), point_poly3: FixedCString::from_text("7"), duration_poly3: FixedCString::from_text("50"), ..buff_skill() };
    assert_eq!(support_effects(&skill, &caster(), &mut fastrand::Rng::with_seed(1)).len(), 1);
    let grand_master = SkillCaster { master_type: MASTER_TYPE_GRAND_MASTER, ..caster() };
    assert_eq!(support_effects(&skill, &grand_master, &mut fastrand::Rng::with_seed(1)).len(), 2);
}
