//! Models that move: a character, monster or NPC as the old client's `CGraphicThingInstance` has it, made of
//!
//! * a **body** model, whose skeleton is the character's skeleton,
//! * **linked parts** that are bound to the same bones by name and share the body's pose (hair; the client:
//!   `CGrannyModelInstance::SetLinkedModelPointer` with the body as skeleton instance), and
//! * **attached parts** that hang on one bone of the body and keep their own skeleton (a weapon on `equip_right`;
//!   the client: `CGraphicThingInstance::AttachModelInstance`).
//!
//! The pieces, from data to picture:
//!
//! * [`AnimationClip`]: one animation file, shared through the [`ResourceManager`].
//! * [`AnimationPlayback`]: a clip plus a clock: looping or once, speed, "is it over". It only tells *which time*
//!   of the clip to show; it does not touch a model.
//! * [`SkeletonPose`]: the bones' world and skinning transforms for one set of local transforms (pure).
//! * [`AnimatedModel`]: the parts with their materials and, per mesh, the bone matrices of the current pose. Posing
//!   is explicit: [`AnimatedModel::apply_animation`] samples a clip at a time,
//!   [`AnimatedModel::apply_local_transforms`] takes any local transforms. Cross fading two animations is therefore
//!   a matter of sampling both and passing [`blended_local_transforms`] of the two.
//!
//! Geometry and textures are shared by every model that uses the same files; a model owns only its materials and its
//! pose (a few kilobytes of matrices).

use std::sync::Arc;

use anyhow::{Context, Result, bail};
use glam::{Mat4, Vec3};
use hyunasf_assets::formats::granny::animation::{Animation, TransformTrack, blend_quaternions};
use hyunasf_assets::formats::granny::model::{AffineTransform, BoneTransform, Skeleton};
use hyunasf_assets::formats::granny::skinning::BoneBindingMap;
use hyunasf_assets::formats::motion::race_data::SkinReplacement;
use hyunasf_render::{AlphaMode, BoneMatrix, DrawList, GpuContext, MeshDraw, Renderer, SkinnedMeshDraw, SurfaceShine};

use crate::model_loading::{GeometryPart, ModelMaterials, normalized_pack_path};
use crate::motion_loop::MotionLoop;
use crate::resource_manager::ResourceManager;
use crate::skinned_model::SkinnedModelGeometry;

/// One animation out of the packs (a motion's `.gr2` file).
#[derive(Debug, Clone, PartialEq)]
pub struct AnimationClip {
    pub pack_path: String,
    pub animation: Animation,
}

impl AnimationClip {
    pub fn duration_seconds(&self) -> f32 {
        self.animation.duration
    }

    /// Memory of the curves' knots and controls.
    pub fn memory_bytes(&self) -> u64 {
        let curve_values = |track: &TransformTrack| [&track.position, &track.orientation, &track.scale_shear].iter().map(|curve| curve.knots.len() + curve.controls.len()).sum::<usize>();
        let values: usize = self.animation.track_groups.iter().flat_map(|group| &group.transform_tracks).map(curve_values).sum();
        (values * size_of::<f32>()) as u64
    }
}

/// What happens when a clip reaches its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackMode {
    /// Starts over (waiting, walking, running).
    Looping,
    /// Stays on its last pose (an attack, dying); see [`AnimationPlayback::is_finished`].
    Once,
}

/// The time of a clip `duration_seconds` long to show after `elapsed_seconds` of playing. Times before the start
/// and durations that are not usable give the start.
pub fn playback_time(mode: PlaybackMode, duration_seconds: f32, elapsed_seconds: f32) -> f32 {
    if duration_seconds.is_nan() || duration_seconds <= 0.0 || !elapsed_seconds.is_finite() || elapsed_seconds <= 0.0 {
        return 0.0;
    }
    match mode {
        PlaybackMode::Looping => elapsed_seconds.rem_euclid(duration_seconds),
        PlaybackMode::Once => elapsed_seconds.min(duration_seconds),
    }
}

/// A clip being played: which time of it is current.
#[derive(Debug, Clone)]
pub struct AnimationPlayback {
    clip: Arc<AnimationClip>,
    mode: PlaybackMode,
    /// Clip seconds played so far (already scaled by the speed).
    elapsed_seconds: f32,
    /// Clip seconds per real second.
    speed: f32,
    /// The part of a clip played once that is gone through several times.
    motion_loop: MotionLoop,
}

impl AnimationPlayback {
    /// `clip` from its start, at its own speed.
    pub fn new(clip: Arc<AnimationClip>, mode: PlaybackMode) -> Self {
        Self { clip, mode, elapsed_seconds: 0.0, speed: 1.0, motion_loop: MotionLoop::NONE }
    }

    /// Plays `speed` clip seconds per real second (the client scales motions by attack and movement speed).
    pub fn with_speed(mut self, speed: f32) -> Self {
        self.speed = if speed.is_finite() { speed.max(0.0) } else { 1.0 };
        self
    }

    /// Goes through a part of the clip several times before it ends; for a clip played [`PlaybackMode::Once`].
    pub fn with_loop(mut self, motion_loop: MotionLoop) -> Self {
        self.motion_loop = motion_loop;
        self
    }

    pub fn clip(&self) -> &Arc<AnimationClip> {
        &self.clip
    }

    pub fn mode(&self) -> PlaybackMode {
        self.mode
    }

    /// Clip seconds played since the start, every round of a looping clip counted.
    pub fn elapsed_seconds(&self) -> f32 {
        self.elapsed_seconds
    }

    /// Moves the clock by `delta_seconds` of real time.
    pub fn advance(&mut self, delta_seconds: f32) {
        if delta_seconds.is_finite() && delta_seconds > 0.0 {
            self.elapsed_seconds += delta_seconds * self.speed;
        }
    }

    /// Jumps to `elapsed_seconds` of clip time since the start.
    pub fn seek(&mut self, elapsed_seconds: f32) {
        self.elapsed_seconds = if elapsed_seconds.is_finite() { elapsed_seconds.max(0.0) } else { 0.0 };
    }

    /// The time of the clip to show now.
    pub fn sample_time(&self) -> f32 {
        let elapsed_seconds = if self.mode == PlaybackMode::Once { self.motion_loop.clip_seconds(self.elapsed_seconds) } else { self.elapsed_seconds };
        playback_time(self.mode, self.clip.duration_seconds(), elapsed_seconds)
    }

    /// Clip seconds a clip played once has been going, its repeated part counted every time, up to its end.
    pub fn played_seconds(&self) -> f32 {
        self.elapsed_seconds.min(self.length_seconds())
    }

    /// Clip seconds until a clip played once is over.
    fn length_seconds(&self) -> f32 {
        self.clip.duration_seconds() + self.motion_loop.added_seconds()
    }

    /// A clip played once has reached its end (a looping one never does).
    pub fn is_finished(&self) -> bool {
        self.mode == PlaybackMode::Once && self.elapsed_seconds >= self.length_seconds()
    }

    /// The local transform of every bone of `skeleton` at the current time (bones the clip does not animate keep
    /// their rest pose): what [`AnimatedModel::apply_local_transforms`] takes, alone or blended with another
    /// playback's.
    pub fn sample(&self, skeleton: &Skeleton) -> Vec<BoneTransform> {
        match self.mode {
            PlaybackMode::Looping => self.clip.animation.sample_looping_skeleton(skeleton, self.sample_time()),
            PlaybackMode::Once => self.clip.animation.sample_skeleton(skeleton, self.sample_time()),
        }
    }
}

/// The pose `fraction` of the way from `from` to `to`, bone by bone (0 gives `from`, 1 gives `to`): positions and
/// scales move on a straight line, orientations along the shorter arc. Bones only one side has are taken from it.
pub fn blended_local_transforms(from: &[BoneTransform], to: &[BoneTransform], fraction: f32) -> Vec<BoneTransform> {
    let fraction = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 1.0 };
    let mix = |start: f32, end: f32| start + (end - start) * fraction;
    let blended = from.iter().zip(to).map(|(start, end)| BoneTransform {
        position: std::array::from_fn(|axis| mix(start.position[axis], end.position[axis])),
        orientation: blend_quaternions(&start.orientation, &end.orientation, fraction),
        scale_shear: std::array::from_fn(|row| std::array::from_fn(|column| mix(start.scale_shear[row][column], end.scale_shear[row][column]))),
    });
    let shared = from.len().min(to.len());
    blended.chain(from[shared..].iter().chain(&to[shared..]).copied()).collect()
}

/// Where every bone of a skeleton is, in model space, and the matrices that take bind pose vertices there.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkeletonPose {
    world_transforms: Vec<AffineTransform>,
    skinning_transforms: Vec<AffineTransform>,
}

impl SkeletonPose {
    fn from_world_transforms(skeleton: &Skeleton, world_transforms: Vec<AffineTransform>) -> Self {
        Self { skinning_transforms: skeleton.skinning_transforms(&world_transforms), world_transforms }
    }

    /// The pose the meshes were bound in: every vertex stays where the file has it.
    pub fn bind(skeleton: &Skeleton) -> Self {
        Self::from_world_transforms(skeleton, skeleton.bind_world_transforms())
    }

    /// The pose of one local transform per bone (an animation sample, or a blend of two); the root's transform
    /// places the model, as animations carry it.
    pub fn from_local_transforms(skeleton: &Skeleton, local_transforms: &[BoneTransform]) -> Self {
        Self::from_world_transforms(skeleton, skeleton.world_transforms(local_transforms))
    }

    /// The pose of a model that hangs on a bone of another one, with one local transform per bone of its own
    /// (missing ones are the rest pose): `parent_bone_world` is that bone's world
    /// transform (`CGrannyModelInstance::UpdateWorldPose` passes it to Granny as the pose's offset).
    pub fn attached(skeleton: &Skeleton, parent_bone_world: &AffineTransform, local_transforms: &[BoneTransform]) -> Self {
        Self::from_world_transforms(skeleton, skeleton.world_transforms_from(parent_bone_world, local_transforms))
    }

    /// Model space transform of every bone.
    pub fn world_transforms(&self) -> &[AffineTransform] {
        &self.world_transforms
    }

    /// Bind pose to posed model space, one per bone.
    pub fn skinning_transforms(&self) -> &[AffineTransform] {
        &self.skinning_transforms
    }
}

/// The size of a model that hangs on a bone, taken around a point of the body's model space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AttachmentScale {
    /// Factors along the body's own axes, not the bone's.
    pub factors: [f32; 3],
    /// What stays in place while everything else moves toward it or away from it.
    pub center: ScaleCenter,
}

/// The point an [`AttachmentScale`] leaves where it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScaleCenter {
    /// The bone the part hangs on.
    Bone,
    /// A point at the bone's height: `x_from_bone` beside it and `y` from the body's middle.
    BesideBone { x_from_bone: f32, y: f32 },
}

impl AttachmentScale {
    /// The transform of model space that scales a part whose bone is at `bone_position`.
    pub fn transform(&self, bone_position: [f32; 3]) -> AffineTransform {
        let center = match self.center {
            ScaleCenter::Bone => bone_position,
            ScaleCenter::BesideBone { x_from_bone, y } => [bone_position[0] + x_from_bone, y, bone_position[2]],
        };
        let linear = std::array::from_fn(|row| std::array::from_fn(|column| if row == column { self.factors[row] } else { 0.0 }));
        AffineTransform { linear, translation: std::array::from_fn(|axis| center[axis] * (1.0 - self.factors[axis])) }
    }
}

/// The pose of one mesh of a part: which skeleton bone each of its bindings means, and their current matrices.
struct PosedMesh {
    binding: BoneBindingMap,
    bone_matrices: Vec<BoneMatrix>,
}

/// How a part follows the body's skeleton.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartMount {
    /// Bound to the body's bones by name; deforms with the body's pose (the body itself, hair).
    Linked,
    /// Hangs on this bone of the body and keeps the rest pose of its own skeleton (weapons).
    Attached { parent_bone_index: usize },
}

/// The sphere map polished armor mirrors, and the one polished weapons mirror (`bSphereMapIndex` 0 and 1 in
/// `CActorInstance::SetShape` and `CActorInstance::AttachWeapon`).
const ARMOR_SPHERE_MAP_INDEX: usize = 0;
const WEAPON_SPHERE_MAP_INDEX: usize = 1;

/// For every material part: whether one of `skins` names its texture as the one to replace (paths compared as the
/// packs spell them, so case and slashes do not matter).
fn skinned_surfaces(parts: &[GeometryPart], skins: &[SkinReplacement]) -> Vec<bool> {
    let skin_sources: Vec<String> = skins.iter().map(|skin| normalized_pack_path(&skin.source)).collect();
    parts.iter().map(|part| part.texture_path.as_deref().is_some_and(|texture_path| skin_sources.contains(&normalized_pack_path(texture_path)))).collect()
}

struct ModelPart {
    geometry: Arc<SkinnedModelGeometry>,
    materials: ModelMaterials,
    mount: PartMount,
    /// The size of an attached part; `None` keeps the model's own.
    scale: Option<AttachmentScale>,
    /// The motion an attached part plays by itself, over and over (the wings among the sashes).
    own_motion: Option<AnimationPlayback>,
    /// One per mesh of the geometry.
    meshes: Vec<PosedMesh>,
    /// For every mesh, for every material part of it: whether a skin names its texture as the one to replace. The
    /// skin of an armor's own model replaces the texture with itself; it still marks the surface as the armor's.
    is_skinned: Vec<Vec<bool>>,
    /// For every mesh, for every material part of it: how it shines; empty until the part is polished.
    shines: Vec<Vec<Option<SurfaceShine>>>,
}

impl ModelPart {
    /// The skeleton the part's meshes are posed with: the body's for linked parts, its own for attached ones.
    fn load(resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, pack_path: &str, skins: &[SkinReplacement], mount: PartMount, body_skeleton: Option<&Skeleton>) -> Result<(Self, Vec<String>)> {
        let geometry = resources.skinned_model_geometry(context, pack_path)?;
        // The geometry is shared; the textures this use draws it with are its own.
        let skinned_parts: Vec<Vec<GeometryPart>> = geometry.meshes.iter().map(|mesh| mesh.parts.iter().map(|part| part.with_replaced_texture(skins)).collect()).collect();
        let is_skinned = geometry.meshes.iter().map(|mesh| skinned_surfaces(&mesh.parts, skins)).collect();
        let materials = ModelMaterials::load(resources, context, renderer, skinned_parts.iter().map(Vec::as_slice))?;
        let binding_skeleton = match mount {
            PartMount::Linked => body_skeleton.or(geometry.main_skeleton()),
            PartMount::Attached { .. } => geometry.main_skeleton(),
        };
        let mut warnings = materials.warnings.clone();
        let meshes = geometry
            .meshes
            .iter()
            .map(|mesh| {
                let binding = binding_skeleton.map(|skeleton| BoneBindingMap::resolve(&mesh.bone_bindings, skeleton)).unwrap_or_default();
                if !binding.unresolved_bone_names.is_empty() {
                    warnings.push(format!("{}: '{}' mesh'inin {} kemiği iskelette yok (kök kemiği izleyecek): {}", geometry.pack_path, mesh.name, binding.unresolved_bone_names.len(), binding.unresolved_bone_names.join(", ")));
                }
                PosedMesh { binding, bone_matrices: Vec::new() }
            })
            .collect();
        Ok((Self { geometry, materials, mount, scale: None, own_motion: None, meshes, is_skinned, shines: Vec::new() }, warnings))
    }

    /// Makes surfaces of the part shine with `power` (an item's shininess; nothing shines at zero): those whose
    /// texture a skin names when `skinned_surfaces_only`, all of them otherwise.
    fn polish(&mut self, power: f32, sphere_map_index: usize, skinned_surfaces_only: bool) {
        let shine = (power > 0.0).then_some(SurfaceShine { power, sphere_map_index });
        self.shines = self.is_skinned.iter().map(|mesh| mesh.iter().map(|is_skinned| shine.filter(|_| *is_skinned || !skinned_surfaces_only)).collect()).collect();
    }

    /// How the material part `part_index` of mesh `mesh_index` shines.
    fn shine_of(&self, mesh_index: usize, part_index: usize) -> Option<SurfaceShine> {
        self.shines.get(mesh_index).and_then(|mesh| mesh.get(part_index)).copied().flatten()
    }

    /// Recomputes the meshes' bone matrices for the body's pose.
    fn follow(&mut self, body_pose: &SkeletonPose) {
        let attached_pose;
        let skinning_transforms = match self.mount {
            PartMount::Linked => body_pose.skinning_transforms(),
            PartMount::Attached { parent_bone_index } => {
                let bone_world = body_pose.world_transforms().get(parent_bone_index).copied().unwrap_or(AffineTransform::IDENTITY);
                let parent_bone_world = self.scale.map_or(bone_world, |scale| scale.transform(bone_world.translation).after(&bone_world));
                attached_pose = match self.geometry.main_skeleton() {
                    Some(skeleton) => {
                        let local_transforms = self.own_motion.as_ref().map(|playback| playback.sample(skeleton)).unwrap_or_default();
                        SkeletonPose::attached(skeleton, &parent_bone_world, &local_transforms)
                    }
                    // Without bones of its own the part is carried by the parent bone as it is.
                    None => SkeletonPose { skinning_transforms: vec![parent_bone_world], world_transforms: vec![parent_bone_world] },
                };
                attached_pose.skinning_transforms()
            }
        };
        for mesh in &mut self.meshes {
            mesh.binding.write_palette(skinning_transforms, &mut mesh.bone_matrices);
        }
    }
}

/// Names one part of an [`AnimatedModel`] (what `add_linked_part` and `attach_part` return).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PartHandle(usize);

/// A model with a skeleton, in a pose, ready to draw. See the module documentation.
pub struct AnimatedModel {
    /// Slot 0 is the body; removed parts leave their slot empty so handles stay valid.
    parts: Vec<Option<ModelPart>>,
    /// Position of the character's skeleton in the body geometry's skeletons.
    skeleton_index: usize,
    pose: SkeletonPose,
    /// Its glossy surfaces catch the sun's glint.
    catches_sun_glint: bool,
    /// Human readable notes about what could not be loaded or bound.
    pub warnings: Vec<String>,
}

impl AnimatedModel {
    /// The body is always the first part.
    pub const BODY: PartHandle = PartHandle(0);

    /// Loads the body model at `body_pack_path` (a `.gr2` file) with its textures; the model starts in its bind
    /// pose. The body's skeleton becomes the skeleton every pose is given for.
    pub fn load(resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, body_pack_path: &str) -> Result<Self> {
        Self::load_with_skins(resources, context, renderer, body_pack_path, &[])
    }

    /// [`load`](Self::load) with some of the body's textures replaced (the same armour model in another color).
    pub fn load_with_skins(resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, body_pack_path: &str, skins: &[SkinReplacement]) -> Result<Self> {
        let (body, warnings) = ModelPart::load(resources, context, renderer, body_pack_path, skins, PartMount::Linked, None)?;
        let Some(skeleton_index) = body.geometry.main_skeleton_index() else { bail!("'{}' içinde iskelet yok; hareketli çizilemez", body.geometry.pack_path) };
        let mut model = Self { parts: vec![Some(body)], skeleton_index, pose: SkeletonPose::default(), catches_sun_glint: false, warnings };
        model.apply_bind_pose();
        Ok(model)
    }

    fn body(&self) -> &ModelPart {
        self.parts[Self::BODY.0].as_ref().expect("the body is never removed")
    }

    /// The skeleton poses are given for: the body's.
    pub fn skeleton(&self) -> &Skeleton {
        &self.body().geometry.skeletons[self.skeleton_index]
    }

    /// The shared geometry of the body.
    pub fn body_geometry(&self) -> &Arc<SkinnedModelGeometry> {
        &self.body().geometry
    }

    fn add_part(&mut self, part: ModelPart, warnings: Vec<String>) -> PartHandle {
        self.warnings.extend(warnings);
        self.parts.push(Some(part));
        let handle = PartHandle(self.parts.len() - 1);
        self.follow_pose();
        handle
    }

    /// Adds a model that is bound to the body's bones by name and deforms with the body (hair, a separate head).
    /// Bones the body does not have are reported in [`warnings`](Self::warnings) and follow the root.
    pub fn add_linked_part(&mut self, resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, pack_path: &str) -> Result<PartHandle> {
        self.add_linked_part_with_skins(resources, context, renderer, pack_path, &[])
    }

    /// [`add_linked_part`](Self::add_linked_part) with some of the part's textures replaced (a hair style in
    /// another color).
    pub fn add_linked_part_with_skins(&mut self, resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, pack_path: &str, skins: &[SkinReplacement]) -> Result<PartHandle> {
        let (part, warnings) = ModelPart::load(resources, context, renderer, pack_path, skins, PartMount::Linked, Some(self.skeleton()))?;
        Ok(self.add_part(part, warnings))
    }

    /// Hangs a model on the bone of the body called `bone_name` (a weapon on `equip_right`); it follows that bone
    /// rigidly, in the rest pose of its own skeleton until it is given a motion.
    pub fn attach_part(&mut self, resources: &ResourceManager, context: &GpuContext, renderer: &Renderer, pack_path: &str, bone_name: &str) -> Result<PartHandle> {
        let parent_bone_index = self.skeleton().bone_index(bone_name).with_context(|| format!("'{}' iskeletinde '{bone_name}' adlı kemik yok", self.body().geometry.pack_path))?;
        let (part, warnings) = ModelPart::load(resources, context, renderer, pack_path, &[], PartMount::Attached { parent_bone_index }, None)?;
        Ok(self.add_part(part, warnings))
    }

    /// Polishes the body as an armor of shininess `power` does (`CActorInstance::SetShape`): the surfaces whose
    /// texture the armor's skins name (`CGrannyMaterial::IsIn` looks for the skin's source texture) mirror the armor sphere map where their texture is glossy. Armor without
    /// skins, and a power of zero, polish nothing.
    pub fn polish_armor(&mut self, power: f32) {
        if let Some(body) = self.parts[Self::BODY.0].as_mut() {
            body.polish(power, ARMOR_SPHERE_MAP_INDEX, true);
        }
    }

    /// Polishes an attached part as a weapon of shininess `power` is (`CActorInstance::AttachWeapon`): every
    /// surface of it mirrors the weapon sphere map where its texture is glossy.
    pub fn polish_weapon(&mut self, handle: PartHandle, power: f32) {
        if let Some(Some(part)) = self.parts.get_mut(handle.0) {
            part.polish(power, WEAPON_SPHERE_MAP_INDEX, false);
        }
    }

    /// Lets the glossy surfaces of the model and all its parts catch the small, sharp glint of the sun: what players
    /// wear. A deliberate difference from the old client, where everybody catches it: people and animals nobody polished
    /// looked varnished (the user's wish, 2026-12-27).
    pub fn catch_sun_glint(&mut self) {
        self.catches_sun_glint = true;
    }

    /// Gives an attached part another size (the shoulder sash, which is made for the largest body).
    pub fn scale_part(&mut self, handle: PartHandle, scale: AttachmentScale) {
        if let Some(Some(part)) = self.parts.get_mut(handle.0) {
            part.scale = Some(scale);
            part.follow(&self.pose);
        }
    }

    /// Lets an attached part play `clip` over and over, whatever the body does
    /// (`CGrannyModelInstance::SetMotionPointer`); [`advance_own_motions`](Self::advance_own_motions) moves it on.
    pub fn play_own_motion(&mut self, handle: PartHandle, clip: Arc<AnimationClip>) {
        if let Some(Some(part)) = self.parts.get_mut(handle.0) {
            part.own_motion = Some(AnimationPlayback::new(clip, PlaybackMode::Looping));
        }
    }

    /// Moves the parts' own motions on; they show with the next pose.
    pub fn advance_own_motions(&mut self, delta_seconds: f32) {
        self.parts.iter_mut().flatten().filter_map(|part| part.own_motion.as_mut()).for_each(|playback| playback.advance(delta_seconds));
    }

    /// Takes a linked or attached part off again (changing the weapon, the hair). The body stays; asking to remove
    /// it, or a part that is already gone, does nothing.
    pub fn remove_part(&mut self, handle: PartHandle) {
        if handle != Self::BODY
            && let Some(slot) = self.parts.get_mut(handle.0)
        {
            *slot = None;
        }
    }

    /// Number of parts the model currently has, the body included.
    pub fn part_count(&self) -> usize {
        self.parts.iter().flatten().count()
    }

    /// Recomputes every part's bone matrices from the current pose.
    fn follow_pose(&mut self) {
        for part in self.parts.iter_mut().flatten() {
            part.follow(&self.pose);
        }
    }

    fn set_pose(&mut self, pose: SkeletonPose) {
        self.pose = pose;
        self.follow_pose();
    }

    /// Back to the pose the meshes were modelled in.
    pub fn apply_bind_pose(&mut self) {
        self.set_pose(SkeletonPose::bind(self.skeleton()));
    }

    /// Poses the model as `animation` has it at `time_seconds` (clamped to the animation; one that loops is
    /// shown by [`apply_playback`](Self::apply_playback)).
    pub fn apply_animation(&mut self, animation: &Animation, time_seconds: f32) {
        self.apply_local_transforms(&animation.sample_skeleton(self.skeleton(), time_seconds));
    }

    /// Poses the model as `playback` has it now.
    pub fn apply_playback(&mut self, playback: &AnimationPlayback) {
        self.apply_local_transforms(&playback.sample(self.skeleton()));
    }

    /// Poses the model with one local transform per bone of [`skeleton`](Self::skeleton) (missing ones are the rest
    /// pose): an animation sample, or a blend of several.
    pub fn apply_local_transforms(&mut self, local_transforms: &[BoneTransform]) {
        self.set_pose(SkeletonPose::from_local_transforms(self.skeleton(), local_transforms));
    }

    pub fn pose(&self) -> &SkeletonPose {
        &self.pose
    }

    /// Where the bone called `bone_name` is in the current pose, in model space (for effects and name tags that
    /// follow a bone; the client: `CGraphicThingInstance::GetBoneMatrix`).
    pub fn bone_world_matrix(&self, bone_name: &str) -> Option<Mat4> {
        let transform = self.pose.world_transforms().get(self.skeleton().bone_index(bone_name)?)?;
        Some(Mat4::from_cols_array_2d(&transform.to_column_major_matrix()))
    }

    /// Smallest box around the body and its linked parts in their bind pose, in model space: a stable size for
    /// framing and culling (a pose moves the limbs inside and a little beyond it).
    pub fn bind_bounds(&self) -> (Vec3, Vec3) {
        self.parts.iter().flatten().filter(|part| part.mount == PartMount::Linked).map(|part| part.geometry.bounds).reduce(|(minimum, maximum), (low, high)| (minimum.min(low), maximum.max(high))).unwrap_or((Vec3::ZERO, Vec3::ZERO))
    }

    /// Pack paths of the textures of every part.
    pub fn texture_paths(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().flatten().flat_map(|part| part.materials.texture_paths.iter().map(String::as_str))
    }

    /// Switches every material between opaque and alpha cutout drawing.
    pub fn set_alpha_mode(&mut self, alpha_mode: AlphaMode) {
        for part in self.parts.iter_mut().flatten() {
            part.materials.set_alpha_mode(alpha_mode);
        }
    }

    /// Adds every part to `draw_list` in the current pose, at the place `model_matrix` puts the model.
    pub fn draw<'model>(&'model self, draw_list: &mut DrawList<'model>, model_matrix: Mat4) {
        self.draw_tinted(draw_list, model_matrix, MeshDraw::UNTINTED);
    }

    /// [`draw`](Self::draw) with the texture colors multiplied by `tint` (RGBA).
    pub fn draw_tinted<'model>(&'model self, draw_list: &mut DrawList<'model>, model_matrix: Mat4, tint: [f32; 4]) {
        for part in self.parts.iter().flatten() {
            for (mesh_index, (mesh, posed)) in part.geometry.meshes.iter().zip(&part.meshes).enumerate() {
                for (part_index, (geometry_part, material)) in mesh.parts.iter().zip(part.materials.of_mesh(mesh_index)).enumerate() {
                    draw_list.draw_skinned_mesh(SkinnedMeshDraw { mesh: &mesh.mesh, index_range: geometry_part.index_range.clone(), material, bone_matrices: &posed.bone_matrices, model_matrix, tint, shine: part.shine_of(mesh_index, part_index), catches_sun_glint: self.catches_sun_glint });
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/client/app/animated_model.rs"]
mod tests;
