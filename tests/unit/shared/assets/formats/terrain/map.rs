//! Unit tests of `src/shared/assets/src/formats/terrain/map.rs`; compiled into that module as its `tests` child.

use std::collections::HashMap;

use super::*;
use crate::formats::terrain::attribute_map::{ATTRIBUTE_MAP_MAGIC, ATTRIBUTE_SIDE};
use crate::formats::terrain::height_map::RAW_SIDE as HEIGHT_RAW_SIDE;
use crate::formats::terrain::water_map::{NO_WATER, WATER_MAP_MAGIC, WATER_SIDE};

/// A 2 x 1 map: block (0, 0) slopes up along x, block (1, 0) is flat at raw 1000 with water and a blocked tile.
fn sample_files() -> HashMap<String, Vec<u8>> {
    let mut files = HashMap::new();
    let mut put = |path: &str, data: Vec<u8>| files.insert(path.to_owned(), data);
    put("test_map/mapproperty.txt", b"ScriptType MapProperty\nMapType \"Outdoor\"\n".to_vec());
    put("test_map/setting.txt", b"ScriptType MapSetting\nCellScale 200\nHeightScale 0.5\nViewRadius 128\nMapSize 2 1\nBasePosition 1000 2000\nTextureSet textureset\\test.txt\nEnvironment test.msenv\n".to_vec());
    put("textureset\\test.txt", b"TextureSet\nTextureCount 1\nStart Texture001\n\"a.dds\" 1 1 0 0 0 0 0\nEnd\n".to_vec());
    put("d:/ymir work/environment/test.msenv", b"Group Fog\n{\n Enable 1\n}\n".to_vec());
    for block in ["000000", "001000"] {
        put(&format!("test_map/{block}/areaproperty.txt"), b"ScriptType AreaProperty\nAreaName \"\"\n".to_vec());
        put(&format!("test_map/{block}/areadata.txt"), b"AreaDataFile\nStart Object000\n1 -2 3\n77\nEnd\nObjectCount 1\n".to_vec());
    }
    let slope: Vec<u8> = (0..HEIGHT_RAW_SIDE * HEIGHT_RAW_SIDE).flat_map(|index| (((index % HEIGHT_RAW_SIDE) as u16).saturating_sub(1) * 100).to_le_bytes()).collect();
    put("test_map/000000/height.raw", slope);
    put("test_map/001000/height.raw", (0..HEIGHT_RAW_SIDE * HEIGHT_RAW_SIDE).flat_map(|_| 1000_u16.to_le_bytes()).collect());

    let mut attributes: Vec<u8> = [ATTRIBUTE_MAP_MAGIC, 256, 256].iter().flat_map(|field| field.to_le_bytes()).collect();
    let mut values = vec![0; ATTRIBUTE_SIDE * ATTRIBUTE_SIDE];
    values[3 * ATTRIBUTE_SIDE + 5] = AttributeFlags::BLOCK;
    attributes.extend(values);
    put("test_map/001000/attr.atr", attributes);

    let mut water: Vec<u8> = [WATER_MAP_MAGIC, 128, 128].iter().flat_map(|field| field.to_le_bytes()).collect();
    water.push(1);
    let mut layers = vec![NO_WATER; WATER_SIDE * WATER_SIDE];
    layers[0] = 0;
    water.extend(layers);
    water.extend(2400_i32.to_le_bytes());
    put("test_map/001000/water.wtr", water);
    files
}

fn load(files: &HashMap<String, Vec<u8>>) -> Result<TerrainMap, TerrainError> {
    TerrainMap::load("test_map", |path| files.get(path).cloned())
}

#[test]
fn a_map_is_assembled_from_its_files() {
    let map = load(&sample_files()).unwrap();
    assert_eq!(map.kind(), MapKind::Outdoor);
    assert_eq!(map.data_directory, "test_map");
    assert_eq!(map.texture_set.as_ref().unwrap().texture_count(), 1);
    assert!(map.environment.as_ref().unwrap().fog.enabled);
    assert_eq!(map.environment_path.as_deref(), Some("d:/ymir work/environment/test.msenv"));
    assert_eq!(map.blocks().count(), 2);
    assert_eq!(map.missing_block_count(), 0);
    assert_eq!(map.block(1, 0).unwrap().area_data.objects[0].property_crc, 77);
    assert!(map.block(2, 0).is_none());
    // Files that are not there are reported, not fatal.
    assert!(map.problems.iter().any(|problem| problem.starts_with("test_map/000000/tile.raw")));
    assert!(map.problems.iter().any(|problem| problem.starts_with("test_map/000000/water.wtr")));
}

#[test]
fn heights_attributes_and_water_are_sampled_at_map_positions() {
    let map = load(&sample_files()).unwrap();
    // Block (0, 0): raw height = 100 per vertex along x, height scale 0.5.
    assert_eq!(map.height_at(0.0, 0.0), Some(0.0));
    assert_eq!(map.height_at(200.0, 500.0), Some(50.0));
    assert_eq!(map.height_at(300.0, 500.0), Some(75.0));
    // Block (1, 0) is flat.
    assert_eq!(map.height_at(25_600.0 + 7_000.0, 100.0), Some(500.0));
    assert_eq!(map.height_at(51_200.0, 25_600.0), Some(500.0), "the far corner belongs to the last block");
    assert_eq!(map.height_at(-1.0, 0.0), None);
    assert_eq!(map.height_at(0.0, 25_601.0), None);

    assert!(map.attribute_at(25_600.0 + 550.0, 350.0).unwrap().is_blocked());
    assert!(!map.attribute_at(25_600.0 + 450.0, 350.0).unwrap().is_blocked());
    assert_eq!(map.attribute_at(100.0, 100.0), Some(AttributeFlags(0)), "no attr.atr: nothing set");

    assert_eq!(map.water_height_at(25_600.0 + 150.0, 150.0), Some(1200.0));
    assert_eq!(map.water_height_at(25_600.0 + 250.0, 150.0), None);
    assert_eq!(map.water_height_at(150.0, 150.0), None);

    assert_eq!(map.map_position_from_global(1_100.0, 2_200.0), (100.0, 200.0));
}

#[test]
fn copied_maps_read_their_parents_data_and_setting_is_required() {
    let mut files = sample_files();
    files.insert("copy_map/mapproperty.txt".to_owned(), b"ScriptType MapProperty\nMapType \"Outdoor\"\nParentMapName \"test_map\"\n".to_vec());
    let copy = TerrainMap::load("copy_map", |path| files.get(path).cloned()).unwrap();
    assert_eq!((copy.name.as_str(), copy.data_directory.as_str()), ("copy_map", "test_map"));
    assert_eq!(copy.blocks().count(), 2);

    files.remove("test_map/001000/areaproperty.txt");
    let map = load(&files).unwrap();
    assert_eq!(map.missing_block_count(), 1);
    assert_eq!(map.height_at(30_000.0, 100.0), None);

    files.remove("test_map/setting.txt");
    assert!(load(&files).is_err());
}
