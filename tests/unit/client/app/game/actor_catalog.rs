//! Unit tests of `src/client/app/src/game/actor_catalog.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::granny::animation::Animation;
use hyunasf_assets::formats::granny::model::StaticModel;

use super::*;

fn motion(file: &str, accumulation: &str) -> MotionData {
    MotionData::parse(format!("ScriptType MotionData\r\nMotionFileName \"{file}\"\r\nMotionDuration 0.5\r\n{accumulation}\r\n").as_bytes()).unwrap()
}

#[test]
fn the_first_shape_wins_over_the_base_model() {
    let chick = RaceData::parse(b"ScriptType RaceDataScript\r\nBaseModelFileName \"d:/ymir work/npc_mount/chick/chick_yellow2.gr2\"\r\nGroup ShapeData\r\n{\r\n    PathName \"d:/ymir work/npc_mount/chick/\"\r\n    ShapeDataCount 1\r\n    Group ShapeData00\r\n    {\r\n        ShapeIndex 0\r\n        Model \"chick_yellow1.gr2\"\r\n    }\r\n}\r\n").unwrap();
    assert_eq!(model_file_of(&chick), Some("d:/ymir work/npc_mount/chick/chick_yellow1.gr2"));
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

#[test]
fn a_rider_takes_what_its_weapon_lacks_from_the_riding_set_and_never_from_the_standing_one() {
    let registration = |mode, name, file: &str| MotionRegistration { mode, name, motion_file: file.to_string(), percentage: 100 };
    let registrations = [registration(MotionMode::General, motion_name::WAIT, "general/wait.msa"), registration(MotionMode::General, motion_name::WALK, "general/walk.msa"), registration(MotionMode::Horse, motion_name::WAIT, "horse/wait.msa"), registration(MotionMode::HorseOneHandSword, motion_name::COMBO_ATTACK_1, "horse_sword/combo_01.msa")];
    let read_motion = |path: &str| Some(motion(&path.replace(".msa", ".gr2"), ""));
    let rider = ActorMotions::from_registrations(&registrations, MotionMode::HorseOneHandSword, &[motion_name::COMBO_ATTACK_1], true, read_motion);
    assert_eq!(rider.wait.as_ref().unwrap().animation_path, "horse/wait.gr2");
    assert_eq!(rider.attacks[0].clip.animation_path, "horse_sword/combo_01.gr2");
    assert!(rider.walk.is_none());
}

#[test]
fn riders_swing_three_steps_and_none_without_a_weapon() {
    assert_eq!(combo_steps(PlayerRace::WarriorMale, MotionMode::HorseOneHandSword), MOUNT_COMBO_STEPS);
    assert_eq!(combo_steps(PlayerRace::AssassinFemale, MotionMode::HorseBow), [motion_name::COMBO_ATTACK_1]);
    assert!(combo_steps(PlayerRace::WarriorMale, MotionMode::Horse).is_empty());
}

/// The mob numbers the mount costumes of the server's item table name (`APPLY_MOUNT`).
fn mount_vnums() -> std::collections::BTreeSet<u32> {
    let table = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/server/proto/item_proto.txt")).unwrap();
    let text = String::from_utf8_lossy(&table);
    text.lines().filter_map(|line| {
        let fields: Vec<&str> = line.split('\t').collect();
        let column = fields.iter().position(|field| *field == "APPLY_MOUNT")?;
        fields.get(column + 1)?.parse().ok()
    }).collect()
}

/// Mounts of the server's item table the packs have no race files or no model for.
const MOUNTS_MISSING_IN_THE_PACKS: [u32; 2] = [20_289, 20_290];
/// The mount whose run script is broken (`npc/ridack_wolfmount/03.msa`; the old client can not read it either).
const MOUNT_WITHOUT_A_RUN: u32 = 20_296;

#[test]
fn every_mount_of_the_item_table_has_a_saddle_and_a_run_that_carries_it() {
    let directory = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/client/pack"));
    if !directory.join("Index").is_file() {
        return;
    }
    let packs = PackCollection::open(directory).unwrap();
    let mut catalog = ActorCatalog::load(&packs);
    let vnums = mount_vnums();
    assert!(vnums.len() > 100);
    let (mut missing, mut without_a_run) = (Vec::new(), Vec::new());
    for vnum in vnums {
        let Some((assets, model_bytes)) = catalog.mount(&packs, vnum).cloned().and_then(|assets| packs.read(&assets.model_path).ok().map(|bytes| (assets, bytes))) else {
            missing.push(vnum);
            continue;
        };
        let model = StaticModel::parse(&model_bytes).unwrap();
        assert!(model.skeletons.iter().any(|skeleton| skeleton.bone_index(SADDLE_BONE_NAME).is_some()), "{vnum} has no saddle");
        assert!(assets.motions.wait.is_some(), "{vnum} can not stand");
        let run = assets.motions.moving().map(|run| Animation::all_from_bytes(&packs.read(&run.animation_path).unwrap()).unwrap()[0].carrying_speed());
        if run.is_none_or(|speed| speed < 500.0) {
            without_a_run.push(vnum);
        }
    }
    assert_eq!(missing, MOUNTS_MISSING_IN_THE_PACKS);
    assert_eq!(without_a_run, [MOUNT_WITHOUT_A_RUN]);
}

#[test]
fn every_player_race_can_sit_and_run_on_a_mount() {
    let directory = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/client/pack"));
    if !directory.join("Index").is_file() {
        return;
    }
    let packs = PackCollection::open(directory).unwrap();
    let mut catalog = ActorCatalog::load(&packs);
    for race in PlayerRace::ALL {
        let on_foot = catalog.player_look(&packs, race.vnum(), [0; 5], false).unwrap().motions.clone();
        let riding = catalog.player_look(&packs, race.vnum(), [0; 5], true).unwrap().motions.clone();
        let paths = |motions: &ActorMotions| [&motions.wait, &motions.run, &motions.dead].map(|clip| clip.as_ref().unwrap_or_else(|| panic!("{race:?} lacks a motion")).animation_path.clone());
        assert!(paths(&riding).iter().all(|path| path.contains("horse")), "{race:?}: {:?}", paths(&riding));
        assert!(!paths(&on_foot).iter().any(|path| path.contains("horse")), "{race:?}: {:?}", paths(&on_foot));
    }
}
