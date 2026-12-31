//! Unit tests of `src/client/app/src/game/actor_catalog.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::character::appearance::WeaponAppearance;
use hyunasf_assets::formats::effect::effect_data::EffectData;
use hyunasf_assets::formats::granny::animation::Animation;
use hyunasf_assets::formats::granny::container::GrannyFile;
use hyunasf_assets::formats::granny::model::{Skeleton, StaticModel};

use super::*;
use crate::game::particle_effect::EffectInstance;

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
fn the_first_shape_gives_the_model_its_textures() {
    let bat = RaceData::parse(b"ScriptType RaceDataScript\r\nBaseModelFileName \"bat.gr2\"\r\nGroup ShapeData\r\n{\r\n    PathName \"\"\r\n    ShapeDataCount 2\r\n    Group ShapeData00\r\n    {\r\n        ShapeIndex 1\r\n        Model \"bat.gr2\"\r\n        SourceSkin \"bat.dds\"\r\n        TargetSkin \"other.dds\"\r\n    }\r\n    Group ShapeData01\r\n    {\r\n        ShapeIndex 0\r\n        Model \"bat.gr2\"\r\n        SourceSkin \"bat.dds\"\r\n        TargetSkin \"silver.dds\"\r\n        SourceSkin2 \"wing.dds\"\r\n        TargetSkin2 \"missing.dds\"\r\n    }\r\n}\r\n").unwrap();
    assert_eq!(skins_of(&bat, |path| path != "missing.dds"), [SkinReplacement { source: "bat.dds".to_owned(), target: "silver.dds".to_owned() }]);
    assert!(skins_of(&RaceData::default(), |_| true).is_empty());
}

/// Pairs of animals that share a model and differ in color; without the packs there is nothing to check.
#[test]
fn animals_of_one_model_have_their_own_colors() {
    let Some(packs) = crate::pack_location::pack_directory().ok().and_then(|directory| PackCollection::open(&directory).ok()) else { return };
    let mut catalog = ActorCatalog::load(&packs);
    // The bats Bruce and Wayne, the mammoths Manny and Ellie.
    for (first, second, second_texture) in [(34_055, 34_056, "halloween_bet_pet2.dds"), (20_246, 20_247, "christmas_2016_mammoth_02.dds")] {
        let first = catalog.assets(&packs, first).unwrap().clone();
        let second = catalog.assets(&packs, second).unwrap().clone();
        assert_eq!(first.model_path.to_lowercase(), second.model_path.to_lowercase());
        assert!(first.skins.is_empty());
        assert_eq!(second.skins.len(), 1);
        assert!(second.skins[0].target.to_lowercase().ends_with(second_texture), "{:?}", second.skins);
    }
    assert_eq!(catalog.mount(&packs, 20_247).unwrap().skins.len(), 1, "ridden too");
}

#[test]
fn a_clip_knows_its_animation_and_pace() {
    let run = MotionClip::from_motion_data(&motion("D:\\Ymir Work\\pc\\warrior\\general\\run.GR2", "Accumulation 0.00 -300.00 0.00"));
    assert_eq!(run.animation_path, "d:/ymir work/pc/warrior/general/run.gr2");
    assert!((run.speed() - 600.0).abs() < 1e-3);
    assert_eq!(MotionClip::from_motion_data(&motion("wait.gr2", "")).speed(), 0.0);
}

#[test]
fn the_loadable_general_motions_of_each_kind_are_used() {
    let registration = |mode, name, file: &str| MotionRegistration { mode, name, motion_file: file.to_string(), percentage: 100 };
    let registrations = [registration(MotionMode::OneHandSword, motion_name::WAIT, "sword/wait.msa"), registration(MotionMode::General, motion_name::WAIT, "missing.msa"), registration(MotionMode::General, motion_name::WAIT, "wait.msa"), registration(MotionMode::General, motion_name::WALK, "walk.msa")];
    let read_motion = |path: &str| (path != "missing.msa").then(|| motion(&path.replace(".msa", ".gr2"), ""));
    let motions = ActorMotions::from_registrations(&registrations, MotionMode::General, &[], false, read_motion);
    assert_eq!(motions.wait.first().unwrap().animation_path, "wait.gr2");
    // No run registered: a moving actor walks.
    assert_eq!(motions.moving().first().unwrap().animation_path, "walk.gr2");
    // With a sword the sword's stance is used, and the general walk where the sword set has none.
    let armed = ActorMotions::from_registrations(&registrations, MotionMode::OneHandSword, &[], false, read_motion);
    assert_eq!(armed.wait.first().unwrap().animation_path, "sword/wait.gr2");
    assert_eq!(armed.moving().first().unwrap().animation_path, "walk.gr2");
}

#[test]
fn monsters_take_every_normal_attack_and_players_their_combo_steps() {
    let registration = |mode, name, file: &str| MotionRegistration { mode, name, motion_file: file.to_string(), percentage: 100 };
    let registrations = [registration(MotionMode::General, motion_name::NORMAL_ATTACK, "attack.msa"), registration(MotionMode::General, motion_name::NORMAL_ATTACK, "attack1.msa"), registration(MotionMode::General, motion_name::DAMAGE, "damage.msa"), registration(MotionMode::General, motion_name::DEAD, "dead.msa"), registration(MotionMode::Bell, motion_name::COMBO_ATTACK_1, "bell/combo_01.msa"), registration(MotionMode::Bell, motion_name::COMBO_ATTACK_2, "bell/combo_02.msa")];
    let read_motion = |path: &str| Some(motion(&path.replace(".msa", ".gr2"), ""));
    let monster = ActorMotions::from_registrations(&registrations, MotionMode::General, &[], false, read_motion);
    assert_eq!(monster.attacks.iter().map(|attack| attack.clip.animation_path.as_str()).collect::<Vec<_>>(), ["attack.gr2", "attack1.gr2"]);
    assert_eq!((monster.damage.first().unwrap().animation_path.as_str(), monster.dead.first().unwrap().animation_path.as_str()), ("damage.gr2", "dead.gr2"));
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
    assert_eq!(rider.wait.first().unwrap().animation_path, "horse/wait.gr2");
    assert_eq!(rider.attacks[0].clip.animation_path, "horse_sword/combo_01.gr2");
    assert!(rider.walk.first().is_none());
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
fn every_mount_of_the_item_table_has_a_saddle_a_run_that_carries_it_and_attacks_that_do_not() {
    let directory = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/client/pack"));
    if !directory.join("Index").is_file() {
        return;
    }
    let packs = PackCollection::open(directory).unwrap();
    let mut catalog = ActorCatalog::load(&packs);
    let vnums = mount_vnums();
    assert!(vnums.len() > 100);
    let (mut missing, mut without_a_saddle, mut without_a_wait, mut without_a_run, mut moving_attacks) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for vnum in vnums {
        let Some((assets, model_bytes)) = catalog.mount(&packs, vnum).cloned().and_then(|assets| packs.read(&assets.model_path).ok().map(|bytes| (assets, bytes))) else {
            missing.push(vnum);
            continue;
        };
        let model = StaticModel::parse(&model_bytes).unwrap();
        if !model.skeletons.iter().any(|skeleton| skeleton.bone_index(SADDLE_BONE_NAME).is_some()) {
            without_a_saddle.push(vnum);
        }
        if assets.motions.wait.first().is_none() {
            without_a_wait.push(vnum);
        }
        let run = assets.motions.moving().first().map(|run| Animation::all_from_bytes(&packs.read(&run.animation_path).unwrap()).unwrap()[0].carrying_speed());
        if run.is_none_or(|speed| speed < 500.0) {
            without_a_run.push(vnum);
        }
        // The fight keeps a rider in its place during a swing, because no mount moves on in its attack.
        for attack in &assets.motions.attacks {
            if Animation::all_from_bytes(&packs.read(&attack.clip.animation_path).unwrap()).unwrap()[0].carrying_speed() != 0.0 {
                moving_attacks.push((vnum, attack.motion_name));
            }
        }
    }
    println!("missing {missing:?}\nsaddle {without_a_saddle:?}\nwait {without_a_wait:?}\nrun {without_a_run:?}\nattacks {moving_attacks:?}");
    assert_eq!(missing, MOUNTS_MISSING_IN_THE_PACKS);
    assert!(without_a_saddle.is_empty(), "no saddle: {without_a_saddle:?}");
    assert!(without_a_wait.is_empty(), "can not stand: {without_a_wait:?}");
    assert_eq!(without_a_run, [MOUNT_WITHOUT_A_RUN]);
    assert!(moving_attacks.is_empty(), "moves on in its attack: {moving_attacks:?}");
}

/// A moment too short for a bone to get anywhere by moving: what changes within it is a jump.
const JUMP_SECONDS: f32 = 0.0001;
/// How far a bone may be from its first place after [`JUMP_SECONDS`] of a wait, in centimetres. Read as straight lines
/// between their controls, the curves threw some bone of 29 mounts farther, up to more than 5 cm.
const LARGEST_JUMP: f32 = 1.0;

#[test]
fn no_mount_jumps_when_its_wait_begins() {
    let directory = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/client/pack"));
    if !directory.join("Index").is_file() {
        return;
    }
    let packs = PackCollection::open(directory).unwrap();
    let mut catalog = ActorCatalog::load(&packs);
    let (mut checked, mut jumping) = (0, Vec::new());
    for vnum in mount_vnums() {
        let Some(assets) = catalog.mount(&packs, vnum).cloned() else { continue };
        let Ok(model) = packs.read(&assets.model_path) else { continue };
        let skeletons = Skeleton::all_from_file(&GrannyFile::parse(&model).unwrap()).unwrap();
        let skeleton = skeletons.iter().find(|skeleton| skeleton.bone_index(SADDLE_BONE_NAME).is_some()).unwrap_or(&skeletons[0]);
        for (clip, _) in &assets.motions.wait.0 {
            let animation = Animation::all_from_bytes(&packs.read(&clip.animation_path).unwrap()).unwrap().remove(0);
            let bones_at = |time: f32| skeleton.world_transforms(&animation.sample_skeleton(skeleton, time));
            let farthest = bones_at(0.0).iter().zip(bones_at(JUMP_SECONDS)).map(|(first, next)| (0..3).map(|axis| (next.translation[axis] - first.translation[axis]).powi(2)).sum::<f32>().sqrt()).fold(0.0, f32::max);
            checked += 1;
            if farthest > LARGEST_JUMP {
                jumping.push((vnum, clip.animation_path.clone(), farthest));
            }
        }
    }
    assert!(checked > 100, "{checked}");
    assert!(jumping.is_empty(), "{jumping:?}");
}

/// Mount 20601 sinks 16 cm in its second wait, so its list keeps only the first one (user decision, 2026-12-24).
/// Skipped where the pack of the winter sets is missing (the original client has no such pack).
#[test]
fn the_crystal_angel_mount_has_one_wait() {
    let directory = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/client/pack"));
    if !directory.join("hyunasf_costumes.nid").is_file() {
        return;
    }
    let packs = PackCollection::open(directory).unwrap();
    let mut catalog = ActorCatalog::load(&packs);
    let waits: Vec<String> = catalog.mount(&packs, 20_601).unwrap().motions.wait.0.iter().map(|(clip, _)| clip.animation_path.clone()).collect();
    assert_eq!(waits, ["d:/ymir work/npc/ivan_christmas2026_mounts/ivan_ch2026_mount2/wait.gr2"]);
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
        let paths = |motions: &ActorMotions| [&motions.wait, &motions.run, &motions.dead].map(|variants| variants.first().unwrap_or_else(|| panic!("{race:?} lacks a motion")).animation_path.clone());
        assert!(paths(&riding).iter().all(|path| path.contains("horse")), "{race:?}: {:?}", paths(&riding));
        assert!(!paths(&on_foot).iter().any(|path| path.contains("horse")), "{race:?}: {:?}", paths(&on_foot));
    }
}

/// Where the motions of a skill lie: its number in the race's motion table, and how far apart its grades are.
const ARROW_SKILL_MOTIONS: [(u32, u16); 4] = [(46, 16), (47, 17), (48, 18), (50, 20)];
const SPARK_SKILL_MOTION: u16 = 21;
const SKILL_GRADES: u16 = 4;
const MOTIONS_PER_SKILL_GRADE: u16 = 25;

#[test]
fn an_archer_shoots_its_plain_attack_and_its_arrow_skills_and_swings_the_spark() {
    let directory = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/client/pack"));
    if !directory.join("Index").is_file() {
        return;
    }
    let packs = PackCollection::open(directory).unwrap();
    let mut catalog = ActorCatalog::load(&packs);
    const BOW: u32 = 2000;
    for race in [PlayerRace::AssassinFemale, PlayerRace::AssassinMale] {
        for is_riding in [false, true] {
            let motions = catalog.player_look(&packs, race.vnum(), [0, BOW, 0, 0, 0], is_riding).unwrap().motions.clone();
            assert_eq!(motions.attacks.len(), 1, "{race:?}: a bow has one shot and no combo");
            assert_eq!(motions.attacks[0].clip.shot_times_seconds.len(), 1, "{race:?}: one arrow leaves the string");
        }
        let motions = catalog.player_look(&packs, race.vnum(), [0, BOW, 0, 0, 0], false).unwrap().motions.clone();
        let skill_clip = |index: u16, grade: u16| motions.attack(AttackMotion::Skill(motion_name::SKILL + index + grade * MOTIONS_PER_SKILL_GRADE), 0).map(|attack| attack.clip.clone()).unwrap_or_else(|| panic!("{race:?} lacks the motion {index} of grade {grade}"));
        for grade in 0..SKILL_GRADES {
            // The server takes these from a shot only, and the last one from a hit only.
            for (vnum, index) in ARROW_SKILL_MOTIONS {
                let clip = skill_clip(index, grade);
                assert!(clip.hit_times_seconds.is_empty() && !clip.shot_times_seconds.is_empty(), "{race:?}: skill {vnum} of grade {grade}");
                // The repeated shot (46) goes through its shot as often as it is asked to, seven times by its script.
                let shot_time = clip.shot_times_seconds[0];
                let shots_with = |pass_count: u8| clip.motion_loop(pass_count).moments_of(shot_time).count();
                assert_eq!(shots_with(0), if vnum == 46 { 7 } else { 1 }, "{race:?}: skill {vnum} of grade {grade}");
                assert!(vnum != 46 || shots_with(3) == 3, "{race:?}: skill {vnum} of grade {grade}");
            }
            let spark = skill_clip(SPARK_SKILL_MOTION, grade);
            assert!(!spark.hit_times_seconds.is_empty() && spark.shot_times_seconds.is_empty(), "{race:?}: the spark of grade {grade}");
        }
    }
}

#[test]
fn a_roll_picks_a_variant_by_its_share() {
    let registration = |file: &str, percentage| MotionRegistration { mode: MotionMode::General, name: motion_name::WAIT, motion_file: file.to_string(), percentage };
    let registrations = [registration("wait.msa", 70), registration("wait_1.msa", 20), registration("missing.msa", 5)];
    let motions = ActorMotions::from_registrations(&registrations, MotionMode::General, &[], false, |path| (path != "missing.msa").then(|| motion(&path.replace(".msa", ".gr2"), "")));
    let picked = |roll| motions.wait.pick(roll).unwrap().animation_path.as_str();
    assert_eq!([0, 69, 70, 89, 90, 99].map(picked), ["wait.gr2", "wait.gr2", "wait_1.gr2", "wait_1.gr2", "wait.gr2", "wait.gr2"]);
    assert!(MotionVariants::default().pick(0).is_none());
}

#[test]
fn an_actor_told_to_walk_walks_unless_it_has_no_walk() {
    let registration = |name, file: &str| MotionRegistration { mode: MotionMode::General, name, motion_file: file.to_string(), percentage: 100 };
    let motions_of = |registrations: &[MotionRegistration]| ActorMotions::from_registrations(registrations, MotionMode::General, &[], false, |path| Some(motion(&path.replace(".msa", ".gr2"), "")));
    let both = motions_of(&[registration(motion_name::WALK, "walk.msa"), registration(motion_name::RUN, "run.msa")]);
    assert_eq!((both.walking().first().unwrap().animation_path.as_str(), both.moving().first().unwrap().animation_path.as_str()), ("walk.gr2", "run.gr2"));
    let runner = motions_of(&[registration(motion_name::RUN, "run.msa")]);
    assert_eq!(runner.walking().first().unwrap().animation_path, "run.gr2");
}

/// Somebody in an outfit and wings that holds two daggers.
fn dressed_appearance() -> CharacterAppearance {
    let weapon = WeaponAppearance { item_vnum: 57577, weapon_type: None, hand_bones: vec!["equip_right", "equip_left"], models: Vec::new(), specular_power: 0.0 };
    CharacterAppearance { body: None, hair: None, weapon: Some(weapon), sash: None, sash_item_vnum: Some(690_001), motion_mode: MotionMode::General, unresolved: Vec::new() }
}

fn glows(appearance: &CharacterAppearance, armor_part: u32, table: &[u8]) -> Vec<(String, String)> {
    shines_of(appearance, armor_part, &EquipmentShineTable::parse(table)).iter().map(|shine| (shine.effect_file.to_string(), shine.bone_name.to_string())).collect()
}

fn glow(effect_file: &str, bone_name: &str) -> (String, String) {
    (effect_file.to_string(), bone_name.to_string())
}

#[test]
fn a_glowing_weapon_glows_in_every_hand_that_holds_it_even_without_a_model() {
    let table = b"57577\t\"d:/effect/dagger_glow.mse\"\r\n";
    assert_eq!(glows(&dressed_appearance(), 0, table), [glow("d:/effect/dagger_glow.mse", "equip_right"), glow("d:/effect/dagger_glow.mse", "equip_left")]);
    let other_weapon = WeaponAppearance { item_vnum: 1000, ..dressed_appearance().weapon.unwrap() };
    assert!(glows(&CharacterAppearance { weapon: Some(other_weapon), ..dressed_appearance() }, 0, table).is_empty(), "a weapon the table does not name does not glow");
}

#[test]
fn an_outfit_and_wings_glow_on_the_body_unless_the_table_names_another_bone() {
    let table = b"600100\t\"d:/effect/costume_glow.mse\"\r\n690001\t\"d:/effect/wings.mse\"\t\"Bip01 Spine2\"\r\n690002\t\"d:/effect/other_wings.mse\"\r\n";
    assert_eq!(glows(&dressed_appearance(), 600_100, table), [glow("d:/effect/costume_glow.mse", "Bip01"), glow("d:/effect/wings.mse", "Bip01 Spine2")]);
    assert_eq!(glows(&CharacterAppearance { sash_item_vnum: Some(690_002), ..dressed_appearance() }, 0, table), [glow("d:/effect/other_wings.mse", "Bip01")]);
    assert!(glows(&CharacterAppearance { sash_item_vnum: None, ..dressed_appearance() }, 0, table).is_empty(), "wings the outfit hides do not glow");
}

/// The script of a motion with one effect event.
fn effect_of(event: &str) -> Option<MotionEffect> {
    let script = format!("ScriptType MotionData\r\nMotionFileName \"skill.gr2\"\r\nMotionDuration 1.0\r\nGroup MotionEventData\r\n{{\r\n    MotionEventDataCount 1\r\n    Group Event00\r\n    {{\r\n        StartingTime 0.25\r\n        EffectFileName \"D:\\Ymir Work\\Aura.mse\"\r\n        EffectPosition 1.0 2.0 3.0\r\n{event}\r\n    }}\r\n}}\r\n");
    MotionClip::from_motion_data(&MotionData::parse(script.as_bytes()).unwrap()).effects.pop()
}

#[test]
fn a_motion_shows_its_effects_where_its_script_says() {
    let offset = Vec3::new(1.0, 2.0, 3.0);
    let place_of = |event: &str| effect_of(event).expect("the event shows an effect").place;
    let on_a_hand = "MotionEventType 1\r\nAttachingBoneName \"Bip01 L Hand\"\r\nAttachingEnable";
    assert_eq!(place_of(&format!("{on_a_hand} 1\r\nFollowingEnable 1")), MotionEffectPlace::OnActor { bone_name: "Bip01 L Hand".into(), offset });
    assert_eq!(place_of(&format!("{on_a_hand} 1")), MotionEffectPlace::WhereBoneIs { bone_name: "Bip01 L Hand".into(), offset });
    assert_eq!(place_of(&format!("{on_a_hand} 0")), MotionEffectPlace::OnActor { bone_name: "".into(), offset }, "the bone counts only for an effect that is attached");
    assert_eq!(place_of(&format!("{on_a_hand} 1\r\nFollowingEnable 1\r\nIndependentFlag 1")), MotionEffectPlace::WhereActorStands { offset });
    assert_eq!(place_of("MotionEventType 10\r\nFollowingEnable 1"), MotionEffectPlace::OnTarget { offset });
    assert_eq!(place_of("MotionEventType 10"), MotionEffectPlace::WhereTargetIs { offset });
    assert_eq!(effect_of("MotionEventType 10\r\nFishingEffectFlag 1"), None);
    let effect = effect_of("MotionEventType 10").unwrap();
    assert_eq!((effect.time_seconds, &*effect.effect_file), (0.25, "d:/ymir work/aura.mse"));
}

/// The four grades of the skills 61, 62 and 63 of a sura: the motions 51, 52 and 53, and those 25, 50 and 75 further.
const SURA_SKILL_MOTIONS: [u16; 3] = [1, 2, 3];

#[test]
fn every_effect_of_a_skill_is_in_the_packs_and_comes_to_an_end() {
    let directory = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../data/client/pack"));
    if !directory.join("Index").is_file() {
        return;
    }
    let packs = PackCollection::open(directory).unwrap();
    let mut catalog = ActorCatalog::load(&packs);
    const SWORD: u32 = 10;
    let mut effect_files = std::collections::BTreeSet::new();
    for race in (0..8).filter_map(PlayerRace::from_vnum) {
        let motions = catalog.player_look(&packs, race.vnum(), [0, SWORD, 0, 0, 0], false).unwrap().motions.clone();
        effect_files.extend(motions.skills.iter().flat_map(|skill| &skill.clip.effects).map(|effect| Arc::clone(&effect.effect_file)));
        if race.job() == hyunasf_assets::formats::motion::player_motion_table::PlayerJob::Sura {
            for index in SURA_SKILL_MOTIONS {
                let files_of_grades: std::collections::BTreeSet<Arc<str>> = (0..SKILL_GRADES).map(|grade| {
                    let skill = motions.attack(AttackMotion::Skill(motion_name::SKILL + index + grade * MOTIONS_PER_SKILL_GRADE), 0).unwrap_or_else(|| panic!("{race:?} lacks the motion {index} of grade {grade}"));
                    Arc::clone(&skill.clip.effects[0].effect_file)
                }).collect();
                assert_eq!(files_of_grades.len(), usize::from(SKILL_GRADES), "{race:?}: every grade of the motion {index} has its own effect");
            }
        }
    }
    assert!(effect_files.len() > 100, "{} effects", effect_files.len());
    for effect_file in effect_files {
        let bytes = packs.read(&effect_file).unwrap_or_else(|error| panic!("{effect_file}: {error:#}"));
        let data = EffectData::parse(&bytes, &effect_file).unwrap_or_else(|error| panic!("{effect_file}: {error}"));
        let mut instance = EffectInstance::new(Arc::new(data), 1);
        // A looping effect would stay on the actor for ever.
        let is_over = (0..600).any(|_| {
            instance.advance(0.05, glam::Mat4::IDENTITY);
            instance.is_over()
        });
        assert!(is_over, "{effect_file} does not end");
    }
}
