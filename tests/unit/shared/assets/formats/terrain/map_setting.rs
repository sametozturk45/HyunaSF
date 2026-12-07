//! Unit tests of `src/shared/assets/src/formats/terrain/map_setting.rs`; compiled into that module as its `tests` child.

use super::*;

const SAMPLE: &[u8] = b"ScriptType\tMapSetting\r\n\r\nCellScale\t200\r\nHeightScale\t0.500000\r\n\r\nViewRadius\t128\r\n\r\nMapSize\t4\t5\r\nBasePosition\t409600\t896000\r\nTextureSet\ttextureset\\texturi_vlad.txt\r\nEnvironment\tcerapus4.msenv\r\n";

#[test]
fn a_full_setting_is_read() {
    let setting = MapSetting::parse(SAMPLE).unwrap();
    assert_eq!(setting.cell_scale, 200);
    assert_eq!(setting.height_scale, 0.5);
    assert_eq!(setting.view_radius, 128);
    assert_eq!((setting.block_count_x, setting.block_count_y), (4, 5));
    assert_eq!(setting.world_size(), (102_400, 128_000));
    assert_eq!(setting.base_position, (409_600, 896_000));
    assert_eq!(setting.texture_set_pack_path(), "textureset\\texturi_vlad.txt");
    assert_eq!(setting.environment_name.as_deref(), Some("cerapus4.msenv"));
    assert!(setting.terrain_visible);
    assert_eq!(setting.environment_path_candidates("metin2_map_a1"), ["metin2_map_a1\\cerapus4.msenv", "d:/ymir work/environment/cerapus4.msenv"]);
}

#[test]
fn texture_set_paths_follow_the_client_rule() {
    let mut setting = MapSetting::parse(SAMPLE).unwrap();
    setting.texture_set_name = "metin2_a1.txt".to_owned();
    assert_eq!(setting.texture_set_pack_path(), "textureset\\metin2_a1.txt");
    setting.texture_set_name = "snow.txt".to_owned();
    assert_eq!(setting.texture_set_pack_path(), "snow.txt");
}

#[test]
fn missing_environment_falls_back_to_the_map_suffix() {
    let setting = MapSetting::parse(b"ScriptType MapSetting\nCellScale 200\nHeightScale 0.5\nViewRadius 1\nMapSize 1 1\nTextureSet\nTerrainVisible 0\n").unwrap();
    assert_eq!(setting.texture_set_name, "");
    assert_eq!(setting.base_position, (0, 0));
    assert!(!setting.terrain_visible);
    assert_eq!(setting.environment_path_candidates("map_a2"), ["d:/ymir work/environment/a2.msenv"]);
}

#[test]
fn broken_settings_are_errors() {
    assert!(MapSetting::parse(b"ScriptType Other\nCellScale 200\nHeightScale 0.5\nViewRadius 1\nMapSize 1 1\nTextureSet x\n").is_err());
    assert!(MapSetting::parse(b"ScriptType MapSetting\nCellScale 200\nHeightScale 0.5\nViewRadius 0\nMapSize 1 1\nTextureSet x\n").is_err());
    assert!(MapSetting::parse(b"ScriptType MapSetting\nCellScale 200\nHeightScale 0.5\nViewRadius 1\nMapSize 0 1\nTextureSet x\n").is_err());
    assert!(MapSetting::parse(b"ScriptType MapSetting\nCellScale 200\nHeightScale 0.5\nViewRadius 1\nMapSize 257 1\nTextureSet x\n").is_err());
    assert!(MapSetting::parse(b"ScriptType MapSetting\nCellScale 200\nHeightScale 0.5\nViewRadius 1\nMapSize 1 1\n").is_err());
    assert!(MapSetting::parse(b"ScriptType MapSetting\nCellScale 200\nHeightScale 0.5\nViewRadius\nMapSize 1 1\nTextureSet x\n").is_err());
}

#[test]
fn map_properties_are_read() {
    let property = MapProperty::parse(b"ScriptType MapProperty\r\n\r\nMapType \"Outdoor\"\r\n\r\n").unwrap();
    assert_eq!(property.kind, MapKind::Outdoor);
    assert_eq!(property.parent_map_name, None);
    let copied = MapProperty::parse(b"ScriptType MapProperty\nMapType \"Indoor\"\nParentMapName \"metin2_map_a1\"\n").unwrap();
    assert_eq!(copied.kind, MapKind::Indoor);
    assert_eq!(copied.parent_map_name.as_deref(), Some("metin2_map_a1"));
    assert_eq!(MapProperty::parse(b"ScriptType MapProperty\nMapType Cave\n").unwrap().kind, MapKind::Unknown);
    assert!(MapProperty::parse(b"ScriptType Other\nMapType Outdoor\n").is_err());
    assert!(MapProperty::parse(b"ScriptType MapProperty\n").is_err());
}
