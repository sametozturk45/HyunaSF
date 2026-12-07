//! Unit tests of `src/shared/assets/src/formats/motion/race_table.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn vnums_and_recoloured_variants() {
    let table = RaceTable::parse(b"0\twolf_gray \twolf\r\n101\tstray_dog\r\n104\tWolf_Gray\r\n20001\tgeneral\r\nbroken\r\n0\tlonely\r\n");
    assert_eq!(table.len(), 3);
    assert_eq!(table.race_name(101), Some("stray_dog"));
    assert_eq!(table.race_description_candidates(101)[0], "d:/ymir work/monster/stray_dog/stray_dog.msm");
    assert_eq!(table.race_description_candidates(104)[0], "d:/ymir work/monster/wolf/wolf_gray.msm");
    assert_eq!(table.race_description_candidates(20001)[0], "d:/ymir work/npc/general/general.msm");
    assert!(table.race_description_candidates(20001).contains(&"season1/npc/general/shape.msm".to_string()));
    assert_eq!(table.race_file_locations(101)[0].directory, "d:/ymir work/monster/stray_dog/");
    assert!(table.race_description_candidates(5).is_empty());
}

#[test]
fn base_folders_follow_the_client_order() {
    assert_eq!(race_base_directories(101)[0], MONSTER);
    assert_eq!(race_base_directories(2091)[0], MONSTER2);
    assert_eq!(race_base_directories(1500)[0], MONSTER2);
    assert_eq!(race_base_directories(8001)[0], MONSTER, "metin stones");
    assert_eq!(race_base_directories(8507)[0], MONSTER2);
    assert_eq!(race_base_directories(14_001)[0], GUILD);
    assert_eq!(race_base_directories(20_043)[0], GUILD);
    assert_eq!(race_base_directories(20_240)[0], NPC_MOUNT);
    assert_eq!(race_base_directories(34_030)[0], NPC_PET);
    assert_eq!(race_base_directories(30_000)[0], NPC2);
    let local = RaceTable::parse(b"7\t#d:/x/\r\n");
    assert_eq!(local.race_file_locations(7), [RaceFileLocation { directory: "d:/x/".to_owned(), description_file: "d:/x/shape.msm".to_owned() }]);
}
