//! Unit tests of `src/client/app/src/tree_loading.rs`; compiled into that module as its `tests` child.

use hyunasf_assets::formats::object::speed_tree_geometry::{LeafLevelOfDetail, TreeBillboard, TreeVertex as GeometryVertex};

use super::*;

fn geometry_vertex(x: f32) -> GeometryVertex {
    GeometryVertex { position: [x, 0.0, 0.0], normal: [0.0, 0.0, 1.0], texture_coordinate: [x, 0.5], wind_weight: 0.25, wind_matrix_index: 2 }
}

fn triangle(first_x: f32, level_of_detail_index_counts: Vec<usize>, indices: Vec<u32>) -> TreeMesh {
    TreeMesh { vertices: vec![geometry_vertex(first_x), geometry_vertex(first_x + 1.0), geometry_vertex(first_x + 2.0)], indices, level_of_detail_index_counts }
}

fn leaf() -> LeafCard {
    LeafCard { center: [0.0, 0.0, 100.0], normal: [0.0, 1.0, 0.0], size: [20.0, 10.0], origin: [0.5, 0.0], texture_index: 0, texture_coordinates: [[0.0, 0.0], [0.5, 0.0], [0.5, 0.5], [0.0, 0.5]], color: [1.0; 4], wind_weight: 0.5, wind_matrix_index: 3 }
}

#[test]
fn bark_fronds_and_leaves_follow_each_other() {
    let geometry = TreeGeometry {
        branches: triangle(0.0, vec![3], vec![0, 1, 2]),
        fronds: triangle(10.0, vec![3, 0], vec![2, 1, 0]),
        leaves: vec![leaf(), leaf()],
        // The most detailed level draws the second leaf only, twice as large.
        leaf_levels_of_detail: vec![LeafLevelOfDetail { leaf_indices: vec![1], size_scale: 2.0 }],
        size: 1000.0,
        billboard: TreeBillboard { half_width: 0.0, height: 0.0, texture_coordinates: None },
        bounding_box: [[0.0; 3]; 2],
        textures: TreeTexturePaths::default(),
    };
    let data = TreeMeshData::from_geometry(&geometry);
    assert_eq!((data.bark_indices.clone(), data.frond_indices.clone(), data.leaf_indices.clone()), (0..3, 3..6, 6..12));
    assert_eq!(data.vertices.len(), 3 + 3 + 4);
    // Frond indices are moved past the bark's vertices; wind index and weight travel together.
    assert_eq!(&data.indices[3..6], [5, 4, 3]);
    assert_eq!((data.vertices[3].position, data.vertices[3].wind, data.vertices[3].card_offset), ([10.0, 0.0, 0.0], [2.0, 0.25], [0.0, 0.0]));
    // The card: every corner on the leaf's point, spread 40 wide around it and 20 up from it (origin at the
    // middle of the bottom edge), in the corner order of the texture coordinates.
    let card = &data.vertices[6..10];
    assert!(card.iter().all(|corner| corner.position == [0.0, 0.0, 100.0] && corner.wind == [3.0, 0.5]));
    assert_eq!(card.iter().map(|corner| corner.card_offset).collect::<Vec<_>>(), [[-20.0, 20.0], [20.0, 20.0], [20.0, 0.0], [-20.0, 0.0]]);
    assert_eq!(card[2].texture_coordinates, [0.5, 0.5]);
    assert_eq!(&data.indices[6..12], [6, 9, 8, 6, 8, 7]);
}
