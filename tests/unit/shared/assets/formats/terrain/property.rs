//! Unit tests of `src/shared/assets/src/formats/terrain/property.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_building_is_read() {
    let property = ObjectProperty::parse(b"YPRT\r\n31326565\r\npropertyname\t\t\"house\"\r\npropertytype\t\t\"Building\"\r\nbuildingfile\t\t\"d:/ymir work/zone/b/obj/house.gr2\"\r\nshadowflag\t\t\"0\"\r\n").unwrap();
    assert_eq!(property.crc, 31_326_565);
    assert_eq!(property.name, "house");
    assert_eq!(property.kind, PropertyKind::Building { building_file: "d:/ymir work/zone/b/obj/house.gr2".to_owned(), casts_shadow: false });
    assert_eq!(property.main_file(), Some("d:/ymir work/zone/b/obj/house.gr2"));
    assert_eq!(property.tokens("shadowflag").unwrap(), ["0"]);
}

#[test]
fn every_kind_is_recognised() {
    let tree = ObjectProperty::parse(b"YPRT\r\n2293772607\r\npropertytype \"Tree\"\r\ntreefile \"a.spt\"\r\ntreesize \"1000.0\"\r\ntreevariance \"0.5\"\r\n").unwrap();
    assert_eq!(tree.crc, 2_293_772_607);
    assert_eq!(tree.kind, PropertyKind::Tree { tree_file: "a.spt".to_owned(), size: 1000.0, variance: 0.5 });
    let sound = ObjectProperty::parse(b"YPRT\r\n1\r\npropertytype \"Ambience\"\r\nplaytype \"step\"\r\nplayinterval \"5\"\r\nplayintervalvariation \"1\"\r\nmaxvolumeareapercentage \"0.3\"\r\nambiencesoundvector \"a.wav\" \"b.wav\"\r\n").unwrap();
    assert!(matches!(&sound.kind, PropertyKind::Ambience { sound_files, .. } if sound_files.len() == 2));
    assert_eq!(sound.main_file(), None);
    let effect = ObjectProperty::parse(b"YPRT\r\n1\r\npropertytype \"Effect\"\r\neffectfile \"fire.mse\"\r\n").unwrap();
    assert_eq!(effect.main_file(), Some("fire.mse"));
    let block = ObjectProperty::parse(b"YPRT\r\n1\r\npropertytype \"DungeonBlock\"\r\ndungeonblockfile \"room.gr2\"\r\n").unwrap();
    assert_eq!(block.main_file(), Some("room.gr2"));
    let incomplete = ObjectProperty::parse(b"YPRT\r\n1\r\npropertytype \"Tree\"\r\ntreefile \"a.spt\"\r\n").unwrap();
    assert_eq!(incomplete.kind, PropertyKind::Unknown { property_type: "Tree".to_owned() });
}

#[test]
fn broken_files_are_errors() {
    assert!(ObjectProperty::parse(b"YPRX\r\n1\r\n").is_err());
    assert!(ObjectProperty::parse(b"YPRT1\r\n").is_err());
    assert!(ObjectProperty::parse(b"YPRT\r\n1\r\npropertyname \"x\"\r\n").is_err());
    assert!(ObjectProperty::parse(b"").is_err());
}
