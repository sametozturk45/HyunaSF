//! The things a map block has standing on it (`areadata.txt`): where each goes and which model it shows.
//! Buildings and dungeon blocks are Granny models, trees are grown from SpeedTree files; both are drawn. Effects
//! are counted until their own drawing exists.

use std::sync::Arc;

use glam::{Mat4, Vec2, Vec3};
use hyunasf_assets::formats::terrain::area_data::{AreaData, AreaObject};
use hyunasf_assets::formats::terrain::property::PropertyKind;
use hyunasf_render::{DrawList, GpuHandle, GpuTreeInstances, WorldResourceFactory};

use crate::model_loading::LoadedModel;
use crate::resource_manager::ResourceManager;
use crate::tree_loading::LoadedTree;
use crate::walkable_surface::WalkableSurface;

/// Model space to world space for a placed object, as the client builds it (`CArea::__SetObjectInstance_SetBuilding`,
/// `CGraphicObjectInstance::SetRotation`): `D3DXMatrixRotationYawPitchRoll` turns by roll around Z first, then by
/// pitch around X, then by yaw around Y, and the result is moved to the position (height bias included). Area
/// files store positions already in drawn (world) space.
pub fn placement_matrix(object: &AreaObject) -> Mat4 {
    let rotation = Mat4::from_rotation_y(object.rotation.yaw.to_radians()) * Mat4::from_rotation_x(object.rotation.pitch.to_radians()) * Mat4::from_rotation_z(object.rotation.roll.to_radians());
    Mat4::from_translation(Vec3::from(object.placed_position())) * rotation
}

/// One model standing on the map.
pub struct PlacedModel {
    pub model: Arc<LoadedModel>,
    pub model_matrix: Mat4,
}

/// Every tree of one kind standing on a block. Trees are only moved to their place, never turned or scaled
/// (`CArea::__SetObjectInstance_SetTree` hands the forest a position and nothing else).
pub struct PlacedTrees {
    pub tree: Arc<LoadedTree>,
    /// Where the trees stand, on the GPU.
    pub instances: GpuTreeInstances,
}

/// Trees of one kind being gathered while a block's objects are read.
struct TreePlaces {
    tree_file: String,
    tree: Arc<LoadedTree>,
    positions: Vec<Vec3>,
}

/// How many placed objects of each kind a block has that are not drawn yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UndrawnObjectCounts {
    /// Trees whose file could not be read or grown.
    pub trees: usize,
    pub effects: usize,
    /// Objects whose CRC no property file carries, or whose property is of no known kind.
    pub unknown: usize,
}

/// Everything standing on one block.
#[derive(Default)]
pub struct BlockObjects {
    pub models: Vec<PlacedModel>,
    /// One entry per kind of tree.
    pub trees: Vec<PlacedTrees>,
    /// What of the block's buildings characters walk on (bridges, stairs), in world space.
    pub walkable_surfaces: Vec<WalkableSurface>,
    pub undrawn: UndrawnObjectCounts,
    /// What could not be loaded, one sentence each.
    pub problems: Vec<String>,
}

impl BlockObjects {
    /// Resolves the block's placed objects through the property catalog and loads the models of its buildings and
    /// dungeon blocks and its trees. A model or tree that can not be loaded is reported once and its objects are
    /// left out.
    pub fn load(resources: &ResourceManager, gpu: &GpuHandle, factory: &WorldResourceFactory, area_data: &AreaData) -> Self {
        let mut objects = Self::default();
        let mut tree_places: Vec<TreePlaces> = Vec::new();
        for object in &area_data.objects {
            let Some(property) = resources.property_catalog().get(object.property_crc) else {
                objects.undrawn.unknown += 1;
                continue;
            };
            let model_path = match &property.kind {
                PropertyKind::Building { building_file, .. } => building_file,
                PropertyKind::DungeonBlock { dungeon_block_file } => dungeon_block_file,
                PropertyKind::Tree { tree_file, .. } => {
                    let position = Vec3::from(object.placed_position());
                    if let Some(places) = tree_places.iter_mut().find(|places| &places.tree_file == tree_file) {
                        places.positions.push(position);
                        continue;
                    }
                    match resources.loaded_tree(gpu, factory, tree_file) {
                        Ok(tree) => {
                            for warning in &tree.warnings {
                                objects.report(warning.clone());
                            }
                            tree_places.push(TreePlaces { tree_file: tree_file.clone(), tree, positions: vec![position] });
                        }
                        Err(error) => {
                            objects.undrawn.trees += 1;
                            objects.report(format!("{error:#}"));
                        }
                    }
                    continue;
                }
                PropertyKind::Effect { .. } => {
                    objects.undrawn.effects += 1;
                    continue;
                }
                // Sound sources are placed through `areaambiencedata.txt`; one listed here shows nothing.
                PropertyKind::Ambience { .. } => continue,
                PropertyKind::Unknown { .. } => {
                    objects.undrawn.unknown += 1;
                    continue;
                }
            };
            let model_matrix = placement_matrix(object);
            match resources.loaded_model(gpu, factory, model_path) {
                Ok(model) => objects.models.push(PlacedModel { model, model_matrix }),
                Err(error) => objects.report(format!("{error:#}")),
            }
            // What can be walked on does not depend on the model being drawn (the old client loads both apart).
            match property.attribute_data_file().map(|attribute_path| resources.attribute_data(&attribute_path)) {
                Some(Ok(attribute_data)) => objects.walkable_surfaces.extend(WalkableSurface::place(&attribute_data, model_matrix)),
                Some(Err(error)) => objects.report(format!("{error:#}")),
                None => {}
            }
        }
        objects.trees = tree_places.into_iter().map(|places| PlacedTrees { instances: GpuTreeInstances::new(&gpu.device, &places.tree_file, &places.positions), tree: places.tree }).collect();
        objects
    }

    /// Notes a problem unless the same sentence is already noted.
    fn report(&mut self, problem: String) {
        if !self.problems.contains(&problem) {
            self.problems.push(problem);
        }
    }

    /// The height (world z) of the highest walkable surface of the block's objects over the world point `point`;
    /// `None` when none of them reaches there.
    pub fn surface_height_at(&self, point: Vec2) -> Option<f32> {
        self.walkable_surfaces.iter().filter_map(|surface| surface.height_at(point)).reduce(f32::max)
    }

    /// How many trees stand on the block.
    pub fn tree_count(&self) -> usize {
        self.trees.iter().map(|placed| placed.instances.count() as usize).sum()
    }

    /// Adds every model and tree of the block to `draw_list`.
    pub fn draw<'objects>(&'objects self, draw_list: &mut DrawList<'objects>) {
        for placed in &self.models {
            placed.model.draw(draw_list, placed.model_matrix);
        }
        for placed in &self.trees {
            placed.tree.draw(draw_list, &placed.instances);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/map_objects.rs"]
mod tests;
