//! The effects standing on a map (lantern flames, falling leaves, waterfalls): which of them play this frame and what
//! they show. Corresponds to `CArea::__SetObjectInstance_SetEffect`, `__UpdateEffectList` and `RenderEffect` of
//! `GameLib/Area.cpp`.
//!
//! The old client plays every effect of the loaded blocks whether it is seen or not. Here only those play that the
//! camera sees and that are near enough for their particles to be more than a pixel; the others wait where they were.

use std::collections::HashMap;
use std::sync::Arc;

use glam::{Mat4, Vec3};
use hyunasf_render::{BoundingBox, Camera, CameraAxes, DrawList, ViewVolume};

use crate::effect_loading::LoadedEffect;
use crate::game::particle_effect::EffectInstance;
use crate::map_coordinates::BlockCoordinates;

/// Effects farther from the camera than this (centimetres) are not played.
const FARTHEST_EFFECT_DISTANCE: f32 = 12_000.0;
/// The size (radius) taken for an effect whose file states none.
const UNSTATED_EFFECT_RADIUS: f32 = 1_000.0;

/// One effect standing on a block.
pub struct PlacedEffect {
    pub effect: Arc<LoadedEffect>,
    /// Effect space to world space.
    pub origin: Mat4,
}

/// Whether an effect with the bounding sphere `radius` around `sphere_center` (effect space; a radius of zero is
/// "not stated") plays while `camera`, which shows `volume`, looks at it.
fn is_playing(radius: f32, sphere_center: Vec3, origin: &Mat4, camera: &Camera, volume: &ViewVolume) -> bool {
    let radius = if radius > 0.0 { radius } else { UNSTATED_EFFECT_RADIUS };
    let distance = origin.transform_point3(sphere_center).distance(camera.pose.eye);
    distance - radius <= FARTHEST_EFFECT_DISTANCE && volume.may_show(&BoundingBox::around([sphere_center]).grown_by(radius), origin)
}

/// One effect of a map that has been seen.
struct PlayingEffect {
    instance: EffectInstance,
    is_seen: bool,
}

/// The effects of a map that have been seen so far, by their block and their position in it.
#[derive(Default)]
pub struct MapEffects {
    playing: HashMap<(BlockCoordinates, usize), PlayingEffect>,
}

impl MapEffects {
    /// Plays what `camera` sees of the effects of `blocks` `elapsed_seconds` further. An effect begins when it is
    /// first seen; those of blocks that are no longer there are forgotten.
    pub fn advance<'blocks>(&mut self, blocks: impl Iterator<Item = (BlockCoordinates, &'blocks [PlacedEffect])> + Clone, camera: &Camera, elapsed_seconds: f32) {
        self.playing.retain(|(coordinates, _), _| blocks.clone().any(|(present, _)| present == *coordinates));
        self.playing.values_mut().for_each(|playing| playing.is_seen = false);
        let volume = ViewVolume::of(camera.view_projection_matrix());
        for (coordinates, effects) in blocks {
            for (index, placed) in effects.iter().enumerate() {
                let data = &placed.effect.data;
                if !is_playing(data.bounding_sphere_radius, Vec3::from(data.bounding_sphere_position), &placed.origin, camera, &volume) {
                    continue;
                }
                // Neighbours of the same kind must not flicker alike.
                let seed = u64::from(coordinates.x) << 48 | u64::from(coordinates.y) << 32 | index as u64;
                let playing = self.playing.entry((coordinates, index)).or_insert_with(|| PlayingEffect { instance: placed.effect.start(seed), is_seen: true });
                playing.is_seen = true;
                playing.instance.advance(elapsed_seconds, placed.origin);
            }
        }
    }

    /// Adds what the seen effects among `effects`, those of the block at `coordinates`, show to `draw_list`.
    pub fn draw<'effects>(&self, coordinates: BlockCoordinates, effects: &'effects [PlacedEffect], camera: &CameraAxes, draw_list: &mut DrawList<'effects>) {
        for (index, placed) in effects.iter().enumerate() {
            if let Some(playing) = self.playing.get(&(coordinates, index)).filter(|playing| playing.is_seen) {
                placed.effect.draw(&playing.instance, camera, draw_list);
            }
        }
    }

    /// How many effects play in view, and how many particles they show.
    pub fn seen_counts(&self) -> (usize, usize) {
        self.playing.values().filter(|playing| playing.is_seen).fold((0, 0), |(effects, particles), playing| (effects + 1, particles + playing.instance.particle_count()))
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/map_effects.rs"]
mod tests;
