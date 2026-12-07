//! Unit tests of `src/shared/assets/src/formats/motion/motion_data.rs`; compiled into that module as its `tests` child.

use super::*;

const COMBO: &str = "ScriptType MotionData\nMotionFileName \"D:\\Ymir Work\\pc\\a\\combo_01.GR2\"\nMotionDuration 1.0\nAccumulation 0.00\t-88.08\t0.00\n\nGroup ComboInputData\n{\n PreInputTime 0.28\n DirectInputTime 0.73\n InputLimitTime 0.81\n LinkTime 0.1\n}\nGroup LoopData\n{\n LoopStartTime 0.1\n LoopEndTime 0.5\n}\nGroup MotionEventData\n{\n MotionEventDataCount 3\n Group Event00\n {\n  MotionEventType 1\n  StartingTime 0.2\n  AttachingEnable 1\n  AttachingBoneName \"Bip01\"\n  EffectFileName \"d:/ymir work/effect/a.mse\"\n  EffectPosition 1 2 3\n }\n Group Event01\n {\n  MotionEventType 2\n  StartingTime 0.5\n  DuringTime 0.3\n  Power 20\n }\n Group Event02\n {\n  MotionEventType 6\n  StartingTime 0.6\n  AttachingEnable 0\n  FlyFileName \"arrow.msf\"\n  FlyPosition 0 0 100\n }\n}\n";

#[test]
fn a_combo_motion_is_read() {
    let motion = MotionData::parse(COMBO.as_bytes()).unwrap();
    assert_eq!(motion.animation_path(), "d:/ymir work/pc/a/combo_01.gr2");
    assert_eq!(motion.duration, 1.0);
    assert_eq!(motion.accumulation, Some([0.0, -88.08, 0.0]));
    assert_eq!(motion.combo_input.unwrap().next_combo_time, 0.73);
    assert_eq!(motion.loop_data.unwrap().loop_count, -1);
    assert!(!motion.is_attacking());
    assert_eq!(motion.events.len(), 3);
    let effect = &motion.events[0];
    assert_eq!(effect.type_number(), 1);
    assert!(!effect.incomplete);
    assert_eq!(effect.frame(240.0), 48);
    assert!(matches!(&effect.kind, MotionEventKind::Effect { bone_name, is_attaching: true, position: [1.0, 2.0, 3.0], .. } if bone_name == "Bip01"));
    assert_eq!(motion.events[1].kind, MotionEventKind::ScreenWaving { duration: 0.3, power: 20, affecting_range: 0 });
    let fly = &motion.events[2];
    assert!(fly.incomplete, "AttachingBoneName is missing");
    assert!(matches!(&fly.kind, MotionEventKind::Fly { fly_file, .. } if fly_file == "arrow.msf"));
}

#[test]
fn failures_follow_the_client() {
    assert!(MotionData::parse(b"MotionDuration 1\n").is_err());
    assert!(MotionData::parse(b"MotionFileName \"a.gr2\"\nMotionDuration 1\nAccumulation 1 2\n").is_err());
    assert!(MotionData::parse(b"MotionFileName \"a.gr2\"\nMotionDuration 1\nGroup MotionEventData\n{\nMotionEventDataCount 2\nGroup Event00\n{\nMotionEventType 7\nStartingTime 0\n}\n}\n").is_err(), "Event01 is missing");
    assert!(MotionData::parse(b"MotionFileName \"a.gr2\"\nMotionDuration 1\nGroup MotionEventData\n{\nMotionEventDataCount 1\nGroup Event00\n{\nMotionEventType 13\nStartingTime 0\n}\n}\n").is_err(), "unknown event type");
    let without_count = MotionData::parse(b"MotionFileName \"a.gr2\"\nMotionDuration 1\nGroup MotionEventData\n{\nGroup Event00\n{\nMotionEventType 7\nStartingTime 0\n}\n}\n").unwrap();
    assert!(without_count.events.is_empty());
}

#[test]
fn sound_scripts_live_under_sound() {
    assert_eq!(sound_script_path_for_motion("d:/ymir work/pc/warrior/onehand_sword/combo_01.msa").as_deref(), Some("sound/pc/warrior/onehand_sword/combo_01.mss"));
    assert_eq!(sound_script_path_for_motion("D:\\Ymir Work\\monster\\wolf\\00.msa").as_deref(), Some("sound/monster/wolf/00.mss"));
    assert_eq!(sound_script_path_for_motion("a.msa"), None);
}
