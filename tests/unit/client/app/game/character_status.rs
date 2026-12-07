//! Unit tests of `src/client/app/src/game/character_status.rs`; compiled into that module as its `tests` child.

use super::*;

fn status(level: i64, strength: i64, dexterity: i64, intelligence: i64) -> PlayerStatus {
    PlayerStatus { level, strength, dexterity, intelligence, ..PlayerStatus::default() }
}

fn weapon_details(item_type: u32) -> ClientItemDetails {
    ClientItemDetails { item_type: item_type as u8, values: [0, 11, 22, 33, 44, 5], ..ClientItemDetails::default() }
}

#[test]
fn only_a_weapon_has_powers() {
    assert_eq!(WeaponPower::of_item(&weapon_details(ITEM_WEAPON)), WeaponPower { minimum: 33, maximum: 44, minimum_magic: 11, maximum_magic: 22, refine_bonus: 5 });
    assert_eq!(WeaponPower::of_item(&weapon_details(ITEM_WEAPON + 1)), WeaponPower::default());
}

#[test]
fn the_hit_rate_grows_with_dexterity_and_level_up_to_all_of_the_attack() {
    assert_eq!(hit_rate(&status(1, 5, 3, 5)), 70);
    assert_eq!(hit_rate(&status(60, 5, 60, 5)), 90);
    assert_eq!(hit_rate(&status(120, 5, 200, 5)), 100, "never more than the whole attack");
}

#[test]
fn evasion_comes_from_dexterity() {
    assert_eq!((evade_rate(&status(1, 0, 3, 0)), evade_rate(&status(1, 0, 90, 0))), (3, 30));
}

#[test]
fn a_new_sura_without_a_weapon_attacks_with_level_and_stats_only() {
    // Level 2, stats (4 * 5 + 2 * 5) / 3 = 10 of which 70 % land.
    let values = BattleValues::of(&PlayerStatus { defence_grade: 1, magic_attack_grade: 12, ..status(1, 5, 3, 5) }, Some(PlayerRace::SuraMale), WeaponPower::default());
    assert_eq!(values, BattleValues { attack: ValueSpan { minimum: 9, maximum: 9 }, magic_attack: ValueSpan { minimum: 12, maximum: 12 }, defence: 1, evade_rate: 3 });
    assert_eq!((values.attack.text(), values.magic_attack.text()), ("9".to_owned(), "12".to_owned()));
}

#[test]
fn the_weapon_and_its_refinement_widen_the_attack_and_bonuses_shift_it() {
    let weapon = WeaponPower { minimum: 10, maximum: 20, minimum_magic: 3, maximum_magic: 8, refine_bonus: 2 };
    let fighter = PlayerStatus { attack_grade_bonus: 4, party_attack_grade: 1, magic_attack_grade: 30, ..status(60, 90, 60, 5) };
    // Hit rate 90: level 120 + (stats 180 + weapon 2 * (10 + 2)) * 90 / 100 = 303, with 20: 321; bonuses add 5.
    let values = BattleValues::of(&fighter, Some(PlayerRace::WarriorMale), weapon);
    assert_eq!(values.attack, ValueSpan { minimum: 308, maximum: 326 });
    assert_eq!(values.magic_attack, ValueSpan { minimum: 35, maximum: 40 });
    assert_eq!(values.attack.text(), "308-326");
}

#[test]
fn the_skill_formulas_get_the_attack_of_the_character_alone() {
    let weapon = WeaponPower { minimum: 10, maximum: 20, minimum_magic: 3, maximum_magic: 8, refine_bonus: 2 };
    let fighter = PlayerStatus { attack_grade_bonus: 4, party_attack_grade: 1, magic_attack_grade: 30, defence_grade: 55, maximum_hit_points: 900, attack_speed: 110, ..status(60, 90, 60, 5) };
    let values = skill_formula_values(&fighter, Some(PlayerRace::WarriorMale), weapon);
    // The same attack as the character window shows, without what items and the party add (303 and 321).
    assert_eq!((values.minimum_attack, values.maximum_attack, values.hit_rate), (303, 321, 90));
    // The weapon's powers with its refinement.
    assert_eq!((values.minimum_weapon_power, values.maximum_weapon_power, values.minimum_magic_weapon_power, values.maximum_magic_weapon_power), (12, 22, 5, 10));
    assert_eq!((values.level, values.strength, values.dexterity, values.intelligence, values.magic_attack_grade, values.defence_grade, values.maximum_hit_points, values.attack_speed), (60, 90, 60, 5, 30, 55, 900, 110));
}

#[test]
fn each_job_fights_with_its_own_second_stat() {
    let points = status(10, 10, 40, 70);
    let attack_of = |race: Option<PlayerRace>| BattleValues::of(&points, race, WeaponPower::default()).attack.minimum;
    // Hit rate (40 * 4 + 20) / 6 = 30 -> 80 %; level 20 + (40 + 2 * stat) / 3 * 80 / 100.
    assert_eq!(attack_of(Some(PlayerRace::WarriorFemale)), 20 + 20 * 80 / 100);
    assert_eq!(attack_of(Some(PlayerRace::AssassinMale)), 20 + 40 * 80 / 100);
    assert_eq!(attack_of(Some(PlayerRace::ShamanFemale)), 20 + 60 * 80 / 100);
    assert_eq!(attack_of(None), attack_of(Some(PlayerRace::SuraFemale)), "an unknown race fights with strength");
}
