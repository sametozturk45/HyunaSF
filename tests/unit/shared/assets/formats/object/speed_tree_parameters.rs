//! Unit tests of `src/shared/assets/src/formats/object/speed_tree_parameters.rs`; compiled into that module as its `tests` child.

use super::test_data::sample_tree;
use super::*;

#[test]
fn the_tokens_get_their_names() {
    let parameters = SpeedTreeParameters::from_tree(&SpeedTree::parse(&sample_tree(true)).unwrap()).unwrap();
    assert_eq!((parameters.size, parameters.size_variance, parameters.seed), (1000.0, 10.0, 270_143));
    assert_eq!(parameters.branch_levels.len(), 4);
    let boughs = &parameters.branch_levels[1];
    assert_eq!((boughs.cross_section_segment_count, boughs.segment_count), (4, 3));
    assert_eq!((boughs.first_child_position, boughs.last_child_position, boughs.child_frequency), (0.2, 1.0, 20.0));
    assert!((boughs.length.value(0.0) - 0.4).abs() < 1e-4 && (boughs.length.value(1.0) - 0.2).abs() < 1e-4);
    assert_eq!((boughs.horizontal_texture_tiling, boughs.vertical_texture_tiling), (2.0, 5.0));
    assert_eq!(parameters.leaf_textures.len(), 2);
    assert_eq!(parameters.leaf_textures[1].file_name, "LeavesB.tga");
    assert_eq!(parameters.leaf_textures[0].color, [1.0, 0.9, 0.8]);
    assert_eq!((parameters.leaf_textures[0].origin, parameters.leaf_textures[0].size), ([0.5, 0.25], [0.1, 0.05]));
    assert_eq!(parameters.leaf_spacing_tolerance, 0.3);
    assert_eq!((parameters.branch_level_of_detail_count, parameters.leaf_level_of_detail_count, parameters.leaf_size_increase), (3, 2, 0.5));
    assert_eq!(parameters.wind_level, 1);
    assert_eq!(
        parameters.frond,
        FrondParameters {
            enabled: true,
            first_level: 2,
            kind: FrondKind::Blades,
            blade_count: 2,
            level_of_detail_count: 2,
            aspect_ratio: 0.5,
            size_scale: 1.0,
            minimum_offset_angle: 10.0,
            maximum_offset_angle: 30.0
        }
    );
    assert_eq!((parameters.leaf_atlas_corners.len(), parameters.billboard_atlas_corners.len(), parameters.frond_atlas_corners.len()), (2, 1, 1));
}

#[test]
fn a_tree_without_a_size_or_with_a_broken_curve_is_an_error() {
    let mut tree = SpeedTree::parse(&sample_tree(false)).unwrap();
    tree.size = None;
    assert!(SpeedTreeParameters::from_tree(&tree).is_err());
    let mut broken = SpeedTree::parse(&sample_tree(false)).unwrap();
    broken.tokens.iter_mut().find(|token| token.id == 6004).unwrap().payload = b"BezierSpline 0".to_vec();
    assert!(SpeedTreeParameters::from_tree(&broken).is_err());
}
