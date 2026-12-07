//! Unit tests of `src/shared/assets/src/formats/motion/race_data.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::formats::motion::attack_data::AttachedThing;

const WARRIOR: &str = "ScriptType RaceDataScript\nBaseModelFileName \"d:/ymir work/pc/warrior/warrior_novice.GR2\"\nSmokeFileName 0 \"smoke.mse\"\nGroup ShapeData\n{\nPathName \"d:/ymir work/pc/warrior/\"\nShapeDataCount 3\nGroup ShapeData00\n{\nShapeIndex 0\nModel \"warrior_novice.gr2\"\nSourceSkin \"a.dds\"\nTargetSkin \"b.dds\"\nSourceSkin2 \"c.dds\"\nTargetSkin2 \"d.dds\"\nSourceSkin10 \"x.dds\"\nTargetSkin10 \"y.dds\"\n}\nGroup ShapeData02\n{\nSpecialPath \"d:/costume/\"\nShapeIndex 5\nModel \"robe.gr2\"\n}\n}\nGroup HairData\n{\nPathName \"d:/hair/\"\nHairDataCount 999\nGroup HairData00\n{\nHairIndex 1\nModel \"h.gr2\"\nSourceSkin \"h.dds\"\nTargetSkin \"h_white.dds\"\n}\n}\nGroup AttachingData\n{\nAttachingDataCount 1\nGroup AttachingData00\n{\nAttachingDataType 1\nisAttaching 0\nAttachingModelIndex 0\nAttachingBoneName \"\"\nCollisionType 0\nSphereDataCount 0\n}\n}\n";

#[test]
fn a_player_race_is_read() {
    let race = RaceData::parse(WARRIOR.as_bytes()).unwrap();
    assert_eq!(race.base_model_file.as_deref(), Some("d:/ymir work/pc/warrior/warrior_novice.GR2"));
    assert_eq!(race.motion_list_file_name, "motlist.txt");
    assert_eq!(race.smoke_effects, [(0, "smoke.mse".to_owned())]);
    assert_eq!(race.shapes.len(), 2, "ShapeData01 is missing and skipped");
    let novice = race.shape(0).unwrap();
    assert_eq!(novice.model_file, "d:/ymir work/pc/warrior/warrior_novice.gr2");
    assert_eq!(novice.skins.len(), 2, "SourceSkin10 is beyond the client's 2..=9");
    assert_eq!(novice.skins[1].target, "d:/ymir work/pc/warrior/d.dds");
    assert_eq!(race.shape(5).unwrap().model_file, "d:/costume/robe.gr2");
    assert_eq!(race.hair(1).unwrap().skin.target, "d:/hair/h_white.dds");
    assert!(matches!(race.attaching_data[0].thing, AttachedThing::Collision(_)));
}

#[test]
fn broken_lists_fail_like_the_client() {
    assert!(RaceData::parse(b"SmokeFileName 0\n").is_err());
    assert!(RaceData::parse(b"SmokeFileName 4 \"a.mse\"\n").is_err());
    assert!(RaceData::parse(b"Group AttachingData\n{\nAttachingDataCount 1\n}\n").is_err());
    let empty = RaceData::parse(b"ScriptType ItemDataScript\nModelFileName \"\"\n").unwrap();
    assert_eq!(empty.base_model_file, None);
    assert!(empty.shapes.is_empty());
}
