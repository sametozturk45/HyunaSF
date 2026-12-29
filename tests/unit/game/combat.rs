//! Unit tests of `src/game/src/combat.rs`; compiled into that module as its `tests` child.

use super::*;

fn assassin() -> AttackerProfile {
    AttackerProfile::player(20, 20, 40, 20, 5, CharacterJob::Assassin, Some(WeaponStats { minimum_damage: 10, maximum_damage: 20, refine_bonus: 0 }))
}

/// The attack grade of the attackers here is given, so the expected numbers do not hang on the mix of a class.
const ATTACK_GRADE: i32 = 93;

fn with_weapon(weapon: WeaponStats) -> AttackerProfile {
    AttackerProfile { attack_grade: ATTACK_GRADE, ..AttackerProfile::player(20, 20, 40, 20, 5, CharacterJob::Assassin, Some(weapon)) }
}

#[test]
fn the_attack_grade_follows_the_class() {
    let grade = |job| AttackerProfile::player(20, 20, 40, 30, 5, job, None).attack_grade;
    assert_eq!(grade(CharacterJob::Warrior), 40 + (4 * 20 + 2 * 40) / 3);
    assert_eq!(grade(CharacterJob::Sura), grade(CharacterJob::Warrior));
    assert_eq!(grade(CharacterJob::Assassin), 40 + (5 * 40 + 20) / 3);
    assert_eq!(grade(CharacterJob::Shaman), 40 + (5 * 5 + 40) / 3);
    assert_eq!(grade(CharacterJob::Wolfman), 40 + (7 * 40 + 2 * 30) / 3);
    assert_eq!(AttackerProfile::monster(10, 8, 5, (1, 2), 1.0).attack_grade, 20 + 16);
}

#[test]
fn a_rider_strikes_at_least_as_hard_as_its_strength_alone() {
    let shaman = AttackerProfile::player(20, 20, 40, 20, 5, CharacterJob::Shaman, None);
    assert_eq!(shaman.riding(20).attack_grade, 40 + 40, "twice the strength beats the mix with little intelligence");
    let assassin = AttackerProfile::player(20, 20, 40, 20, 5, CharacterJob::Assassin, None);
    assert_eq!(assassin.riding(20).attack_grade, assassin.attack_grade, "a better mix stays");
}

#[test]
fn damage_grows_with_the_weapon_and_shrinks_with_defense() {
    let victim = DefenderProfile::new(10, 30);
    let strong = with_weapon(WeaponStats { minimum_damage: 100, maximum_damage: 100, refine_bonus: 0 });
    let weak = with_weapon(WeaponStats { minimum_damage: 5, maximum_damage: 5, refine_bonus: 0 });
    let mut random = fastrand::Rng::with_seed(1);
    assert!(melee_damage(&strong, &victim, &mut random) > melee_damage(&weak, &victim, &mut random));
    let armored = DefenderProfile { defense_grade: 300, ..victim };
    assert!(melee_damage(&strong, &armored, &mut random) <= 5, "a defense above the attack leaves only the minimum chip damage");
}

#[test]
fn a_weak_hit_is_a_chip_of_one_to_five_and_a_refine_bonus_adds_damage() {
    let wall = DefenderProfile::new(0, 10_000);
    let mut random = fastrand::Rng::with_seed(2);
    for _ in 0..50 {
        assert!((1..=5).contains(&melee_damage(&assassin(), &wall, &mut random)));
    }
    let victim = DefenderProfile::new(0, 0);
    let plain = with_weapon(WeaponStats { minimum_damage: 10, maximum_damage: 10, refine_bonus: 0 });
    let refined = AttackerProfile { refine_bonus: 9, ..plain };
    assert_eq!(melee_damage(&refined, &victim, &mut random), melee_damage(&plain, &victim, &mut random) + 18);
}

#[test]
fn a_monster_multiplier_scales_its_damage() {
    let victim = DefenderProfile::new(0, 0);
    let weak = AttackerProfile::monster(20, 10, 10, (50, 50), 1.0);
    let strong = AttackerProfile { damage_multiplier: 2.0, ..weak };
    let mut random = fastrand::Rng::with_seed(4);
    assert!(melee_damage(&strong, &victim, &mut random) > melee_damage(&weak, &victim, &mut random));
}

#[test]
fn fists_still_hurt_a_little() {
    let victim = DefenderProfile::new(0, 5);
    let unarmed = AttackerProfile::player(20, 20, 40, 20, 5, CharacterJob::Assassin, None);
    assert!(melee_damage(&unarmed, &victim, &mut fastrand::Rng::with_seed(3)) >= 1);
}

/// An attacker whose hits are always the same: no spread in the weapon, so percent bonuses can be compared.
fn steady() -> AttackerProfile {
    with_weapon(WeaponStats { minimum_damage: 100, maximum_damage: 100, refine_bonus: 0 })
}

#[test]
fn bonuses_against_monsters_raise_the_attack_before_the_defense_and_only_the_first_race_counts() {
    let mut random = fastrand::Rng::with_seed(1);
    const DEFENSE: i32 = 100;
    let wolf = DefenderProfile::monster(10, DEFENSE, RACE_FLAG_ANIMAL);
    let demon = DefenderProfile::monster(10, DEFENSE, RACE_FLAG_DEVIL | RACE_FLAG_UNDEAD);
    let player = DefenderProfile::new(10, DEFENSE);
    let race_index = |race: u32| BONUS_RACE_FLAGS.iter().position(|flag| *flag == race).unwrap();
    let plain = melee_damage(&steady(), &wolf, &mut random);
    let attack = plain + DEFENSE;

    let mut hunter = steady();
    hunter.race_bonuses.0[race_index(RACE_FLAG_ANIMAL)] = 20;
    assert_eq!(melee_damage(&hunter, &wolf, &mut random), with_percent(attack, 20) - DEFENSE);
    assert_eq!(melee_damage(&hunter, &demon, &mut random), plain, "no bonus against another race");

    // A monster of two races counts as the first the original asks for: the undead before the devil.
    let mut exorcist = steady();
    exorcist.race_bonuses.0[race_index(RACE_FLAG_UNDEAD)] = 10;
    exorcist.race_bonuses.0[race_index(RACE_FLAG_DEVIL)] = 40;
    assert_eq!(melee_damage(&exorcist, &demon, &mut random), with_percent(attack, 10) - DEFENSE);

    // The bonus against all monsters comes on top of the race bonus.
    let slayer = AttackerProfile { monster_bonus_percent: 50, ..hunter };
    assert_eq!(melee_damage(&slayer, &wolf, &mut random), with_percent(with_percent(attack, 20), 50) - DEFENSE);
    assert_eq!(melee_damage(&slayer, &player, &mut random), plain, "a player is no monster");
}

/// The case the user reported (2026-12-06): a level 120 assassin with the snake dagger +15 on the monster 2493.
/// The window showed 1843-1949 then, but a third of the stat and weapon part misses and the monster's defense of
/// 1103 comes off: the hits are far below the window's number, like in the original.
#[test]
fn a_strong_dagger_on_a_monster_with_a_high_defense_hits_far_below_the_number_of_the_window() {
    let mut random = fastrand::Rng::with_seed(1);
    let mut assassin = AttackerProfile::player(120, 90, 104, 20, 90, CharacterJob::Assassin, Some(WeaponStats { minimum_damage: 145, maximum_damage: 198, refine_bonus: 562 }));
    assassin.monster_bonus_percent = 10;
    let monster = DefenderProfile::monster(114, 97 + 76 + 930, 0);
    for _ in 0..200 {
        let damage = melee_damage(&assassin, &monster, &mut random);
        assert!((776..=858).contains(&damage), "{damage}");
    }
}

#[test]
fn percent_bonuses_move_the_attack_and_the_defense() {
    let mut random = fastrand::Rng::with_seed(1);
    let victim = DefenderProfile::new(10, 100);
    let undefended = DefenderProfile::new(10, 0);
    let plain = melee_damage(&steady(), &victim, &mut random);
    let attack = melee_damage(&steady(), &undefended, &mut random);
    assert_eq!(plain, attack - 100);

    let stronger = AttackerProfile { attack_bonus_percent: 10, ..steady() };
    assert_eq!(melee_damage(&stronger, &victim, &mut random), with_percent(attack, 10) - 100);
    let tougher = DefenderProfile { defense_bonus_percent: 50, ..victim };
    assert_eq!(melee_damage(&steady(), &tougher, &mut random), attack - 150);
    assert_eq!(undefended_melee_damage(&steady(), &tougher, &mut random), attack, "what the skill formulas build on");
}

/// Owsap `CalcAttBonus`: the bonus against metin stones (`APPLY_ATTBONUS_STONE`, serpent weapons) counts on a stone
/// only, after the one against all monsters.
#[test]
fn the_bonus_against_metin_stones_counts_on_stones_only() {
    let mut random = fastrand::Rng::with_seed(1);
    const DEFENSE: i32 = 100;
    let stone = DefenderProfile::metin_stone(10, DEFENSE, 0);
    let wolf = DefenderProfile::monster(10, DEFENSE, RACE_FLAG_ANIMAL);
    let plain = melee_damage(&steady(), &stone, &mut random);
    let attack = plain + DEFENSE;
    assert_eq!(melee_damage(&steady(), &wolf, &mut random), plain, "the same defense, the same hit");

    let breaker = AttackerProfile { stone_bonus_percent: 25, ..steady() };
    assert_eq!(melee_damage(&breaker, &stone, &mut random), with_percent(attack, 25) - DEFENSE);
    assert_eq!(melee_damage(&breaker, &wolf, &mut random), plain, "a monster is no stone");
    let slayer = AttackerProfile { monster_bonus_percent: 50, ..breaker };
    assert_eq!(melee_damage(&slayer, &stone, &mut random), with_percent(with_percent(attack, 50), 25) - DEFENSE, "a stone is a monster too");
}

/// Owsap `CHARACTER::Damage`: the share of the asked precision the attacker lacks is its chance to miss.
#[test]
fn hits_miss_by_the_share_of_the_precision_that_is_missing() {
    assert_eq!(precision_miss_percent(0, 0), 0, "a map that asks for nothing");
    assert_eq!(precision_miss_percent(20, 20), 0);
    assert_eq!(precision_miss_percent(20, 35), 0);
    assert_eq!(precision_miss_percent(20, 5), 75);
    assert_eq!(precision_miss_percent(30, 0), 100);
    assert_eq!(precision_miss_percent(30, 11), 63, "truncated like the original");
}

/// The attack of [`steady`] on somebody with ten dexterity, worked out by hand from the original formulas: attack
/// grade 93 (level 20: 40, stats: 53), weapon 200, level part 40, rating 0.81 - 0.0861 = 0.7239, so
/// (93 + 200 - 40) * 0.7239 = 183, and the level part back on top.
const STEADY_ATTACK: i32 = 183 + 40;
const VICTIM_DEFENSE: i32 = 100;
/// More hit points than any hit takes.
const HEALTHY: i64 = 1_000_000;

fn victim() -> DefenderProfile {
    DefenderProfile::new(10, VICTIM_DEFENSE)
}

fn strike(attacker: &AttackerProfile, defender: &DefenderProfile) -> HitOutcome {
    plain_hit(StrikeKind::Melee, attacker, defender, HEALTHY, &mut fastrand::Rng::with_seed(1))
}

#[test]
fn a_critical_hit_doubles_what_the_defense_leaves_and_a_penetrating_one_gets_the_defense_back() {
    let plain = STEADY_ATTACK - VICTIM_DEFENSE; // 123
    assert_eq!(strike(&steady(), &victim()), HitOutcome::plain(plain));

    let critical = strike(&AttackerProfile { critical_percent: 100, ..steady() }, &victim());
    assert_eq!((critical.damage, critical.flag), (246, DAMAGE_FLAG_NORMAL | DAMAGE_FLAG_CRITICAL), "not 2 * 223 - 100");
    let penetrating = strike(&AttackerProfile { penetrate_percent: 100, ..steady() }, &victim());
    assert_eq!((penetrating.damage, penetrating.flag), (223, DAMAGE_FLAG_NORMAL | DAMAGE_FLAG_PENETRATE));
    let both = strike(&AttackerProfile { critical_percent: 100, penetrate_percent: 100, ..steady() }, &victim());
    assert_eq!((both.damage, both.flag), (346, DAMAGE_FLAG_NORMAL | DAMAGE_FLAG_CRITICAL | DAMAGE_FLAG_PENETRATE), "the defense that comes back is not doubled");
    // The defense comes back with its percent bonus: 223 - 150 = 73, 73 + 150.
    let tougher = DefenderProfile { defense_bonus_percent: 50, ..victim() };
    assert_eq!(strike(&AttackerProfile { penetrate_percent: 100, ..steady() }, &tougher).damage, 223);
}

#[test]
fn the_resistances_against_critical_and_penetrating_hits_come_off_the_chances() {
    let lucky = AttackerProfile { critical_percent: 40, penetrate_percent: 40, ..steady() };
    let stubborn = DefenderProfile { critical_resist_percent: 40, penetrate_resist_percent: 40, ..victim() };
    let mut random = fastrand::Rng::with_seed(3);
    let mut critical = 0;
    for _ in 0..1_000 {
        assert_eq!(plain_hit(StrikeKind::Melee, &lucky, &stubborn, HEALTHY, &mut random).flag, DAMAGE_FLAG_NORMAL);
        critical += i32::from(plain_hit(StrikeKind::Melee, &lucky, &victim(), HEALTHY, &mut random).is_critical());
    }
    assert!((340..=460).contains(&critical), "{critical} of 1000 hits at 40 percent");
}

#[test]
fn the_resistance_against_the_weapon_in_hand_counts_before_the_critical() {
    let armed = |sub_type: u32| AttackerProfile { weapon_sub_type: Some(sub_type as u8), ..steady() };
    let hard = DefenderProfile { weapon_resists: WeaponResists { dagger: 25, sword: -20, two_handed: 100, bell: 1, fan: 2, claw: 3, bow: 90 }, ..victim() };
    assert_eq!(strike(&armed(WEAPON_DAGGER), &hard).damage, 92, "123 * 75 / 100");
    assert_eq!(strike(&armed(WEAPON_SWORD), &hard).damage, 147, "a negative resistance: 123 * 120 / 100");
    assert_eq!(strike(&armed(WEAPON_TWO_HANDED), &hard).damage, 0, "a full resistance lets nothing through");
    assert_eq!(strike(&steady(), &hard).damage, 123, "nothing resists bare hands");
    assert_eq!([WEAPON_BELL, WEAPON_FAN, WEAPON_CLAW].map(|kind| hard.weapon_resists.against(Some(kind as u8))), [1, 2, 3]);
    // 92 doubled, and the whole defense on top: the resistance does not touch what penetration gives back.
    let lucky = AttackerProfile { critical_percent: 100, penetrate_percent: 100, ..armed(WEAPON_DAGGER) };
    assert_eq!(strike(&lucky, &hard).damage, 92 * 2 + 100);
}

#[test]
fn a_melee_hit_is_blocked_and_a_shot_is_dodged() {
    let agile = DefenderProfile { dodge_percent: 100, weapon_resists: WeaponResists { bow: 50, ..WeaponResists::default() }, ..victim() };
    let shielded = DefenderProfile { block_percent: 100, ..victim() };
    let mut random = fastrand::Rng::with_seed(1);
    let mut hit = |kind, defender: &DefenderProfile| plain_hit(kind, &steady(), defender, HEALTHY, &mut random);
    assert_eq!(hit(StrikeKind::Melee, &shielded), HitOutcome { flag: DAMAGE_FLAG_BLOCK, ..HitOutcome::default() });
    assert_eq!(hit(StrikeKind::Range, &agile), HitOutcome { flag: DAMAGE_FLAG_DODGE, ..HitOutcome::default() });
    assert_eq!(hit(StrikeKind::Melee, &agile), HitOutcome::plain(123), "nobody dodges a sword");
    assert_eq!(hit(StrikeKind::Range, &shielded), HitOutcome::plain(123), "nobody blocks an arrow");
    assert_eq!(hit(StrikeKind::Range, &DefenderProfile { dodge_percent: 0, ..agile }).damage, 61, "the resistance against arrows: 123 / 2");
    assert!(hit(StrikeKind::Melee, &shielded).is_avoided() && !hit(StrikeKind::Melee, &agile).is_avoided());
}

#[test]
fn a_magic_bolt_meets_the_magic_resistance_and_counts_as_a_skill_hit() {
    let mut random = fastrand::Rng::with_seed(1);
    // 123 * 80 / 100 = 98, then the resistance against skills: 98 * 90 / 100. Neither block nor plain-hit resistance.
    let warded = DefenderProfile { magic_resist_percent: 20, skill_resist_percent: 10, block_percent: 100, dodge_percent: 100, normal_hit_resist_percent: 50, ..victim() };
    assert_eq!(plain_hit(StrikeKind::Magic, &steady(), &warded, HEALTHY, &mut random), HitOutcome::plain(88));
}

#[test]
fn plain_hits_carry_their_own_bonus_and_resistance() {
    let heavy = AttackerProfile { normal_hit_bonus_percent: 30, critical_percent: 100, ..steady() };
    assert_eq!(strike(&heavy, &victim()).damage, 319, "246 * 130 / 100: after the critical");
    assert_eq!(melee_damage(&heavy, &victim(), &mut fastrand::Rng::with_seed(1)), 123, "the hit inside a skill does not take the bonus of plain hits");
    assert_eq!(strike(&steady(), &DefenderProfile { normal_hit_resist_percent: 25, ..victim() }).damage, 92);
    assert_eq!(strike(&steady(), &DefenderProfile { normal_hit_resist_percent: 200, ..victim() }).damage, 1, "99 percent is the most");
    assert_eq!(strike(&steady(), &DefenderProfile { damage_resist_percent: 50, ..victim() }).damage, 61);
}

#[test]
fn one_hit_in_ten_steals_and_nobody_steals_more_than_there_is() {
    let thief = AttackerProfile { steal_hit_points_percent: 10, steal_spell_points_percent: 20, ..steady() };
    let mut random = fastrand::Rng::with_seed(5);
    let (mut health, mut spirit) = (0, 0);
    for _ in 0..2_000 {
        let hit = plain_hit(StrikeKind::Melee, &thief, &victim(), HEALTHY, &mut random);
        assert_eq!(hit.damage, 123, "the stolen part is not in the number");
        assert_eq!(hit.stolen_hit_points, if hit.gains.contains(&HitGain::HitPoints(12)) { 12 } else { 0 });
        health += i32::from(hit.stolen_hit_points > 0);
        spirit += i32::from(hit.gains.contains(&HitGain::SpellPoints(24)));
    }
    assert!((150..=250).contains(&health) && (150..=250).contains(&spirit), "{health} and {spirit} of 2000");

    // A victim with 40 points left: ten percent of 40, not of 123.
    let stolen = (0..200).map(|_| plain_hit(StrikeKind::Melee, &thief, &victim(), 40, &mut random).stolen_hit_points).max();
    assert_eq!(stolen, Some(4));
}

#[test]
fn points_come_back_from_four_hits_in_five() {
    let fighter = AttackerProfile { hit_recovery_hit_points_percent: 10, hit_recovery_spell_points_percent: 5, ..steady() };
    let mut random = fastrand::Rng::with_seed(6);
    let hits: Vec<HitOutcome> = (0..1_000).map(|_| plain_hit(StrikeKind::Melee, &fighter, &victim(), HEALTHY, &mut random)).collect();
    let count = |gain: HitGain| hits.iter().filter(|hit| hit.gains.contains(&gain)).count();
    assert!((760..=840).contains(&count(HitGain::HitPoints(12))) && (760..=840).contains(&count(HitGain::SpellPoints(6))));
    assert!(hits.iter().all(|hit| hit.stolen_hit_points == 0), "the victim loses nothing extra");
}

#[test]
fn a_melee_hit_is_reflected_before_the_critical() {
    let spiky = DefenderProfile { reflect_percent: 10, ..victim() };
    let lucky = AttackerProfile { critical_percent: 100, ..steady() };
    assert_eq!(strike(&lucky, &spiky).reflected_damage, 12, "ten percent of 123, not of 246");
    assert_eq!(strike(&AttackerProfile { resists_reflection: true, ..steady() }, &spiky).reflected_damage, 4, "12 / 3 + 0.5");
    assert_eq!(plain_hit(StrikeKind::Range, &steady(), &spiky, HEALTHY, &mut fastrand::Rng::with_seed(1)).reflected_damage, 0);
}

#[test]
fn a_stun_needs_a_victim_that_can_be_stunned_and_a_blocked_hit_stuns_too() {
    let stunning = AttackerProfile { stun_percent: 100, ..steady() };
    assert_eq!(strike(&stunning, &victim()).ailments, [Ailment::Stun { seconds: 4 }]);
    assert_eq!(strike(&steady(), &victim()).ailments, []);
    assert_eq!(strike(&stunning, &DefenderProfile { is_stun_immune: true, ..victim() }).ailments, []);
    assert_eq!(strike(&stunning, &DefenderProfile { is_stunned: true, ..victim() }).ailments, []);
    let blocked = strike(&stunning, &DefenderProfile { block_percent: 100, ..victim() });
    assert!(blocked.is_avoided() && blocked.ailments.len() == 1);
}

#[test]
fn power_in_an_element_counts_against_the_power_of_the_monster() {
    let monster = |element: usize, power: i32| {
        let mut monster = DefenderProfile::monster(10, 0, 0);
        monster.mob_elements.0[element] = power;
        monster
    };
    let attack = |element: usize, power: i32, monster: &DefenderProfile| {
        let mut attacker = steady();
        attacker.element_bonuses.0[element] = power;
        with_attack_bonuses(1_000, &attacker, monster)
    };
    // A hundred percent and half the difference: 1000 * (100 + (power - 90) / 2) / 100 more. The same for every
    // element, ice too (Owsap has another rule for ice; the user's decision of 2026-12-27).
    for element in 0..ELEMENT_COUNT {
        let strong = monster(element, 90);
        assert_eq!([0, 90, 100, 200].map(|power| attack(element, power, &strong)), [1_550, 2_000, 2_050, 2_550], "element {element}");
    }
    let strong = monster(ELEMENT_FIRE, 90);
    assert_eq!(attack(ELEMENT_WIND, 200, &strong), 1_550, "the power of another element does not help");
    assert_eq!(attack(ELEMENT_FIRE, 200, &monster(ELEMENT_FIRE, 0)), 1_000, "nor does any on a monster without elements");
    // Every element of a monster counts, each on top of the one before.
    let mut both = strong;
    both.mob_elements.0[ELEMENT_WIND] = 90;
    assert_eq!(attack(ELEMENT_FIRE, 90, &both), 3_100, "1000 -> 2000 -> 3100");
    // The bonus against all monsters comes after the elements.
    let slayer = AttackerProfile { monster_bonus_percent: 10, ..steady() };
    assert_eq!(with_attack_bonuses(1_000, &slayer, &strong), 1_705);
}

#[test]
fn a_player_resists_the_first_element_of_a_monster() {
    let mut warded = victim();
    warded.element_resists.0[ELEMENT_FIRE] = 40;
    let mut dragon = AttackerProfile::monster(10, 8, 5, (1, 2), 1.0);
    assert_eq!(with_attack_bonuses(1_000, &dragon, &warded), 1_000);
    dragon.mob_elements.0[ELEMENT_FIRE] = 1;
    assert_eq!(with_attack_bonuses(1_000, &dragon, &warded), 700, "three quarters of 40 percent, however weak the element");
    dragon.mob_elements.0[ELEMENT_ELECTRICITY] = 1;
    assert_eq!(with_attack_bonuses(1_000, &dragon, &warded), 1_000, "only the first element is asked");

    // 223 * 90 / 100 = 200.
    let mut random = fastrand::Rng::with_seed(1);
    assert_eq!(melee_damage(&steady(), &DefenderProfile { human_resist_percent: 10, ..victim() }, &mut random), 100);
}

#[test]
fn a_penetration_above_a_hundred_percent_adds_damage() {
    let sure = |percent: i32| SkillBlow { damage: 500, critical_percent: 0, penetrate_percent: percent, bonus_percent: 0 };
    let mut random = fastrand::Rng::with_seed(1);
    assert_eq!(skill_hit(&sure(390), &victim(), &mut random).damage, 600, "500 + 100");
    // 590 percent are 150 in a skill: 600 * 50 / 200 = 150 more.
    assert_eq!(skill_hit(&sure(590), &victim(), &mut random).damage, 750);
}

#[test]
fn only_a_part_of_the_chances_counts_in_a_skill_hit() {
    assert_eq!([0, 1, 9, 10, 13, 14, 50, 100].map(chance_in_skill_hit), [0, 0, 4, 5, 5, 6, 15, 27]);
    // 390 percent are 100 percent in a skill; the resistance comes off after the reduction.
    const SURE: i32 = 390;
    assert_eq!(chance_in_skill_hit(SURE), 100);
    let blow = SkillBlow { damage: 500, critical_percent: SURE, penetrate_percent: SURE, bonus_percent: 10 };
    let mut random = fastrand::Rng::with_seed(1);
    let hit = skill_hit(&blow, &victim(), &mut random);
    assert_eq!((hit.damage, hit.is_critical(), hit.is_penetrating()), (935, true, true), "(500 * 150 / 100 + 100) * 110 / 100");
    let stubborn = DefenderProfile { critical_resist_percent: 100, penetrate_resist_percent: 100, skill_resist_percent: 20, ..victim() };
    assert_eq!(skill_hit(&blow, &stubborn, &mut random), HitOutcome::plain(440), "500 * 110 / 100 * 80 / 100");
    assert_eq!(skill_hit(&SkillBlow { damage: -30, critical_percent: 0, penetrate_percent: 0, bonus_percent: 0 }, &victim(), &mut random).damage, 0, "a hit never heals");
}

#[test]
fn everybody_is_told_what_kind_of_hit_it_was() {
    let headers = |hit: &HitOutcome| hit_packets(9, hit).iter().map(|packet| packet[0]).collect::<Vec<_>>();
    assert_eq!(headers(&HitOutcome::plain(5)), [game_to_client::DAMAGE_INFO]);
    let both = HitOutcome { damage: 70, flag: DAMAGE_FLAG_NORMAL | DAMAGE_FLAG_CRITICAL | DAMAGE_FLAG_PENETRATE, ..HitOutcome::default() };
    let packets = hit_packets(9, &both);
    let effects: Vec<(u8, u32)> = packets[..2].iter().map(|packet| SpecialEffect::decode(&mut &packet[..]).unwrap()).map(|effect| (effect.kind, effect.vid)).collect();
    assert_eq!(effects, [(5, 9), (6, 9)], "SE_CRITICAL and SE_PENETRATE on the victim");
    let info = DamageInfo::decode(&mut &packets[2][..]).unwrap();
    assert_eq!((info.vid, info.damage, info.flag), (9, 70, 0b11_0001));
    let blocked = DamageInfo::decode(&mut &hit_packets(9, &HitOutcome::avoided(DAMAGE_FLAG_BLOCK, Vec::new()))[0][..]).unwrap();
    assert_eq!((blocked.damage, blocked.flag), (0, 0b1000));
}

/// An assassin of level 20 (attack grade 93) with a bow that always rolls 100 and an arrow of 10. Against a victim
/// without dexterity the rating is 0.81 - 0.0505, so (93 + 210 - 40) * 0.7595 + 40 = 239 before the defense.
fn archer() -> Archer {
    let attacker = AttackerProfile { arrow_damage: 10, ..with_weapon(WeaponStats { minimum_damage: 100, maximum_damage: 100, refine_bonus: 0 }) };
    Archer { attacker, shoots_from_quiver: false, reach_bonus_meters: 0 }
}

fn damage_of_arrow(archer: &Archer, distance_units: i32) -> i32 {
    arrow_damage(archer, &DefenderProfile::new(0, 39), distance_units, &mut fastrand::Rng::with_seed(1))
}

#[test]
fn an_arrow_counts_the_bow_twice_and_itself_once() {
    let mut random = fastrand::Rng::with_seed(1);
    let bare = DefenderProfile::new(0, 0);
    assert_eq!(arrow_damage(&archer(), &bare, 0, &mut random), 239);
    let refined = Archer { attacker: AttackerProfile { refine_bonus: 8, ..archer().attacker }, ..archer() };
    assert_eq!(arrow_damage(&refined, &bare, 0, &mut random), 239 + 16);
    assert_eq!(damage_of_arrow(&archer(), 0), 200);
    assert_eq!(undefended_arrow_damage(&archer(), &DefenderProfile::new(0, 39), 0, &mut random), 239);
}

#[test]
fn an_arrow_loses_strength_beyond_five_meters_unless_it_comes_from_a_quiver() {
    let far = |units| damage_of_arrow(&archer(), units);
    assert_eq!([599, 600, 1_000, 1_099, 2_499, 2_500, 9_000].map(far), [200, 190, 150, 150, 10, 0, 0]);
    let long_bow = Archer { reach_bonus_meters: 5, ..archer() };
    assert_eq!([1_099, 1_100, 2_500].map(|units| damage_of_arrow(&long_bow, units)), [200, 190, 50]);
    let quiver = Archer { shoots_from_quiver: true, ..archer() };
    assert_eq!(damage_of_arrow(&quiver, 2_500), 200);
}

#[test]
fn a_plain_shot_has_a_reach_even_from_a_quiver() {
    let quiver = Archer { shoots_from_quiver: true, ..archer() };
    assert!(quiver.reaches(2_500) && !quiver.reaches(2_501));
    let long_bow = Archer { reach_bonus_meters: 5, ..quiver };
    assert!(long_bow.reaches(3_000) && !long_bow.reaches(3_001));
}

#[test]
fn an_arrow_that_does_not_get_through_does_not_even_chip() {
    assert_eq!(arrow_damage(&archer(), &DefenderProfile::new(0, 10_000), 0, &mut fastrand::Rng::with_seed(1)), 0);
}

/// The original took the bonus of the archer here.
#[test]
fn an_arrow_meets_the_defense_bonus_of_the_victim() {
    let victim = DefenderProfile { defense_bonus_percent: 100, ..DefenderProfile::new(0, 39) };
    assert_eq!(arrow_damage(&archer(), &victim, 0, &mut fastrand::Rng::with_seed(1)), 239 - 78);
}

#[test]
fn a_shot_meets_the_bow_resistance_and_is_dodged_but_not_blocked_or_reflected() {
    let mut random = fastrand::Rng::with_seed(1);
    let resisting = DefenderProfile { weapon_resists: WeaponResists { bow: 50, dagger: 90, ..WeaponResists::default() }, block_percent: 100, reflect_percent: 100, ..DefenderProfile::new(0, 39) };
    assert_eq!(arrow_hit(&archer(), &resisting, 0, 1_000, &mut random), HitOutcome::plain(100));
    let agile = DefenderProfile { dodge_percent: 100, ..resisting };
    let poisonous = Archer { attacker: AttackerProfile { poison_percent: 100, ..archer().attacker }, ..archer() };
    let missed = arrow_hit(&poisonous, &agile, 0, 1_000, &mut random);
    assert_eq!((missed.damage, missed.flag), (0, DAMAGE_FLAG_DODGE));
    assert_eq!(missed.ailments, [Ailment::Poison], "rolled before the dodge");
}

#[test]
fn the_attacker_of_a_party_hits_harder_before_its_percent_bonuses_count() {
    let hit = |attacker: &AttackerProfile| melee_damage(attacker, &DefenderProfile::new(10, 0), &mut fastrand::Rng::with_seed(1));
    let doubled = AttackerProfile { attack_bonus_percent: 100, ..steady() };
    assert_eq!(hit(&AttackerProfile { party_attack_bonus: 60, ..steady() }), hit(&steady()) + 60);
    assert_eq!(hit(&AttackerProfile { party_attack_bonus: 60, ..doubled }), hit(&doubled) + 120);
}
