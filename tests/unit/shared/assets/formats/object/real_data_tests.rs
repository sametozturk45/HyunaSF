//! The object readers against the client packs (silently skipped without them). Report:
//! `cargo test --release -p hyunasf-assets every_object_file_in_the_packs -- --ignored --nocapture`.

use std::collections::BTreeMap;

use super::attribute_data::AttributeData;
use super::speed_tree::SpeedTree;
use super::speed_tree_geometry::{GenerationOptions, TreeGeometry, WIND_MATRIX_COUNT};
use super::speed_tree_parameters::SpeedTreeParameters;
use crate::formats::terrain::property::{ObjectProperty, PropertyKind};
use crate::formats::test_packs::{all_paths, packs, paths_ending_with};

#[test]
fn every_attribute_file_is_read() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let files = paths_ending_with(&paths, ".mdatr");
    assert!(files.len() > 2000);
    let mut failures = Vec::new();
    let mut with_height = 0;
    for path in &files {
        match packs.read(path).map_err(|error| error.to_string()).and_then(|data| AttributeData::parse(&data).map_err(|error| error.to_string())) {
            Ok(attribute) => with_height += usize::from(!attribute.height_meshes.is_empty()),
            Err(error) => failures.push(format!("{path}: {error}")),
        }
    }
    assert!(failures.len() <= 35, "{} of {} fail: {:#?}", failures.len(), files.len(), &failures[..failures.len().min(10)]);
    assert!(with_height > 100, "{with_height} files with height meshes");
}

#[test]
fn trees_are_read_and_their_textures_exist() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let files = paths_ending_with(&paths, ".spt");
    let mut trees = Vec::new();
    let mut failures = Vec::new();
    for path in &files {
        match packs.read(path).map_err(|error| error.to_string()).and_then(|data| SpeedTree::parse(&data).map_err(|error| error.to_string())) {
            Ok(tree) => trees.push((path.as_str(), tree)),
            Err(error) => failures.push(format!("{path}: {error}")),
        }
    }
    // 15 files are damaged in the packs (wrong text lengths, bytes replaced by spaces, a text file).
    assert!(failures.len() <= 20, "{} of {} fail: {failures:#?}", failures.len(), files.len());
    let with_bark: Vec<_> = trees.iter().filter_map(|(path, tree)| tree.branch_texture.as_ref().map(|bark| SpeedTree::texture_path(path, bark))).collect();
    let bark_found = with_bark.iter().filter(|texture| paths.contains(*texture)).count();
    assert!(bark_found * 100 >= with_bark.len() * 90, "{bark_found} of {} bark textures found", with_bark.len());
    let with_composite = trees.iter().filter(|(_, tree)| tree.composite_texture.is_some()).count();
    let composite_found = trees.iter().filter(|(path, tree)| tree.composite_texture.as_ref().is_some_and(|name| paths.contains(&SpeedTree::texture_path(path, name)))).count();
    assert!(composite_found * 100 >= with_composite * 90, "{composite_found} of {with_composite} composite textures found");
    assert!(trees.iter().all(|(_, tree)| tree.leaf_atlas_corners.len() <= tree.leaf_textures.len().max(1) * 4));
}

/// Why a generated tree could not be drawn as it is, if anything is wrong with it.
fn geometry_defect(tree: &TreeGeometry) -> Option<String> {
    for (name, mesh) in [("dal", &tree.branches), ("frond", &tree.fronds)] {
        if mesh.indices.len() % 3 != 0 || mesh.indices.iter().any(|index| *index as usize >= mesh.vertices.len()) {
            return Some(format!("{name}: bozuk indeks listesi"));
        }
        if mesh.level_of_detail_index_counts.first().is_some_and(|count| *count != mesh.indices.len()) || mesh.level_of_detail_index_counts.windows(2).any(|pair| pair[0] < pair[1]) {
            return Some(format!("{name}: ayrıntı seviyeleri küçülmüyor: {:?}", mesh.level_of_detail_index_counts));
        }
        let sound = |vertex: &super::speed_tree_geometry::TreeVertex| vertex.position.iter().chain(&vertex.normal).chain(&vertex.texture_coordinate).all(|value| value.is_finite()) && (0.0..=1.0).contains(&vertex.wind_weight) && vertex.wind_matrix_index < WIND_MATRIX_COUNT;
        if !mesh.vertices.iter().all(sound) {
            return Some(format!("{name}: sonlu olmayan köşe ya da aralık dışı rüzgâr değeri"));
        }
    }
    if tree.leaves.iter().any(|leaf| !leaf.center.iter().chain(&leaf.size).chain(&leaf.normal).all(|value| value.is_finite())) {
        return Some("yaprak: sonlu olmayan değer".to_owned());
    }
    if tree.leaf_levels_of_detail.is_empty() || tree.leaf_levels_of_detail[0].leaf_indices.len() != tree.leaves.len() || tree.leaf_levels_of_detail.iter().any(|level| level.leaf_indices.iter().any(|index| *index as usize >= tree.leaves.len())) {
        return Some("yaprak: bozuk ayrıntı seviyesi".to_owned());
    }
    if tree.bounding_box.iter().flatten().any(|value| !value.is_finite()) {
        return Some("sınır kutusu sonlu değil".to_owned());
    }
    None
}

#[test]
fn a_sample_of_the_trees_grows_sound_geometry() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let (mut grown, mut with_branches, mut with_leaves) = (0, 0, 0);
    // Every fifth tree keeps the everyday test fast; the ignored scan below grows them all.
    for path in paths_ending_with(&paths, ".spt").into_iter().step_by(5) {
        let Ok(data) = packs.read(path) else { continue };
        let Ok(tree) = TreeGeometry::from_file(path, &data, &GenerationOptions::default()) else {
            continue;
        };
        assert_eq!(geometry_defect(&tree), None, "{path}");
        assert_eq!(tree, TreeGeometry::from_file(path, &data, &GenerationOptions::default()).unwrap(), "{path}: generation is deterministic");
        // The size is a unit, not the height: the original grows the baobabs of the packs to 11 tree sizes.
        assert!(tree.bounding_box[1][2] > 0.0 && tree.bounding_box[1][2] < tree.size * 15.0, "{path}: height {} for size {}", tree.bounding_box[1][2], tree.size);
        grown += 1;
        with_branches += usize::from(!tree.branches.indices.is_empty());
        with_leaves += usize::from(!tree.leaves.is_empty() || !tree.fronds.indices.is_empty());
    }
    assert!(grown > 200, "{grown} trees grown");
    assert!(with_branches * 100 >= grown * 95 && with_leaves * 100 >= grown * 90, "{with_branches} with branches, {with_leaves} with leaves or fronds of {grown}");
}

#[test]
fn buildings_point_at_their_attribute_files() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let mut buildings = 0;
    let mut with_attribute = 0;
    for path in paths_ending_with(&paths, ".prb").into_iter().step_by(5) {
        let Ok(property) = packs.read(path).map_err(|error| error.to_string()).and_then(|data| ObjectProperty::parse(&data).map_err(|error| error.to_string())) else {
            continue;
        };
        if !matches!(property.kind, PropertyKind::Building { .. }) {
            continue;
        }
        buildings += 1;
        with_attribute += usize::from(property.attribute_data_file().is_some_and(|file| paths.contains(&file)));
    }
    assert!(buildings > 1000);
    assert!(with_attribute * 100 >= buildings * 20, "{with_attribute} of {buildings} buildings have a .mdatr");
}

#[test]
#[ignore]
fn every_object_file_in_the_packs() {
    let Some(packs) = packs() else { return };
    let paths = all_paths(&packs);
    let mut shapes: BTreeMap<String, usize> = BTreeMap::new();
    let (mut attribute_count, mut attribute_failures) = (0, Vec::new());
    for path in paths_ending_with(&paths, ".mdatr") {
        match packs.read(path).map_err(|error| error.to_string()).and_then(|data| AttributeData::parse(&data).map_err(|error| error.to_string())) {
            Ok(attribute) => {
                attribute_count += 1;
                for volume in &attribute.collision_volumes {
                    let name = format!("{:?}", volume.shape);
                    *shapes.entry(name.split([' ', '{']).next().unwrap_or_default().to_owned()).or_default() += 1;
                }
                *shapes.entry("HeightMesh".to_owned()).or_default() += attribute.height_meshes.len();
            }
            Err(error) => attribute_failures.push(format!("{path}: {error}")),
        }
    }
    println!(".mdatr: {attribute_count} okundu, {} okunamadı; şekiller: {shapes:?}", attribute_failures.len());
    for failure in attribute_failures.iter().take(10) {
        println!("  {failure}");
    }
    let (mut tree_count, mut with_extension, mut tree_failures) = (0, 0, Vec::new());
    for path in paths_ending_with(&paths, ".spt") {
        match packs.read(path).map_err(|error| error.to_string()).and_then(|data| SpeedTree::parse(&data).map_err(|error| error.to_string())) {
            Ok(tree) => {
                tree_count += 1;
                with_extension += usize::from(tree.extension_offset.is_some());
            }
            Err(error) => tree_failures.push(format!("{path}: {error}")),
        }
    }
    println!(".spt: {tree_count} okundu ({with_extension} dosyada uzantı bloğu atlandı), {} okunamadı", tree_failures.len());
    for failure in &tree_failures {
        println!("  {failure}");
    }
    // Geometry: every tree that reads must grow without a defect.
    let (mut grown, mut geometry_failures) = (0usize, Vec::new());
    let (mut branch_vertices, mut branch_triangles, mut frond_triangles, mut leaves, mut trees_with_fronds, mut trees_without_bark) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
    let mut largest: (usize, String) = (0, String::new());
    let started = std::time::Instant::now();
    for path in paths_ending_with(&paths, ".spt") {
        let Ok(tree) = packs.read(path).map_err(|error| error.to_string()).and_then(|data| SpeedTree::parse(&data).map_err(|error| error.to_string())) else {
            continue;
        };
        let geometry = match SpeedTreeParameters::from_tree(&tree) {
            Ok(parameters) => TreeGeometry::generate(&parameters, &GenerationOptions::default()),
            Err(error) => {
                geometry_failures.push(format!("{path}: {error}"));
                continue;
            }
        };
        if let Some(defect) = geometry_defect(&geometry) {
            geometry_failures.push(format!("{path}: {defect}"));
            continue;
        }
        grown += 1;
        branch_vertices += geometry.branches.vertices.len();
        branch_triangles += geometry.branches.indices.len() / 3;
        frond_triangles += geometry.fronds.indices.len() / 3;
        leaves += geometry.leaves.len();
        trees_with_fronds += usize::from(!geometry.fronds.indices.is_empty());
        trees_without_bark += usize::from(tree.branch_texture.is_none());
        let triangles = geometry.branches.indices.len() / 3 + geometry.fronds.indices.len() / 3 + geometry.leaves.len() * 2;
        if triangles > largest.0 {
            largest = (triangles, path.clone());
        }
    }
    println!(".spt geometri: {grown} ağaç üretildi ({:.1} sn), {} üretilemedi; toplam {branch_vertices} dal köşesi, {branch_triangles} dal üçgeni, {frond_triangles} frond üçgeni, {leaves} yaprak; {trees_with_fronds} ağaçta frond, {trees_without_bark} ağaçta gövde dokusu yok; en büyük: {} ({} üçgen)", started.elapsed().as_secs_f32(), geometry_failures.len(), largest.1, largest.0);
    for failure in &geometry_failures {
        println!("  {failure}");
    }
    // The one file that reads but has no tree size is refused by the original library as well.
    assert!(geometry_failures.len() <= 1, "{geometry_failures:#?}");
}
