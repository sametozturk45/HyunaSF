//! Unit tests of `src/client/app/src/game/actor_catalog.rs`; compiled into that module as its `tests` child.

use super::*;

fn motion(file: &str, accumulation: &str) -> MotionData {
    MotionData::parse(format!("ScriptType MotionData\r\nMotionFileName \"{file}\"\r\nMotionDuration 0.5\r\n{accumulation}\r\n").as_bytes()).unwrap()
}

#[test]
fn the_base_model_wins_over_shapes() {
    let monster = RaceData::parse(b"ScriptType RaceDataScript\r\nBaseModelFileName \"d:/ymir work/monster/wolf/wolf.gr2\"\r\n").unwrap();
    assert_eq!(model_file_of(&monster), Some("d:/ymir work/monster/wolf/wolf.gr2"));
    assert_eq!(model_file_of(&RaceData::default()), None);
}

#[test]
fn a_clip_knows_its_animation_and_pace() {
    let run = MotionClip::from_motion_data(&motion("D:\\Ymir Work\\pc\\warrior\\general\\run.GR2", "Accumulation 0.00 -300.00 0.00"));
    assert_eq!(run.animation_path, "d:/ymir work/pc/warrior/general/run.gr2");
    assert!((run.speed() - 600.0).abs() < 1e-3);
    assert_eq!(MotionClip::from_motion_data(&motion("wait.gr2", "")).speed(), 0.0);
}

#[test]
fn the_first_loadable_general_motion_of_each_kind_is_used() {
    let registration = |mode, name, file: &str| MotionRegistration { mode, name, motion_file: file.to_string(), percentage: 100 };
    let registrations = [registration(MotionMode::OneHandSword, motion_name::WAIT, "sword/wait.msa"), registration(MotionMode::General, motion_name::WAIT, "missing.msa"), registration(MotionMode::General, motion_name::WAIT, "wait.msa"), registration(MotionMode::General, motion_name::WALK, "walk.msa")];
    let read_motion = |path: &str| (path != "missing.msa").then(|| motion(&path.replace(".msa", ".gr2"), ""));
    let motions = ActorMotions::from_registrations(&registrations, MotionMode::General, &[], false, read_motion);
    assert_eq!(motions.wait.as_ref().unwrap().animation_path, "wait.gr2");
    // No run registered: a moving actor walks.
    assert_eq!(motions.moving().unwrap().animation_path, "walk.gr2");
    // With a sword the sword's stance is used, and the general walk where the sword set has none.
    let armed = ActorMotions::from_registrations(&registrations, MotionMode::OneHandSword, &[], false, read_motion);
    assert_eq!(armed.wait.as_ref().unwrap().animation_path, "sword/wait.gr2");
    assert_eq!(armed.moving().unwrap().animation_path, "walk.gr2");
}

#[test]
fn monsters_take_every_normal_attack_and_players_their_combo_steps() {
    let registration = |mode, name, file: &str| MotionRegistration { mode, name, motion_file: file.to_string(), percentage: 100 };
    let registrations = [registration(MotionMode::General, motion_name::NORMAL_ATTACK, "attack.msa"), registration(MotionMode::General, motion_name::NORMAL_ATTACK, "attack1.msa"), registration(MotionMode::General, motion_name::DAMAGE, "damage.msa"), registration(MotionMode::General, motion_name::DEAD, "dead.msa"), registration(MotionMode::Bell, motion_name::COMBO_ATTACK_1, "bell/combo_01.msa"), registration(MotionMode::Bell, motion_name::COMBO_ATTACK_2, "bell/combo_02.msa")];
    let read_motion = |path: &str| Some(motion(&path.replace(".msa", ".gr2"), ""));
    let monster = ActorMotions::from_registrations(&registrations, MotionMode::General, &[], false, read_motion);
    assert_eq!(monster.attacks.iter().map(|attack| attack.clip.animation_path.as_str()).collect::<Vec<_>>(), ["attack.gr2", "attack1.gr2"]);
    assert_eq!((monster.damage.as_ref().unwrap().animation_path.as_str(), monster.dead.as_ref().unwrap().animation_path.as_str()), ("damage.gr2", "dead.gr2"));
    // Successive normal attacks walk through the variants.
    assert_eq!(monster.attack(AttackMotion::Normal, 3).unwrap().clip.animation_path, "attack1.gr2");
    assert!(ActorMotions::default().attack(AttackMotion::Normal, 0).is_none());

    // A step the files do not have (the third) is left out; an unknown step number plays the first step.
    let steps = [motion_name::COMBO_ATTACK_1, motion_name::COMBO_ATTACK_2, motion_name::COMBO_ATTACK_3];
    let player = ActorMotions::from_registrations(&registrations, MotionMode::Bell, &steps, false, read_motion);
    assert_eq!(player.attacks.iter().map(|attack| attack.motion_name).collect::<Vec<_>>(), [motion_name::COMBO_ATTACK_1, motion_name::COMBO_ATTACK_2]);
    assert_eq!(player.attack(AttackMotion::Combo(motion_name::COMBO_ATTACK_2), 0).unwrap().clip.animation_path, "bell/combo_02.gr2");
    assert_eq!(player.attack(AttackMotion::Combo(99), 0).unwrap().clip.animation_path, "bell/combo_01.gr2");
}

#[test]
fn players_fight_with_the_combo_of_what_they_hold() {
    assert_eq!(combo_steps(PlayerRace::ShamanFemale, MotionMode::Bell), [motion_name::COMBO_ATTACK_1, motion_name::COMBO_ATTACK_2, motion_name::COMBO_ATTACK_3, motion_name::COMBO_ATTACK_4]);
    // Fishing has no combo: the bare handed one is used.
    assert_eq!(combo_steps(PlayerRace::ShamanFemale, MotionMode::Fishing), [motion_name::COMBO_ATTACK_1]);
}

#[test]
fn an_attack_clip_knows_when_it_hits() {
    let script = "ScriptType MotionData\r\nMotionFileName \"combo_01.gr2\"\r\nMotionDuration 0.8\r\nGroup ComboInputData\r\n{\r\n    PreInputTime 0.2\r\n    DirectInputTime 0.4\r\n    InputLimitTime 0.7\r\n}\r\nGroup AttackingData\r\n{\r\n    AttackType 0\r\n    HittingType 2\r\n    StiffenTime 0.0\r\n    InvisibleTime 0.0\r\n    ExternalForce 3.0\r\n    HitLimitCount 2\r\n    MotionType 2\r\n    HitDataCount 1\r\n    Group HitData00\r\n    {\r\n        AttackingStartTime 0.25\r\n        AttackingEndTime 0.4\r\n        AttackingBone \"equip_right\"\r\n        WeaponLength 30.0\r\n    }\r\n}\r\n";
    let clip = MotionClip::from_motion_data(&MotionData::parse(script.as_bytes()).unwrap());
    assert_eq!((clip.first_hit_time_seconds(), clip.hit_limit, clip.next_combo_time_seconds), (Some(0.25), Some(2), Some(0.4)));
    let plain = MotionClip::from_motion_data(&motion("wait.gr2", ""));
    assert_eq!((plain.first_hit_time_seconds(), plain.hit_limit, plain.next_combo_time_seconds), (None, None, None));
}

#[test]
fn players_take_the_motions_of_their_emotions() {
    let registration = |name, file: &str| MotionRegistration { mode: MotionMode::General, name, motion_file: file.to_string(), percentage: 100 };
    // A kiss is an emotion for two: the motion is the player's part of it with a warrior.
    let registrations = [registration(motion_name::CLAP, "action/clap.msa"), registration(motion_name::DANCE_6, "action/dance_6.msa"), registration(motion_name::JOY, "action/joy.msa"), registration(motion_name::JOY, "action/joy.msa"), registration(motion_name::KISS_WITH_WARRIOR, "action/kiss_with_warrior.msa")];
    let read_motion = |path: &str| Some(motion(&path.replace(".msa", ".gr2"), ""));
    // The emotions are the general set's; a player holding a sword shows them all the same.
    let player = ActorMotions::from_registrations(&registrations, MotionMode::OneHandSword, &[], true, read_motion);
    assert_eq!(player.emotions.iter().map(|emotion| emotion.motion_name).collect::<Vec<_>>(), [motion_name::CLAP, motion_name::KISS_WITH_WARRIOR, motion_name::DANCE_6, motion_name::JOY]);
    assert_eq!(player.emotion(motion_name::DANCE_6).unwrap().animation_path, "action/dance_6.gr2");
    assert_eq!(player.emotion(motion_name::KISS_WITH_WARRIOR).unwrap().animation_path, "action/kiss_with_warrior.gr2");
    assert!(player.emotion(motion_name::SLAP_HIT_WITH_WARRIOR).is_none());
    let monster = ActorMotions::from_registrations(&registrations, MotionMode::General, &[], false, read_motion);
    assert!(monster.emotions.is_empty());
}
