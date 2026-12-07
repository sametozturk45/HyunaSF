//! Unit tests of `src/shared/assets/src/formats/object/attribute_data.rs`; compiled into that module as its `tests` child.

use super::*;

fn name(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize(NAME_SIZE, 0);
    bytes
}

fn reals(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

#[test]
fn shapes_and_meshes_are_read() {
    let mut data = HEADER.to_vec();
    data.extend(2u32.to_le_bytes());
    data.extend(1u32.to_le_bytes());
    data.extend(2u32.to_le_bytes());
    data.extend(name("ball"));
    data.extend(reals(&[1.0, 2.0, 3.0, 40.0, 0.0, 0.0, 0.0, 1.0]));
    data.extend(9u32.to_le_bytes());
    data.extend(name("odd"));
    data.extend(reals(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]));
    data.extend(name("floor"));
    data.extend(3u32.to_le_bytes());
    data.extend(reals(&[0.0, 0.0, 10.0, -300.0, 0.0, 10.0, 0.0, 120.0, 10.0]));
    let attribute = AttributeData::parse(&data).unwrap();
    assert_eq!(attribute.collision_volumes[0].shape, CollisionShape::Sphere { radius: 40.0 });
    assert_eq!(attribute.collision_volumes[0].name, "ball");
    assert_eq!(attribute.collision_volumes[0].rotation, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(attribute.collision_volumes[1].shape, CollisionShape::Unknown { type_number: 9 });
    assert_eq!(attribute.height_meshes[0].vertices.len(), 3);
    assert_eq!(attribute.maximum_radius(), 350.0);
}

#[test]
fn broken_files_are_errors() {
    assert!(AttributeData::parse(b"AttributeDatX\0").is_err());
    assert_eq!(AttributeData::parse(b"AttributeData").unwrap(), AttributeData::default(), "signature only");
    assert!(AttributeData::parse(b"AttributeDat").is_err());
    let mut huge = HEADER.to_vec();
    huge.extend(u32::MAX.to_le_bytes());
    huge.extend(0u32.to_le_bytes());
    assert!(AttributeData::parse(&huge).is_err());
    let mut truncated = HEADER.to_vec();
    truncated.extend(0u32.to_le_bytes());
    truncated.extend(1u32.to_le_bytes());
    truncated.extend(name("floor"));
    truncated.extend(5u32.to_le_bytes());
    assert!(AttributeData::parse(&truncated).is_err());
}
