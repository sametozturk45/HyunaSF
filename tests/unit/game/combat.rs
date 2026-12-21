//! Unit tests of `src/game/src/combat.rs`; compiled into that module as its `tests` child.

use super::*;

fn assassin() -> AttackerProfile {
    AttackerProfile::player(20, 20, 40, 5, CharacterJob::Assassin, Some(WeaponStats { minimum_damage: 10, maximum_damage: 20, refine_bonus: 0 }))
}

fn with_weapon(weapon: WeaponStats) -> AttackerProfile {
    AttackerProfile::player(20, 20, 40, 5, CharacterJob::Assassin, Some(weapon))
}

#[test]
fn the_attack_grade_follows_the_class() {
    assert_eq!(assassin().attack_grade, 40 + (80 + 80) / 3);
    assert_eq!(AttackerProfile::player(20, 20, 40, 5, CharacterJob::Warrior, None).attack_grade, 40 + 40);
    assert_eq!(AttackerProfile::player(20, 20, 40, 5, CharacterJob::Shaman, None).attack_grade, 40 + (80 + 10) / 3);
    assert_eq!(AttackerProfile::monster(10, 8, 5, (1, 2), 1.0).attack_grade, 20 + 16);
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
    let unarmed = AttackerProfile::player(20, 20, 40, 5, CharacterJob::Assassin, None);
    assert!(melee_damage(&unarmed, &victim, &mut fastrand::Rng::with_seed(3)) >= 1);
}

#[test]
fn resistance_dodge_and_critical_change_the_hit() {
    let attacker = with_weapon(WeaponStats { minimum_damage: 50, maximum_damage: 50, refine_bonus: 0 });
    let plain = DefenderProfile::new(0, 0);
    let mut random = fastrand::Rng::with_seed(9);
    let normal = melee_damage(&attacker, &plain, &mut random);
    let resisting = DefenderProfile { damage_resist_percent: 50, ..plain };
    let reduced = melee_damage(&attacker, &resisting, &mut random);
    assert!(reduced < normal && reduced >= normal / 2 - 20, "half of the hit is taken away: {reduced} of {normal}");
    let dodging = DefenderProfile { dodge_percent: 100, ..plain };
    assert_eq!(melee_damage(&attacker, &dodging, &mut random), 0);
    let critical = AttackerProfile { critical_percent: 100, ..attacker };
    assert!(melee_damage(&critical, &plain, &mut random) > normal);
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
/// The window shows 1843-1949, but a third of the stat and weapon part misses and the monster's defense of
/// 1103 comes off: the hits are far below the window's number, like in the original.
#[test]
fn a_strong_dagger_on_a_monster_with_a_high_defense_hits_far_below_the_number_of_the_window() {
    let mut random = fastrand::Rng::with_seed(1);
    let mut assassin = AttackerProfile::player(120, 90, 104, 90, CharacterJob::Assassin, Some(WeaponStats { minimum_damage: 145, maximum_damage: 198, refine_bonus: 562 }));
    assassin.monster_bonus_percent = 10;
    let monster = DefenderProfile::monster(114, 97 + 76 + 930, 0);
    for _ in 0..200 {
        let damage = melee_damage(&assassin, &monster, &mut random);
        assert!((765..=848).contains(&damage), "{damage}");
    }
}

#[test]
fn percent_bonuses_move_the_attack_and_the_defense_and_a_penetrating_hit_ignores_the_defense() {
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
    let piercing = AttackerProfile { penetrate_percent: 100, ..steady() };
    assert_eq!(melee_damage(&piercing, &tougher, &mut random), attack);
}

#[test]
fn plain_hits_can_be_blocked_and_carry_their_own_bonus_and_resistance() {
    let mut random = fastrand::Rng::with_seed(1);
    let victim = DefenderProfile::new(10, 30);
    let plain = melee_damage(&steady(), &victim, &mut random);
    assert_eq!(normal_hit_damage(&steady(), &victim, &mut random), plain);

    let heavy = AttackerProfile { normal_hit_bonus_percent: 30, ..steady() };
    assert_eq!(normal_hit_damage(&heavy, &victim, &mut random), with_percent(plain, 30));
    assert_eq!(melee_damage(&heavy, &victim, &mut random), plain, "the hit inside a skill does not take the bonus of plain hits");
    let hardened = DefenderProfile { normal_hit_resist_percent: 25, ..victim };
    assert_eq!(normal_hit_damage(&steady(), &hardened, &mut random), with_percent(plain, -25));
    let blocking = DefenderProfile { block_percent: 100, ..victim };
    assert_eq!(normal_hit_damage(&steady(), &blocking, &mut random), 0);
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
