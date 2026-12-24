//! The things a map block has standing on it (`areadata.txt`): where each goes and which model it shows.
//! Buildings and dungeon blocks are Granny models, trees are grown from SpeedTree files, effects are played by
//! [`MapEffects`](crate::map_effects::MapEffects).

use std::sync::Arc;

use glam::{Mat4, Vec2, Vec3};
use hyunasf_assets::formats::terrain::area_data::{AreaData, AreaObject};
use hyunasf_assets::formats::terrain::property::PropertyKind;
use hyunasf_render::{DrawList, GpuHandle, GpuTreeInstances, WorldResourceFactory};

use crate::map_effects::PlacedEffect;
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

/// Buildings farther than this from what the camera looks at (the played character) show their simplest model, in
/// centimetres along the ground (`LOD_APPLY_MIN` of `EterGrnLib/LODController.cpp`).
///
/// The old client has a graded choice for the way from there to 250 m, but never uses it: `CPythonApplication` asks
/// `IsFastTNL`, which reads a device setting its Direct3D 9Ex path never stores, and so always turns on the "minimum
/// detail" mode (seen in the memory of the running client). The maps show it: some full models are the ones of a
/// Halloween event with green windows, which only appear when a character stands right at them.
const FULL_DETAIL_DISTANCE: f32 = 500.0;
/// A building has up to this many simpler models, `<model>_lod_01.gr2` and on (`CArea::__SetObjectInstance_SetBuilding`).
const SIMPLER_MODEL_COUNT: usize = 3;

/// The simplest of the models drawn instead of `model_path` from afar, if there is any. The numbers count up without
/// a gap; what comes after a missing one is not looked at.
fn simplest_model_path(model_path: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    let (stem, _extension) = model_path.rsplit_once('.')?;
    (1..=SIMPLER_MODEL_COUNT).map(|number| format!("{stem}_lod_{number:02}.gr2")).take_while(|path| exists(path)).last()
}

/// One model standing on the map.
pub struct PlacedModel {
    pub model: Arc<LoadedModel>,
    /// What stands there instead when nobody is near.
    pub distant_model: Option<Arc<LoadedModel>>,
    pub model_matrix: Mat4,
}

impl PlacedModel {
    /// The model to draw while the camera looks at `focus` (world space).
    fn model_seen_from(&self, focus: Vec3) -> &LoadedModel {
        let is_near = self.model_matrix.w_axis.truncate().truncate().distance(focus.truncate()) <= FULL_DETAIL_DISTANCE;
        self.distant_model.as_ref().filter(|_| !is_near).unwrap_or(&self.model)
    }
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
    /// Effects whose script could not be read.
    pub effects: usize,
    /// Objects whose CRC no property file carries, or whose property is of no known kind.
    pub unknown: usize,
    /// Trees, buildings and effects whose property names a file that is in no pack. The original client shows nothing there
    /// either, so this is no problem to report.
    pub missing: usize,
}

/// Everything standing on one block.
#[derive(Default)]
pub struct BlockObjects {
    pub models: Vec<PlacedModel>,
    /// One entry per kind of tree.
    pub trees: Vec<PlacedTrees>,
    /// The effects of the block; what they show is moving and so not kept here.
    pub effects: Vec<PlacedEffect>,
    /// What of the block's buildings characters walk on (bridges, stairs), in world space.
    pub walkable_surfaces: Vec<WalkableSurface>,
    pub undrawn: UndrawnObjectCounts,
    /// What could not be loaded, one sentence each.
    pub problems: Vec<String>,
}

impl BlockObjects {
    /// Resolves the block's placed objects through the property catalog and loads the models of its buildings and
    /// dungeon blocks, its trees and its effects. A model or tree that can not be loaded is reported once and its objects are
    /// left out.
    pub fn load(resources: &ResourceManager, gpu: &GpuHandle, factory: &WorldResourceFactory, area_data: &AreaData) -> Self {
        let mut objects = Self::default();
        let mut tree_places: Vec<TreePlaces> = Vec::new();
        for object in &area_data.objects {
            let Some(property) = resources.property_catalog().get(object.property_crc) else {
                objects.undrawn.unknown += 1;
                continue;
            };
            if property.main_file().is_some_and(|file| !resources.packs().contains(file)) {
                objects.undrawn.missing += 1;
                continue;
            }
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
                PropertyKind::Effect { effect_file } => {
                    match resources.loaded_effect(gpu, factory, effect_file) {
                        Ok(effect) => {
                            for warning in &effect.warnings {
                                objects.report(warning.clone());
                            }
                            objects.effects.push(PlacedEffect { effect, origin: placement_matrix(object) });
                        }
                        Err(error) => {
                            objects.undrawn.effects += 1;
                            objects.report(format!("{error:#}"));
                        }
                    }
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
                Ok(model) => {
                    let distant_path = matches!(property.kind, PropertyKind::Building { .. }).then(|| simplest_model_path(model_path, |path| resources.packs().contains(path))).flatten();
                    // Without its simpler model the building is shown in full from everywhere.
                    let distant_model = distant_path.and_then(|path| resources.loaded_model(gpu, factory, &path).map_err(|error| objects.report(format!("{error:#}"))).ok());
                    objects.models.push(PlacedModel { model, distant_model, model_matrix });
                }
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

    /// Adds every model and tree of the block to `draw_list`; `focus` is what the camera looks at (world space).
    pub fn draw<'objects>(&'objects self, draw_list: &mut DrawList<'objects>, focus: Vec3) {
        for placed in &self.models {
            placed.model_seen_from(focus).draw(draw_list, placed.model_matrix);
        }
        for placed in &self.trees {
            placed.tree.draw(draw_list, &placed.instances);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/map_objects.rs"]
mod tests;
