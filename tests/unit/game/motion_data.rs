//! Unit tests of `src/game/src/motion_data.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_motion_file_gives_duration_and_accumulation() {
    let text = "ScriptType               MotionData\r\n\r\nMotionFileName           \"d:/ymir work/monster/wolf/03.gr2\"\r\nMotionDuration           0.600000\r\nAccumulation             0.00\t-255.45\t0.00\r\n";
    assert_eq!(parse_motion_file(text), Some(MotionFile { duration: 0.6, accumulation_y: -255.45 }));
    assert_eq!(parse_motion_file("Accumulation 0 -5 0"), None, "no duration, no motion");
}

#[test]
fn the_motion_list_names_the_files() {
    let list = "GENERAL WAIT 00.msa 65\nGENERAL RUN 03.msa 100\nGENERAL NORMAL_ATTACK 20.msa 50\nGENERAL NORMAL_ATTACK1 20_1.msa 50\n";
    assert_eq!(motion_file_name(list, "RUN").as_deref(), Some("03.msa"));
    assert_eq!(motion_file_name(list, "NORMAL_ATTACK").as_deref(), Some("20.msa"), "the exact name, not NORMAL_ATTACK1");
    assert_eq!(motion_file_name(list, "WALK"), None);
}

#[test]
fn durations_scale_with_the_speed_like_the_original() {
    assert_eq!(calculate_duration(100, 2_000), 2_000);
    assert_eq!(calculate_duration(200, 2_000), 1_000, "twice as fast");
    assert_eq!(calculate_duration(50, 2_000), 3_000, "slower: 150 percent of the time");
}

#[test]
fn a_folder_gives_the_real_running_speed() {
    let folder = std::env::temp_dir().join(format!("hyunasf-motion-{}", std::process::id())).join("monster").join("wolf");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("motlist.txt"), "GENERAL RUN 03.msa 100\nGENERAL NORMAL_ATTACK 20.msa 50\n").unwrap();
    std::fs::write(folder.join("03.msa"), "MotionDuration 0.6\nAccumulation 0 -255.45 0\n").unwrap();
    std::fs::write(folder.join("20.msa"), "MotionDuration 1.0\n").unwrap();
    let motion = load_folder(&folder).expect("usable motion");
    assert!((motion.run_speed - 425.75).abs() < 0.01, "{}", motion.run_speed);
    assert_eq!(motion.attack_duration_ms, 1_000);
    assert_eq!(load_folder(&folder.join("missing")), None);
    std::fs::remove_dir_all(folder.parent().unwrap().parent().unwrap()).unwrap();
}
