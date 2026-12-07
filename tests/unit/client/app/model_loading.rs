//! Unit tests of `src/client/app/src/model_loading.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn textures_are_replaced_in_order() {
    let part = GeometryPart { index_range: 0..3, texture_path: Some("d:/ymir work/pc/a/hair.dds".into()), uses_opacity: false };
    let replacement = |source: &str, target: &str| SkinReplacement { source: source.into(), target: target.into() };
    let recolored = part.with_replaced_texture(&[replacement("D:\\Ymir Work\\pc\\a\\Hair.dds", "d:/ymir work/pc/a/hair_red.dds"), replacement("d:/ymir work/pc/a/hair_red.dds", "d:/ymir work/pc/a/hair_gold.dds")]);
    assert_eq!(recolored.texture_path.as_deref(), Some("d:/ymir work/pc/a/hair_gold.dds"));
    assert_eq!(part.with_replaced_texture(&[replacement("other.dds", "x.dds")]), part);
}

#[test]
fn pack_paths_are_normalized() {
    assert_eq!(normalized_pack_path(" D:\\Ymir Work\\NPC\\a.GR2 "), "d:/ymir work/npc/a.gr2");
}

#[test]
fn vertices_are_woven_and_missing_components_filled() {
    let mesh = ModelMesh { positions: vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]], normals: vec![[1.0, 0.0, 0.0]], texture_coordinates: vec![[0.25, 0.75]], ..ModelMesh::default() };
    let vertices = mesh_vertices(&mesh);
    assert_eq!(vertices[0], MeshVertex { position: [1.0, 2.0, 3.0], normal: [1.0, 0.0, 0.0], texture_coordinates: [0.25, 0.75] });
    assert_eq!(vertices[1], MeshVertex { position: [4.0, 5.0, 6.0], normal: [0.0, 0.0, 1.0], texture_coordinates: [0.0, 0.0] });
}
