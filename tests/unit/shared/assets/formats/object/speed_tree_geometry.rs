//! Unit tests of `src/shared/assets/src/formats/object/speed_tree_geometry.rs`; compiled into that module as its `tests` child.

use super::super::speed_tree_parameters::test_data::sample_tree;
use super::*;

fn sample(fronds: bool) -> TreeGeometry {
    TreeGeometry::from_file("d:/ymir work/tree/sample/oak.spt", &sample_tree(fronds), &GenerationOptions::default()).unwrap()
}

fn assert_mesh_is_sound(mesh: &TreeMesh) {
    assert_eq!(mesh.indices.len() % 3, 0);
    assert!(mesh.indices.iter().all(|index| (*index as usize) < mesh.vertices.len()));
    assert!(mesh.level_of_detail_index_counts.windows(2).all(|pair| pair[0] >= pair[1]), "levels of detail shrink: {:?}", mesh.level_of_detail_index_counts);
    assert!(mesh.level_of_detail_index_counts.iter().all(|count| count % 3 == 0 && *count <= mesh.indices.len()));
    for vertex in &mesh.vertices {
        assert!(vertex.position.iter().chain(&vertex.normal).chain(&vertex.texture_coordinate).all(|value| value.is_finite()));
        assert!((length(vertex.normal) - 1.0).abs() < 1e-3);
        assert!((0.0..=1.0).contains(&vertex.wind_weight) && vertex.wind_matrix_index < WIND_MATRIX_COUNT);
    }
}

#[test]
fn the_same_file_gives_the_same_tree() {
    assert_eq!(sample(false), sample(false));
    let mut other_seed = sample_tree(false);
    let seed_position = other_seed.windows(4).position(|window| window == 2005u32.to_le_bytes()).unwrap() + 4;
    other_seed[seed_position] ^= 1;
    let other = TreeGeometry::from_file("oak.spt", &other_seed, &GenerationOptions::default()).unwrap();
    assert_ne!(other.branches, sample(false).branches, "another seed grows another tree");
}

#[test]
fn the_trunk_stands_on_the_origin_and_tapers() {
    let tree = sample(false);
    assert_mesh_is_sound(&tree.branches);
    assert_eq!(tree.size, 1000.0);
    // Trunk: 5 segments of 6 sides, so 6 rings of 7 vertices come first.
    let trunk = &tree.branches.vertices[..42];
    assert!(trunk[..7].iter().all(|vertex| vertex.position[2].abs() < 1e-3 && (length(vertex.position) - 30.0).abs() < 0.01), "base ring: radius 0.03 x size");
    assert!((trunk[41].position[2] - 600.0).abs() < 60.0, "length 0.6 x size, bent a little: {:?}", trunk[41].position);
    assert!(length([trunk[41].position[0] - trunk[35].position[0], trunk[41].position[1] - trunk[35].position[1], 0.0]) < 4.0, "tip radius 0.1 x base");
    assert!(trunk.iter().all(|vertex| vertex.wind_weight == 0.0), "the trunk is below the wind level");
    assert_eq!(trunk[0].texture_coordinate, [0.0, 1.0]);
    assert_eq!(trunk[6].texture_coordinate[0], 2.0, "the seam vertex ends the horizontal repeats");
    assert!((trunk[41].texture_coordinate[1] - (1.0 - 0.6 * 5.0)).abs() < 1e-3, "vertical repeats per tree size");
    // Outward winding: the first triangle's face normal points away from the trunk axis.
    let [first, second, third] = [0, 1, 2].map(|corner| tree.branches.vertices[tree.branches.indices[corner] as usize].position);
    let face_normal = cross(subtract(second, first), subtract(third, first));
    assert!(dot(face_normal, tree.branches.vertices[tree.branches.indices[0] as usize].normal) > 0.0);
}

#[test]
fn branches_follow_the_frequency_and_the_wind_rules() {
    let tree = sample(false);
    // Trunk 42 vertices; boughs (level 1): 4 rings of 5; twigs (level 2): 3 rings of 4.
    let bough_count = 7; // floor(12 x 0.6)
    let rest = tree.branches.vertices.len() - 42 - bough_count * 20;
    assert_eq!(rest % 12, 0, "{} vertices", tree.branches.vertices.len());
    assert!(rest / 12 >= bough_count * 3, "every bough of 0.2 .. 0.4 tree sizes carries floor(20 x length) twigs");
    assert!(tree.branches.vertices[42..].iter().any(|vertex| vertex.wind_weight > 0.05));
    let indices: std::collections::BTreeSet<u8> = tree.branches.vertices.iter().map(|vertex| vertex.wind_matrix_index).collect();
    assert_eq!(indices.len(), WIND_MATRIX_COUNT as usize, "the boughs cycle through the wind matrices");
    assert_eq!(tree.branches.level_of_detail_index_counts.len(), 3);
    assert_eq!(tree.branches.level_of_detail_index_counts[0], tree.branches.indices.len());
    assert_eq!(tree.branches.level_of_detail_index_counts[2], 5 * 6 * 6, "the last level of detail is the trunk alone");
    assert_eq!(tree.branches.indices_of_level(9).len(), 180);
    assert!(tree.fronds.vertices.is_empty());
    assert!(tree.bounding_box[1][2] > 600.0 && tree.bounding_box[0][0] < -50.0 && tree.bounding_box[1][0] > 50.0);
}

#[test]
fn leaves_keep_their_spacing_and_thin_out_with_distance() {
    let tree = sample(false);
    assert!(tree.leaves.len() > 30, "{} leaves", tree.leaves.len());
    let spacing = 0.3 * 0.075 * 1000.0; // tolerance x mean of (0.1 + 0.05) / 2 x size
    for (index, leaf) in tree.leaves.iter().enumerate() {
        assert!(tree.leaves[..index].iter().all(|other| length(subtract(other.center, leaf.center)) >= spacing * 0.999));
        assert_eq!(leaf.size, [100.0, 50.0]);
        assert_eq!(leaf.origin, [0.5, 0.25]);
        assert!((length(leaf.normal) - 1.0).abs() < 1e-3);
        assert!(leaf.color[0] <= 1.0 && leaf.color[0] >= 0.8 && (leaf.color[1] / leaf.color[0] - 0.9).abs() < 1e-3, "colour x up to 20 % darkening");
        let horizontal: Vec<f32> = leaf.texture_coordinates.iter().map(|coordinate| coordinate[0]).collect();
        let expected = if leaf.texture_index == 0 { [0.25, 0.5] } else { [0.0, 0.25] };
        assert!(horizontal.iter().all(|value| expected.contains(value)), "atlas rectangle of the leaf's texture");
        assert_eq!([leaf.texture_coordinates[0][1], leaf.texture_coordinates[2][1]], [0.0, 0.25], "v is flipped: the top of the card is v = 1 - 1.0");
    }
    assert!(tree.leaves.iter().any(|leaf| leaf.texture_index == 1) && tree.leaves.iter().any(|leaf| leaf.texture_index == 0));
    let levels = &tree.leaf_levels_of_detail;
    assert_eq!(levels.len(), 2);
    assert_eq!((levels[0].leaf_indices.len(), levels[0].size_scale), (tree.leaves.len(), 1.0));
    assert_eq!(levels[1].size_scale, 1.5);
    assert!(levels[1].leaf_indices.len() < tree.leaves.len() && levels[1].leaf_indices.len() > tree.leaves.len() / 4);
    assert!(levels[1].leaf_indices.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn a_leaf_card_spans_its_size_around_its_origin() {
    let leaf = LeafCard {
        center: [10.0, 20.0, 30.0],
        normal: UP,
        size: [100.0, 50.0],
        origin: [0.5, 0.25],
        texture_index: 0,
        texture_coordinates: [[0.0; 2]; 4],
        color: [1.0; 4],
        wind_weight: 0.0,
        wind_matrix_index: 0,
    };
    let corners = leaf.corners([1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 2.0);
    assert_eq!(corners, [[-90.0, 20.0, 105.0], [110.0, 20.0, 105.0], [110.0, 20.0, 5.0], [-90.0, 20.0, 5.0]]);
}

#[test]
fn fronds_replace_the_branches_of_their_level() {
    let (with_fronds, without_fronds) = (sample(true), sample(false));
    assert_mesh_is_sound(&with_fronds.fronds);
    assert_eq!(with_fronds.branches.vertices.len(), 42 + 7 * 20, "twigs (level 2) are fronds now");
    assert!(without_fronds.branches.vertices.len() > with_fronds.branches.vertices.len());
    // Two blades of one quad each per twig.
    assert_eq!(with_fronds.fronds.vertices.len() % 8, 0);
    assert!(with_fronds.fronds.vertices.len() >= 8 * 21);
    assert_eq!(with_fronds.fronds.indices.len(), with_fronds.fronds.vertices.len() / 4 * 6);
    assert_eq!(with_fronds.fronds.level_of_detail_index_counts, [with_fronds.fronds.indices.len(), 0]);
    let quad = &with_fronds.fronds.vertices[..4];
    let (width, frond_length) = (length(subtract(quad[1].position, quad[0].position)), length(subtract(quad[2].position, quad[0].position)));
    assert!((width / frond_length - 0.5).abs() < 0.02, "width = length x size scale x aspect ratio: {width} / {frond_length}");
    assert_eq!(quad[0].texture_coordinate, [0.5, 0.5], "base left = file corner 3, v flipped");
    assert_eq!(quad[3].texture_coordinate, [0.25, 0.25], "tip right = file corner 1");
    assert!(quad.iter().all(|vertex| vertex.wind_weight == quad[0].wind_weight));
    assert!(!with_fronds.leaves.is_empty(), "fronds still carry leaves");
}

#[test]
fn the_size_option_scales_the_tree_and_the_textures_resolve() {
    let options = GenerationOptions { size: Some(2000.0) };
    let (large, normal) = (TreeGeometry::from_file("D:\\Ymir Work\\Tree\\Sample\\Oak.spt", &sample_tree(false), &options).unwrap(), sample(false));
    assert_eq!(large.size, 2000.0);
    assert!((large.bounding_box[1][2] / normal.bounding_box[1][2] - 2.0).abs() < 0.05);
    assert_eq!(large.leaves[0].size, [200.0, 100.0]);
    assert_eq!(large.textures.branch.as_deref(), Some("d:/ymir work/tree/sample/bark.dds"));
    assert_eq!(large.textures.composite.as_deref(), Some("d:/ymir work/tree/sample/compositemap.dds"));
    assert_eq!(large.textures.leaves, ["d:/ymir work/tree/sample/leavesa.dds", "d:/ymir work/tree/sample/leavesb.dds"]);
    assert_eq!(large.textures.frond.as_deref(), Some("d:/ymir work/tree/sample/frond.dds"));
    assert_eq!(large.billboard.texture_coordinates, Some([[1.0, 0.5], [0.5, 0.5], [0.5, 1.0], [1.0, 1.0]]));
    assert!(large.billboard.half_width > 0.0 && large.billboard.height == large.bounding_box[1][2]);
    assert_eq!(TreeGeometry::from_file("oak.spt", &sample_tree(false), &GenerationOptions { size: Some(-1.0) }).unwrap().size, 1000.0, "a negative size means the file's");
}

#[test]
fn empty_and_extreme_parameters_do_not_break() {
    let tree = SpeedTree::parse(&sample_tree(true)).unwrap();
    let mut parameters = SpeedTreeParameters::from_tree(&tree).unwrap();
    parameters.branch_levels.clear();
    let empty = TreeGeometry::generate(&parameters, &GenerationOptions::default());
    assert!(empty.branches.vertices.is_empty() && empty.leaves.is_empty());
    assert_eq!(empty.bounding_box, [[0.0; 3]; 2]);
    assert_eq!(empty.leaf_levels_of_detail.len(), 2);
    let mut extreme = SpeedTreeParameters::from_tree(&tree).unwrap();
    for level in &mut extreme.branch_levels {
        level.child_frequency = f32::MAX;
        level.segment_count = u32::MAX;
        level.cross_section_segment_count = 0;
        level.length.maximum = f32::INFINITY;
    }
    extreme.leaf_spacing_tolerance = f32::NAN;
    let grown = TreeGeometry::generate(&extreme, &GenerationOptions::default());
    assert!(grown.branches.vertices.iter().all(|vertex| vertex.position.iter().all(|value| value.is_finite())));
    assert!(grown.leaves.len() <= MAXIMUM_LEAF_COUNT);
}

#[test]
fn the_wavefront_text_lists_every_part() {
    let tree = sample(true);
    let text = tree.to_wavefront_object(0, 0);
    let count = |prefix: &str| text.lines().filter(|line| line.starts_with(prefix)).count();
    assert_eq!(count("v "), tree.branches.vertices.len() + tree.fronds.vertices.len() + tree.leaves.len() * 4);
    assert_eq!(count("f "), tree.branches.indices.len() / 3 + tree.fronds.indices.len() / 3 + tree.leaves.len());
    assert_eq!(count("o "), 3);
    assert!(tree.to_wavefront_object(2, 1).len() < text.len());
}
