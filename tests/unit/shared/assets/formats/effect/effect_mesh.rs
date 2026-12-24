//! Unit tests of `src/shared/assets/src/formats/effect/effect_mesh.rs`; compiled into that module as its `tests` child.

use super::*;

fn padded(text: &str, size: usize) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize(size, 0);
    bytes
}

fn numbers(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn integers(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// One triangle whose corners take the positions in the order 2, 0, 1 and the texture coordinates in order.
fn triangle(corner_index: u32) -> Vec<u8> {
    [numbers(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 0.0]), integers(&[corner_index, 0, 1]), numbers(&[0.0, 0.25, 0.5, 0.5, 1.0, 1.0]), integers(&[0, 1, 2])].concat()
}

fn first_version(corner_index: u32) -> Vec<u8> {
    [padded("EffectData", 11), integers(&[1, 2]), padded("arrow", 32), padded("arrow.dds", 128), integers(&[3, 3, 3]), numbers(&[1.0]), triangle(corner_index), numbers(&[0.5]), triangle(corner_index)].concat()
}

#[test]
fn the_first_version_shares_its_counts_between_the_frames() {
    let file = EffectMeshFile::parse(&first_version(2)).unwrap();
    assert_eq!((file.frame_count, file.sub_meshes.len()), (2, 1));
    let sub_mesh = &file.sub_meshes[0];
    assert_eq!((sub_mesh.name.as_str(), sub_mesh.picture_file.as_str()), ("arrow", "arrow.dds"));
    assert_eq!(sub_mesh.frames.iter().map(|frame| frame.visibility).collect::<Vec<_>>(), [1.0, 0.5]);
    // The picture is upside down in the file.
    assert_eq!(sub_mesh.frames[1].corners[0], EffectMeshCorner { position: [0.0, 2.0, 0.0], texture_coordinates: [0.0, -0.25] });
    assert_eq!(sub_mesh.frames[1].corners[2].position, [1.0, 0.0, 0.0]);
}

#[test]
fn the_second_version_counts_every_frame_and_may_have_empty_ones() {
    let data = [padded("MDEData002", 11), integers(&[1, 2]), padded("ring", 32), padded("ring.ifl", 128), vec![1], numbers(&[1.0]), integers(&[3, 3, 3]), triangle(2), vec![0], numbers(&[0.0]), integers(&[0, 0, 0])].concat();
    let file = EffectMeshFile::parse(&data).unwrap();
    assert_eq!(file.sub_meshes[0].frames.iter().map(|frame| frame.corners.len()).collect::<Vec<_>>(), [3, 0]);
}

#[test]
fn damaged_files_are_refused() {
    let whole = first_version(2);
    for length in 0..whole.len() {
        assert!(EffectMeshFile::parse(&whole[..length]).is_err(), "{length} bytes were enough");
    }
    assert!(EffectMeshFile::parse(&first_version(3)).is_err(), "a corner outside the positions");
    assert!(EffectMeshFile::parse(&[padded("GrannyFile", 11), integers(&[0, 0])].concat()).is_err());
    let endless = [padded("EffectData", 11), integers(&[1, 1]), padded("", 160), integers(&[u32::MAX, 3, 3]), numbers(&[1.0])].concat();
    assert!(EffectMeshFile::parse(&endless).is_err());
}
