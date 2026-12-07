//! Unit tests of `src/shared/assets/src/formats/motion/player_motion_table.rs`; compiled into that module as its `tests` child.

use super::*;

fn files_of(registrations: &[MotionRegistration], mode: MotionMode, name: MotionName) -> Vec<(String, u8)> {
    registrations.iter().filter(|registration| registration.mode == mode && registration.name == name).map(|registration| (registration.motion_file.clone(), registration.percentage)).collect()
}

#[test]
fn the_warrior_waits_and_fights_like_the_client() {
    let motions = player_motion_registrations(PlayerRace::WarriorMale);
    assert_eq!(files_of(&motions, MotionMode::General, WAIT), [("d:/ymir work/pc/warrior/general/wait.msa".to_owned(), 70), ("d:/ymir work/pc/warrior/general/wait_1.msa".to_owned(), 30)]);
    assert_eq!(files_of(&motions, MotionMode::OneHandSword, COMBO_ATTACK_7).len(), 1);
    assert!(files_of(&motions, MotionMode::OneHandSword, COMBO_ATTACK_8).is_empty());
    assert_eq!(files_of(&motions, MotionMode::General, SKILL + 1)[0].0, "d:/ymir work/pc/warrior/skill/samyeon.msa");
    assert_eq!(files_of(&motions, MotionMode::General, SKILL + 3 * 25 + 24)[0].0, "d:/ymir work/pc/warrior/skill/finish_4.msa");
    assert_eq!(files_of(&motions, MotionMode::General, SKILL + 101)[0].0, "d:/ymir work/pc/warrior/skill/guild_yongsinuipi.msa");
    assert_eq!(files_of(&motions, MotionMode::WeddingDress, CLAP)[0].0, "d:/ymir work/pc/warrior/action/clap.msa");
    assert_eq!(files_of(&motions, MotionMode::WeddingDress, RUN)[0].0, "d:/ymir work/pc/warrior/wedding/walk.msa");
    assert_eq!(files_of(&motions, MotionMode::Horse, HORSE_SKILL_CHARGE).len(), 1);
    assert!(files_of(&motions, MotionMode::Horse, HORSE_SKILL_SPLASH).is_empty());
    assert_eq!(files_of(&motions, MotionMode::General, KISS_WITH_WARRIOR + 4)[0].0, "d:/ymir work/pc/warrior/action/kiss_with_wolfman.msa");
}

#[test]
fn job_differences_are_kept() {
    let shaman = player_motion_registrations(PlayerRace::ShamanMale);
    assert_eq!(files_of(&shaman, MotionMode::General, SKILL + 4)[0].0, "d:/ymir work/pc2/shaman/skill/hosin_target.msa");
    assert_eq!(files_of(&shaman, MotionMode::General, SKILL + 25 + 4)[0].0, "d:/ymir work/pc2/shaman/skill/hosin_2.msa");
    assert!(files_of(&shaman, MotionMode::General, SKILL + 9).is_empty(), "the shaman has no grade 0 meteo");
    let wolfman = player_motion_registrations(PlayerRace::WolfmanMale);
    assert_eq!(files_of(&wolfman, MotionMode::Claw, SKILL + 25 + 1)[0].0, "d:/ymir work/pc3/wolfman/skill/split_Slash_1.msa");
    assert_eq!(files_of(&wolfman, MotionMode::General, WAIT).iter().map(|(_, percentage)| *percentage).collect::<Vec<_>>(), [50, 30, 30]);
    assert!(files_of(&wolfman, MotionMode::Horse, WAIT).is_empty());
    assert_eq!(files_of(&wolfman, MotionMode::HorseClaw, WAIT).len(), 3);
    let assassin = player_motion_registrations(PlayerRace::AssassinFemale);
    assert_eq!(files_of(&assassin, MotionMode::DualHandSword, COMBO_ATTACK_8).len(), 1);
    assert_eq!(files_of(&assassin, MotionMode::Bow, COMBO_ATTACK_1)[0].0, "d:/ymir work/pc/assassin/bow/attack.msa");
    assert!(files_of(&assassin, MotionMode::HorseBow, WALK).is_empty());
    assert_eq!(PlayerRace::from_vnum(5), Some(PlayerRace::AssassinMale));
    assert_eq!(PlayerJob::Shaman.equipment_bones().left_weapon, Some("equip_left"));
}

#[test]
fn combos_follow_the_client() {
    let assassin = player_combo_sequences(PlayerRace::AssassinFemale);
    let dual = assassin.iter().find(|sequence| sequence.mode == MotionMode::DualHandSword && sequence.combo_type == 2).unwrap();
    assert_eq!(dual.steps.last(), Some(&COMBO_ATTACK_8));
    let horse_bow = assassin.iter().find(|sequence| sequence.mode == MotionMode::HorseBow).unwrap();
    assert_eq!(horse_bow.steps, [COMBO_ATTACK_1]);
    assert_eq!(player_combo_sequences(PlayerRace::WolfmanMale).len(), 1 + 3 + 1);
}
