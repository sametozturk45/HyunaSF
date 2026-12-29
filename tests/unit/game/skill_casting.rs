//! Unit tests of `src/game/src/skill_casting.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::ailments::Ailment;
use hyunasf_protocol::wire::FixedCString;

fn caster() -> SkillCaster {
    SkillCaster {
        support_seconds_bonus: 0,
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
        critical_percent: 0,
        penetrate_percent: 0,
        magic_attack_bonus_percent: 0,
        magic_attack_grade_bonus: 0,
        magic_resist_reduction_percent: 0,
        is_camouflaged: false,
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
    SkillVictim { defender: DefenderProfile::new(10, defense_grade), is_main_target, distance_units: 0 }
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
    let melee = AttackerProfile::player(30, 40, 30, 20, 20, crate::job::CharacterJob::Warrior, None);
    let mut random = fastrand::Rng::with_seed(7);
    let soft = attack_skill_hit(&skill, &caster(), Some(&Fighter::Melee(melee)), &victim(0, true), &mut random).damage;
    let armored = attack_skill_hit(&skill, &caster(), Some(&Fighter::Melee(melee)), &victim(50, true), &mut random).damage;
    assert!(soft >= 100, "k * 100 alone is 1000, the plain hit comes on top: {soft}");
    assert!(armored < soft, "defense is subtracted for melee skills");
}

#[test]
fn the_ones_around_the_main_target_take_a_share() {
    let skill = damage_skill();
    let melee = AttackerProfile::player(30, 40, 30, 20, 20, crate::job::CharacterJob::Warrior, None);
    let main = attack_skill_hit(&skill, &caster(), Some(&Fighter::Melee(melee)), &victim(0, true), &mut fastrand::Rng::with_seed(3)).damage;
    let around = attack_skill_hit(&skill, &caster(), Some(&Fighter::Melee(melee)), &victim(0, false), &mut fastrand::Rng::with_seed(3)).damage;
    assert!(around < main && around > 0);
}

#[test]
fn a_formula_that_gives_no_damage_still_chips() {
    let skill = SkillTable { point_poly: FixedCString::from_text("0"), ..damage_skill() };
    let damage = attack_skill_hit(&skill, &caster(), None, &victim(0, true), &mut fastrand::Rng::with_seed(5)).damage;
    assert!((1..=5).contains(&damage));
}

#[test]
fn the_dagger_skills_hit_harder_with_a_dagger() {
    let dagger = Some(WeaponNumbers { sub_type: WEAPON_DAGGER, physical: (1, 1), magical: (1, 1), refine_bonus: 0 });
    assert_eq!(damage_adjustment(SKILL_AMSEOP, dagger, false), 1.5);
    assert_eq!(damage_adjustment(SKILL_AMSEOP, None, false), 1.0);
    assert_eq!(damage_adjustment(SKILL_GONGDAB, dagger, false), 1.0);
}

#[test]
fn only_the_ambush_hits_harder_out_of_the_camouflage() {
    let dagger = Some(WeaponNumbers { sub_type: WEAPON_DAGGER, physical: (1, 1), magical: (1, 1), refine_bonus: 0 });
    assert_eq!(damage_adjustment(SKILL_AMSEOP, dagger, true), 2.0);
    assert_eq!(damage_adjustment(SKILL_AMSEOP, None, true), 1.5);
    assert_eq!(damage_adjustment(SKILL_GUNGSIN, dagger, true), 1.35);
    // The hit itself takes it from the caster.
    let ambush = SkillTable { vnum: SKILL_AMSEOP, point_poly: FixedCString::from_text("-1000"), ..damage_skill() };
    let damage = |is_camouflaged| attack_skill_hit(&ambush, &SkillCaster { is_camouflaged, ..caster() }, None, &victim(0, true), &mut fastrand::Rng::with_seed(3)).damage;
    assert_eq!(damage(true), damage(false) * 3 / 2);
}

#[test]
fn a_curse_is_an_attack_when_it_is_cast_and_an_attack_skill_when_it_hits() {
    let skill = |flag, skill_attr_type| SkillTable { flag, skill_attr_type, ..SkillTable::default() };
    assert!(casting_is_an_attack(&skill(0, ATTRIBUTE_MAGIC)));
    assert!(!casting_is_an_attack(&skill(FLAG_SELF_ONLY, ATTRIBUTE_NORMAL)), "a buff");
    assert!(!casting_is_an_attack(&skill(FLAG_ATTACK, ATTRIBUTE_MELEE)));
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

/// A skill of this kind whose formula is always a thousand points of damage.
fn thousand(skill_attr_type: u8, flag: u32) -> SkillTable {
    SkillTable { point_poly: FixedCString::from_text("-1000"), skill_attr_type, flag: FLAG_ATTACK | flag, ..damage_skill() }
}

fn damage_of(skill: &SkillTable, caster: &SkillCaster, defender: DefenderProfile) -> i32 {
    attack_skill_hit(skill, caster, None, &SkillVictim { defender, is_main_target: true, distance_units: 0 }, &mut fastrand::Rng::with_seed(1)).damage
}

#[test]
fn the_defense_comes_off_a_melee_skill_once() {
    let skill = SkillTable { point_poly: FixedCString::from_text("-atk"), ..damage_skill() };
    let melee = AttackerProfile::player(30, 40, 30, 20, 20, crate::job::CharacterJob::Warrior, None);
    let target = victim(50, true);
    let mut random = fastrand::Rng::with_seed(1);
    let attack = combat::undefended_melee_damage(&melee, &target.defender, &mut random);
    assert!(attack > 100, "{attack}");
    assert_eq!(attack_skill_hit(&skill, &caster(), Some(&Fighter::Melee(melee)), &target, &mut random).damage, attack - 50);
}

#[test]
fn each_kind_of_skill_meets_its_own_resistance() {
    let resisting = DefenderProfile {
        weapon_resists: combat::WeaponResists { sword: 25, bow: 40, ..combat::WeaponResists::default() },
        magic_resist_percent: 30,
        defense_bonus_percent: 50,
        ..DefenderProfile::new(10, 100)
    };
    assert_eq!(damage_of(&thousand(ATTRIBUTE_MELEE, 0), &caster(), resisting), 650, "1000 * 75 / 100 - 100: the bare defense");
    assert_eq!(damage_of(&thousand(ATTRIBUTE_RANGE, 0), &caster(), resisting), 600, "arrows: the defense is not asked");
    assert_eq!(damage_of(&thousand(ATTRIBUTE_MAGIC, 0), &caster(), resisting), 700);
    let breaking = SkillCaster { magic_resist_reduction_percent: 10, ..caster() };
    assert_eq!(damage_of(&thousand(ATTRIBUTE_MAGIC, 0), &breaking, resisting), 800);
    let overwhelming = SkillCaster { magic_resist_reduction_percent: 50, ..caster() };
    assert_eq!(damage_of(&thousand(ATTRIBUTE_MAGIC, 0), &overwhelming, resisting), 1_000, "less than no resistance does not help");
    let learned = SkillCaster { magic_attack_bonus_percent: 20, ..caster() };
    assert_eq!(damage_of(&thousand(ATTRIBUTE_MAGIC, 0), &learned, resisting), 840);
    assert_eq!(damage_of(&thousand(ATTRIBUTE_RANGE, 0), &learned, resisting), 600, "the magic bonus is for magic only");
}

#[test]
fn a_bonus_of_the_magic_attack_raises_magic_hits_more_than_in_proportion() {
    let with_bonus = |bonus: i32| damage_of(&thousand(ATTRIBUTE_MAGIC, 0), &SkillCaster { magic_attack_grade_bonus: bonus, ..caster() }, DefenderProfile::new(10, 0));
    // 1000 * bonus / 100 / 100 * (bonus / 10 - 2.5), rounded.
    assert_eq!([0, 25, 100, 200].map(with_bonus), [1_000, 1_000, 1_075, 1_350]);
    let melee = SkillCaster { magic_attack_grade_bonus: 200, ..caster() };
    assert_eq!(damage_of(&thousand(ATTRIBUTE_MELEE, 0), &melee, DefenderProfile::new(10, 0)), 1_000);
}

#[test]
fn two_wolfman_skills_strike_with_twice_their_force_one_time_in_five() {
    let mut random = fastrand::Rng::with_seed(1);
    let mut forceful = |vnum: u32| {
        let skill = SkillTable { vnum, ..thousand(ATTRIBUTE_MELEE, 0) };
        let hits: Vec<_> = (0..1_000).map(|_| attack_skill_hit(&skill, &caster(), None, &victim(0, true), &mut random)).collect();
        assert!(hits.iter().all(|hit| hit.damage == if hit.is_forceful { 2_000 } else { 1_000 } && !hit.is_critical()));
        hits.iter().filter(|hit| hit.is_forceful).count()
    };
    assert!([SKILL_CHAYEOL, SKILL_GONGDAB].into_iter().all(|vnum| (150..250).contains(&forceful(vnum))));
    assert_eq!(forceful(5), 0);
}

#[test]
fn the_elements_of_a_skill_meet_the_resistances_of_a_monster() {
    let mut monster = DefenderProfile::monster(10, 0, 0);
    monster.element_resists.0[combat::ELEMENT_FIRE] = 40;
    assert_eq!(damage_of(&thousand(ATTRIBUTE_MAGIC, FLAG_FIRE), &caster(), monster), 600);
    assert_eq!(damage_of(&thousand(ATTRIBUTE_MAGIC, FLAG_WIND), &caster(), monster), 1_000);
}

#[test]
fn skills_are_critical_and_penetrate_after_the_defense() {
    // 390 percent on the items are 100 percent in a skill.
    let lucky = SkillCaster { critical_percent: 390, penetrate_percent: 390, ..caster() };
    let target = SkillVictim { defender: DefenderProfile::new(10, 100), is_main_target: true, distance_units: 0 };
    let mut random = fastrand::Rng::with_seed(1);
    let hit = attack_skill_hit(&thousand(ATTRIBUTE_MELEE, 0), &lucky, None, &target, &mut random);
    assert_eq!((hit.damage, hit.is_critical(), hit.is_penetrating()), (1_450, true, true), "(1000 - 100) * 150 / 100 + 100");
    let typeless = attack_skill_hit(&thousand(0, 0), &lucky, None, &target, &mut random);
    assert_eq!(typeless, HitOutcome::plain(1_000), "a skill of no damage type is never critical");
}

#[test]
fn a_skill_gives_the_ailment_of_its_flag_by_its_second_formulas() {
    let given = |flag: u32, chance: &str, duration: &str| {
        let skill = SkillTable { point_poly2: FixedCString::from_text(chance), duration_poly2: FixedCString::from_text(duration), ..thousand(ATTRIBUTE_MELEE, flag) };
        attack_skill_hit(&skill, &caster(), None, &victim(0, true), &mut fastrand::Rng::with_seed(1)).ailments
    };
    // The caster's `k` is 10 and its intelligence 20.
    assert_eq!(given(0, "1000", "5"), []);
    assert_eq!(given(FLAG_STUN, "100 * k", "2"), [Ailment::Stun { seconds: 2 }]);
    assert_eq!(given(FLAG_SLOW, "100 * k", "10 + k"), [Ailment::Slow { seconds: 20 }]);
    assert_eq!(given(FLAG_POISON, "10 * k", ""), [Ailment::Poison]);
    assert_eq!(given(FLAG_BLEEDING, "10 * k", ""), [Ailment::Bleeding]);
    assert_eq!(given(FLAG_FIRE_CONTINUED, "lv + 5 * iq * k", "iq * 0.5 * k"), [Ailment::Fire { damage: 1_030 }]);
    assert_eq!(given(FLAG_STUN | FLAG_POISON, "1000", "3"), [Ailment::Stun { seconds: 3 }], "only the first of its flags");
}

/// An archer whose arrows always do 239 to a victim without dexterity (see the tests of `combat`).
fn archer() -> Archer {
    let bow = combat::WeaponStats { minimum_damage: 100, maximum_damage: 100, refine_bonus: 0 };
    let attacker = AttackerProfile { arrow_damage: 10, attack_grade: 93, ..AttackerProfile::player(20, 20, 40, 20, 5, crate::job::CharacterJob::Assassin, Some(bow)) };
    Archer { attacker, shoots_from_quiver: false, reach_bonus_meters: 0 }
}

#[test]
fn an_arrow_skill_builds_on_the_shot_and_meets_the_bow_resistance_but_not_the_defense() {
    let skill = SkillTable { point_poly: FixedCString::from_text("-(2 * atk)"), skill_attr_type: ATTRIBUTE_RANGE, flag: FLAG_ATTACK | FLAG_USE_ARROW_DAMAGE, ..damage_skill() };
    let mut defender = DefenderProfile::new(0, 100);
    let hit = |fighter: Option<Fighter>, defender, distance_units| attack_skill_hit(&skill, &caster(), fighter.as_ref(), &SkillVictim { defender, is_main_target: true, distance_units }, &mut fastrand::Rng::with_seed(1)).damage;
    let shooting = Some(Fighter::Archer(archer()));
    assert_eq!(hit(shooting, defender, 0), 478);
    assert_eq!(hit(shooting, defender, 1_000), 358, "75 percent of 239 is 179");
    defender.weapon_resists.bow = 50;
    assert_eq!(hit(shooting, defender, 0), 239);
    let without_a_bow = Some(Fighter::Melee(archer().attacker));
    assert!((0..=2).contains(&hit(without_a_bow, defender, 0)), "only the chip");
}

#[test]
fn a_bow_does_not_strike_up_close_for_a_melee_skill() {
    let skill = SkillTable { point_poly: FixedCString::from_text("-atk"), ..damage_skill() };
    let hit = attack_skill_hit(&skill, &caster(), Some(&Fighter::Archer(archer())), &victim(0, true), &mut fastrand::Rng::with_seed(1));
    assert!((1..=5).contains(&hit.damage));
}

#[test]
fn the_flying_arrow_skills_hit_only_by_a_shot() {
    let only_by_shot: Vec<u32> = (0..256).filter(|vnum| hits_only_by_shot(*vnum)).collect();
    assert_eq!(only_by_shot, [46, 47, 48, 50, 140]);
}

#[test]
fn the_buffer_of_a_party_makes_support_skills_last_longer() {
    let buffer = SkillCaster { support_seconds_bonus: 27, ..caster() };
    let effects = support_effects(&buff_skill(), &buffer, &mut fastrand::Rng::with_seed(1));
    assert!(matches!(effects[..], [SkillEffect::Timed { duration_seconds: 187, .. }]));
    let heal = SkillTable { duration_poly: FixedCString::from_text("0"), ..buff_skill() };
    assert!(matches!(support_effects(&heal, &buffer, &mut fastrand::Rng::with_seed(1))[..], [SkillEffect::Immediate { .. }]), "what works at once stays so");
}
