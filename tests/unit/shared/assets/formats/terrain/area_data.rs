//! Unit tests of `src/shared/assets/src/formats/terrain/area_data.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn rotations_are_read_like_the_client() {
    assert_eq!(ObjectRotation::parse_like_client("0.000000#0.000000#98.000000"), ObjectRotation { yaw: 0.0, pitch: 0.0, roll: 98.0 });
    assert_eq!(ObjectRotation::parse_like_client("12.500000#-3.000000#7.9"), ObjectRotation { yaw: 12.0, pitch: -3.0, roll: 7.0 });
    assert_eq!(ObjectRotation::parse_like_client("15#0#0").yaw, 1.0);
    assert_eq!(ObjectRotation::parse_like_client("270.000000"), ObjectRotation { yaw: 0.0, pitch: 0.0, roll: 270.0 });
    assert_eq!(ObjectRotation::parse_like_client("10.0#20.0"), ObjectRotation { yaw: 10.0, pitch: 20.0, roll: 10.0 });
}

#[test]
fn objects_are_read_in_index_order() {
    let text = b"AreaDataFile\r\n\r\nStart Object001\r\n    1.5 -2.5 3.0\r\n    2293772607\r\n    0.000000#0.000000#90.000000\r\n    31.000000\r\n    4 300\r\nEnd Object\r\nStart Object000\r\n    10 -20 30\r\n    5\r\nEnd Object\r\nStart Object002\r\n    0 0 0\r\n    6\r\nEnd Object\r\nStart Object003\r\n 1 2\r\nEnd Object\r\n\r\nObjectCount 2\r\n";
    let area = AreaData::parse(text).unwrap();
    assert_eq!(area.objects.len(), 2, "Object002 is past ObjectCount");
    let first = &area.objects[0];
    assert_eq!((first.index, first.position, first.property_crc), (0, [10.0, -20.0, 30.0], 5));
    assert_eq!(first.rotation, ObjectRotation::default());
    let second = &area.objects[1];
    assert_eq!(second.property_crc, 2_293_772_607);
    assert_eq!(second.rotation.roll, 90.0);
    assert_eq!(second.placed_position(), [1.5, -2.5, 34.0]);
    assert_eq!(second.portal_ids, [4, 44]);
}

#[test]
fn short_entries_are_skipped_and_counted() {
    let area = AreaData::parse(b"AreaDataFile\nStart Object000\n1 2 3\nEnd\nStart Object001\n1 2 3 4\nEnd\nObjectCount 4000000000\n").unwrap();
    assert_eq!((area.objects.len(), area.skipped_entry_count), (1, 1));
}

#[test]
fn broken_area_files_are_errors() {
    assert!(AreaData::parse(b"ObjectCount 0\n").is_err());
    assert!(AreaData::parse(b"AreaDataFile\n").is_err());
    assert_eq!(AreaData::parse(b"AreaDataFile\nObjectCount 0\n").unwrap().objects.len(), 0);
    assert!(AreaAmbience::parse(b"AreaDataFile\nObjectCount 0\n").is_err());
}

#[test]
fn sound_sources_are_read() {
    let text = b"AreaAmbienceDataFile\r\n\r\nStart Object000\r\n    36778.312500 -43421.679688 14926.419922\r\n    2293772607\r\n    10000\r\n    0.300000\r\nEnd Object\r\nStart Object001\r\n    1 2 3\r\n    7\r\n    4639\r\nEnd Object\r\nStart Object002\r\n 1 2 3 4\r\nEnd Object\r\n\r\nObjectCount 3\r\n";
    let ambience = AreaAmbience::parse(text).unwrap();
    assert_eq!((ambience.sources.len(), ambience.skipped_entry_count), (2, 1));
    let first = &ambience.sources[0];
    assert_eq!(first.property_crc, 2_293_772_607);
    assert_eq!(first.range, 10_000);
    assert!((first.maximum_volume_area_percentage - 0.3).abs() < 1e-6);
    assert_eq!(ambience.sources[1].maximum_volume_area_percentage, 0.0);
}

#[test]
fn area_properties_are_read() {
    let property = AreaProperty::parse(b"ScriptType AreaProperty\r\n\r\nAreaName \"\"\r\n\r\nNumWater 2\r\n").unwrap();
    assert_eq!(property.area_name, "");
    assert_eq!(property.water_count, Some(2));
    assert!(AreaProperty::parse(b"ScriptType AreaProperty\n").is_err());
    assert!(AreaProperty::parse(b"ScriptType MapSetting\nAreaName x\n").is_err());
}
