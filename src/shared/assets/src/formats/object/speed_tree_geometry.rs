//! Drawable geometry of a SpeedTree `.spt` tree as plain data (no GPU types): the trunk and branches as an indexed
//! triangle mesh, the fronds (textured cards standing in for small branches) as a second mesh, the leaves as camera
//! facing cards, a billboard for the far distance, levels of detail for all of them and the wind attributes.
//!
//! # How faithful this is
//!
//! A `.spt` file holds no mesh, only parameters; the client hands it to the closed SpeedTreeRT library
//! (`SpeedTreeLib/SpeedTreeWrapper.cpp`: `LoadTree`, `Compute`, `GetGeometry`), which grows the tree with its own
//! random number generator. That generator and the exact order of its draws are not known, so **this module does
//! not reproduce the original branch for branch**. It grows a tree by the same rules from the same parameters, and
//! deterministically: the same file always gives the same tree. The rules were measured on the output of the
//! original library for all trees of the packs (run once outside the product as a reference):
//!
//! * a branch gets `floor(frequency x length / tree size)` children at random positions between the level's first
//!   and last child position;
//! * a child's length, base radius and start angle are `minimum + (maximum - minimum) x profile(x)` plus a random
//!   offset of up to the variance, x being the child's position between first and last (0 ..= 1); lengths and radii
//!   are fractions of the tree size; the angle is measured from the parent's direction; the child is never thicker
//!   than the parent where it starts;
//! * every segment of a branch is turned at random around the branch's heading by up to the disturbance curve's
//!   variance (in degrees) times its value, and positive gravity bends the heading towards the sky at every joint
//!   (the two constants below were fitted to the original's turns between segments and to how far its branches
//!   rise);
//! * the last branch level describes leaves: each "branch" of it is one leaf at the end of a stem, and a leaf
//!   closer than `spacing tolerance x mean leaf size` to an earlier leaf is dropped;
//! * branches from the frond level on are drawn as fronds when fronds are enabled;
//! * wind weight is `flexibility x flexibility scale(t)^2` on top of the parent's weight where the branch starts,
//!   zero below the wind level; fronds and leaves take the weight of the point they hang on; the wind matrix index
//!   cycles over the branches of the trunk and is inherited;
//! * a lower level of detail is a prefix of the index list (largest branches first; the count per level is an
//!   estimate), leaf levels of detail are fewer, larger leaves (`1 + level x size increase`).
//!
//! Not generated: trunk flares and roots, the leaf rocking tables, the self shadow coordinates and the 360 degree
//! billboard sequence (only its first image is used).
//!
//! # Conventions
//!
//! Z is up, units are centimetres, the tree stands on the origin. Triangles are counter clockwise seen from
//! outside. Texture coordinates have their origin at the top left (`v = 1 - file v`, the client's
//! `SetTextureFlip(true)`); bark coordinates run past 0 ..= 1 and need wrapping, leaf / frond / billboard coordinates
//! address the composite atlas.

use std::collections::HashMap;
use std::f32::consts::{PI, SQRT_2, TAU};

use super::speed_tree::{AtlasCorners, SpeedTree};
use super::speed_tree_parameters::{BranchLevel, FrondKind, SpeedTreeParameters};
use crate::formats::format_error::FormatError;

/// How many wind matrices the client animates (`c_nNumWindMatrices`); wind matrix indices are below this.
pub const WIND_MATRIX_COUNT: u8 = 4;
/// Share of "straight up" added to a branch's direction at every joint per unit of gravity (fitted to the rise of
/// the original's branches: about 0.2 radians per joint for a level branch with gravity 1). Being per joint, it
/// keeps long, strongly disturbed branches (25 segments in the redwoods) heading upwards as the original does.
const GRAVITY_GAIN: f32 = 0.2;
/// Share of the disturbance angle one segment is turned by: two neighbouring segments turned independently differ
/// by about the square root of two times that, which is the turn the original shows between segments.
const DISTURBANCE_SHARE: f32 = 0.7;
/// Exponent linking the leaf size growth of a level of detail to the share of leaves it keeps (measured).
const LEAF_REDUCTION_EXPONENT: f32 = 1.45;
/// Share of the leaf level's length a leaf stands off its branch. With the full length the spacing rule lets a
/// third more leaves through than the original has, with none a quarter fewer; half gives the same count
/// (median over all trees of the packs).
const LEAF_STEM_SHARE: f32 = 0.5;
/// Limits that keep a damaged or extreme file from producing an unusable amount of geometry.
const MAXIMUM_BRANCH_COUNT: usize = 6_000;
const MAXIMUM_LEAF_COUNT: usize = 20_000;
const MAXIMUM_LEAF_CANDIDATE_COUNT: usize = 400_000;
const MAXIMUM_SEGMENT_COUNT: u32 = 64;
const MINIMUM_CROSS_SECTION_SEGMENT_COUNT: u32 = 3;
const UP: Vector = [0.0, 0.0, 1.0];

type Vector = [f32; 3];

fn add(left: Vector, right: Vector) -> Vector {
    [left[0] + right[0], left[1] + right[1], left[2] + right[2]]
}

fn subtract(left: Vector, right: Vector) -> Vector {
    [left[0] - right[0], left[1] - right[1], left[2] - right[2]]
}

fn scale(vector: Vector, factor: f32) -> Vector {
    [vector[0] * factor, vector[1] * factor, vector[2] * factor]
}

fn dot(left: Vector, right: Vector) -> f32 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

fn cross(left: Vector, right: Vector) -> Vector {
    [left[1] * right[2] - left[2] * right[1], left[2] * right[0] - left[0] * right[2], left[0] * right[1] - left[1] * right[0]]
}

fn length(vector: Vector) -> f32 {
    dot(vector, vector).sqrt()
}

/// The unit vector along `vector`, or `fallback` when it has no usable length.
fn normalize_or(vector: Vector, fallback: Vector) -> Vector {
    let size = length(vector);
    if size.is_finite() && size > 1e-12 { scale(vector, 1.0 / size) } else { fallback }
}

/// A unit vector at a right angle to the unit vector `direction`.
fn any_perpendicular(direction: Vector) -> Vector {
    let helper = if direction[2].abs() < 0.9 { UP } else { [1.0, 0.0, 0.0] };
    normalize_or(cross(helper, direction), [1.0, 0.0, 0.0])
}

/// `vector` turned by `angle` radians around the unit vector `axis` (Rodrigues).
fn rotate_around(vector: Vector, axis: Vector, angle: f32) -> Vector {
    let (sine, cosine) = angle.sin_cos();
    add(add(scale(vector, cosine), scale(cross(axis, vector), sine)), scale(axis, dot(axis, vector) * (1.0 - cosine)))
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

/// The deterministic random numbers of one tree (SplitMix64): the same seed gives the same tree on every machine.
struct RandomSequence(u64);

impl RandomSequence {
    fn new(seed: u32) -> Self {
        Self(u64::from(seed) ^ 0x5DEE_CE66_D1CE_4E5B)
    }

    /// Uniform in 0 ..< 1.
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^= mixed >> 31;
        (mixed >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform in -magnitude ..= magnitude.
    fn symmetric(&mut self, magnitude: f32) -> f32 {
        (self.unit() * 2.0 - 1.0) * magnitude
    }

    fn index(&mut self, count: usize) -> usize {
        ((self.unit() * count as f32) as usize).min(count.saturating_sub(1))
    }
}

/// One corner of the branch or frond mesh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TreeVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub texture_coordinate: [f32; 2],
    /// 0 stands still, 1 follows its wind matrix fully.
    pub wind_weight: f32,
    /// Which of the [`WIND_MATRIX_COUNT`] wind matrices moves the vertex.
    pub wind_matrix_index: u8,
}

/// An indexed triangle list whose levels of detail are prefixes of the index list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TreeMesh {
    pub vertices: Vec<TreeVertex>,
    /// Three indices per triangle, the largest parts first.
    pub indices: Vec<u32>,
    /// How many indices each level of detail draws, the most detailed level first; the last may be 0.
    pub level_of_detail_index_counts: Vec<usize>,
}

impl TreeMesh {
    /// The indices of one level of detail (0 = most detailed); levels past the last give the last.
    pub fn indices_of_level(&self, level_of_detail: usize) -> &[u32] {
        let count = self.level_of_detail_index_counts.get(level_of_detail).or(self.level_of_detail_index_counts.last()).copied().unwrap_or(self.indices.len());
        &self.indices[..count.min(self.indices.len())]
    }
}

/// One leaf: a card that always faces the camera, anchored at `center`.
#[derive(Debug, Clone, PartialEq)]
pub struct LeafCard {
    pub center: [f32; 3],
    /// Points out of the crown; for lighting only, the card itself faces the camera.
    pub normal: [f32; 3],
    /// Width and height in centimetres.
    pub size: [f32; 2],
    /// The point of the card on `center`, as fractions of width / height from the left / bottom edge.
    pub origin: [f32; 2],
    /// Index into the leaf textures of the file.
    pub texture_index: usize,
    /// In the composite atlas, in the corner order of [`LeafCard::corners`].
    pub texture_coordinates: [[f32; 2]; 4],
    pub color: [f32; 4],
    pub wind_weight: f32,
    pub wind_matrix_index: u8,
}

impl LeafCard {
    /// The corners (top left, top right, bottom right, bottom left) of the card for a camera whose unit right and
    /// up vectors are given, with the card enlarged by `size_scale` (see [`LeafLevelOfDetail::size_scale`]).
    pub fn corners(&self, camera_right: [f32; 3], camera_up: [f32; 3], size_scale: f32) -> [[f32; 3]; 4] {
        let (width, height) = (self.size[0] * size_scale, self.size[1] * size_scale);
        let (left, right) = (-self.origin[0] * width, (1.0 - self.origin[0]) * width);
        let (bottom, top) = (-self.origin[1] * height, (1.0 - self.origin[1]) * height);
        let corner = |horizontal: f32, vertical: f32| add(self.center, add(scale(camera_right, horizontal), scale(camera_up, vertical)));
        [corner(left, top), corner(right, top), corner(right, bottom), corner(left, bottom)]
    }
}

/// Which leaves one level of detail draws and how much larger it draws them.
#[derive(Debug, Clone, PartialEq)]
pub struct LeafLevelOfDetail {
    /// Indices into [`TreeGeometry::leaves`].
    pub leaf_indices: Vec<u32>,
    pub size_scale: f32,
}

/// The whole tree as one camera facing image, for the far distance: a quad from `-half_width` to `half_width`
/// along the camera's right vector and from the ground to `height`.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeBillboard {
    pub half_width: f32,
    pub height: f32,
    /// In the composite atlas: top left, top right, bottom right, bottom left. `None` when the file has no image.
    pub texture_coordinates: Option<[[f32; 2]; 4]>,
}

/// Pack paths of the textures (lowercase, `/`), by the client's rule: the `.spt`'s folder, the texture's file
/// name, `.dds`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TreeTexturePaths {
    /// Bark, on [`TreeGeometry::branches`]. Missing for shrubs made of leaves and fronds only.
    pub branch: Option<String>,
    /// The atlas the client draws leaves, fronds and the billboard from.
    pub composite: Option<String>,
    /// The single leaf images the atlas was made from (the client does not load them).
    pub leaves: Vec<String>,
    pub frond: Option<String>,
    pub self_shadow: Option<String>,
}

impl TreeTexturePaths {
    pub fn resolve(speed_tree_path: &str, tree: &SpeedTree) -> Self {
        let resolve = |name: &String| SpeedTree::texture_path(speed_tree_path, name);
        Self {
            branch: tree.branch_texture.as_ref().map(resolve),
            composite: tree.composite_texture.as_ref().map(resolve),
            leaves: tree.leaf_textures.iter().map(resolve).collect(),
            frond: tree.frond_texture.as_ref().map(resolve),
            self_shadow: tree.self_shadow_texture.as_ref().map(resolve),
        }
    }
}

/// What a placed tree overrides.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GenerationOptions {
    /// The tree size in centimetres (the map object's `TreeSize` when it is not negative); the file's otherwise.
    pub size: Option<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TreeGeometry {
    /// The size the tree was grown with.
    pub size: f32,
    pub branches: TreeMesh,
    pub fronds: TreeMesh,
    /// Every leaf of the most detailed level.
    pub leaves: Vec<LeafCard>,
    /// The most detailed level first; never empty.
    pub leaf_levels_of_detail: Vec<LeafLevelOfDetail>,
    pub billboard: TreeBillboard,
    /// Minimum and maximum corner over branches, fronds and leaf cards.
    pub bounding_box: [[f32; 3]; 2],
    /// Empty unless the tree was made by [`TreeGeometry::from_file`].
    pub textures: TreeTexturePaths,
}

/// One point of a grown branch.
#[derive(Debug, Clone, Copy)]
struct PathPoint {
    position: Vector,
    direction: Vector,
    radius: f32,
    wind_weight: f32,
    /// Length of the branch up to this point.
    distance: f32,
}

/// The centre line of one grown branch.
#[derive(Debug, Clone)]
struct BranchPath {
    level_index: usize,
    points: Vec<PathPoint>,
    length: f32,
    wind_matrix_index: u8,
}

impl BranchPath {
    /// The branch at `fraction` (0 ..= 1) of its length.
    fn sample(&self, fraction: f32) -> PathPoint {
        let scaled = fraction.clamp(0.0, 1.0) * (self.points.len() - 1) as f32;
        let index = (scaled as usize).min(self.points.len().saturating_sub(2));
        let (start, end) = (self.points[index], self.points[(index + 1).min(self.points.len() - 1)]);
        let blend = scaled - index as f32;
        let mix = |from: f32, to: f32| from + (to - from) * blend;
        PathPoint {
            position: add(start.position, scale(subtract(end.position, start.position), blend)),
            direction: normalize_or(add(scale(start.direction, 1.0 - blend), scale(end.direction, blend)), start.direction),
            radius: mix(start.radius, end.radius),
            wind_weight: mix(start.wind_weight, end.wind_weight),
            distance: mix(start.distance, end.distance),
        }
    }

    /// What orders branches for the levels of detail: the thick, long ones stay longest.
    fn volume(&self) -> f32 {
        self.length * self.points[0].radius * self.points[0].radius
    }
}

/// Where a branch starts and how it sets out.
struct BranchStart {
    position: Vector,
    direction: Vector,
    length: f32,
    radius: f32,
    wind_weight: f32,
    flexibility: f32,
    wind_matrix_index: u8,
}

/// Grows the branches and leaves of one tree; the meshes are built from its lists afterwards.
struct TreeGrower<'parameters> {
    parameters: &'parameters SpeedTreeParameters,
    size: f32,
    random: RandomSequence,
    tubes: Vec<BranchPath>,
    fronds: Vec<BranchPath>,
    leaves: Vec<LeafCard>,
    /// Accepted leaves by grid cell of one leaf spacing, for the spacing test.
    leaf_cells: HashMap<[i32; 3], Vec<u32>>,
    leaf_spacing: f32,
    remaining_leaf_candidates: usize,
    next_wind_matrix_index: u8,
}

impl<'parameters> TreeGrower<'parameters> {
    fn new(parameters: &'parameters SpeedTreeParameters, size: f32) -> Self {
        let textures = &parameters.leaf_textures;
        let mean_leaf_dimension = if textures.is_empty() { 0.0 } else { textures.iter().map(|texture| (texture.size[0] + texture.size[1]) * 0.5).sum::<f32>() / textures.len() as f32 };
        Self {
            parameters,
            size,
            random: RandomSequence::new(parameters.seed),
            tubes: Vec::new(),
            fronds: Vec::new(),
            leaves: Vec::new(),
            leaf_cells: HashMap::new(),
            leaf_spacing: finite_or(parameters.leaf_spacing_tolerance * mean_leaf_dimension * size, 0.0).max(0.0),
            remaining_leaf_candidates: MAXIMUM_LEAF_CANDIDATE_COUNT,
            next_wind_matrix_index: 0,
        }
    }

    fn grow(&mut self) {
        let Some(trunk_level) = self.parameters.branch_levels.first() else {
            return;
        };
        let length = self.size * self.varied(trunk_level.length.value(0.0), trunk_level.length.variance);
        let radius = self.size * self.varied(trunk_level.radius.value(0.0), trunk_level.radius.variance);
        let start = BranchStart { position: [0.0; 3], direction: UP, length, radius, wind_weight: 0.0, flexibility: trunk_level.flexibility.value(0.0), wind_matrix_index: 0 };
        let trunk = self.grow_branch(0, &start);
        self.grow_children(&trunk);
        // With a frond level of 0 (shrubs made of fronds only) the original has no branch mesh at all.
        if self.is_frond_level(0) { self.fronds.push(trunk) } else { self.tubes.insert(0, trunk) }
    }

    /// `value` moved at random by up to `variance`. A variance larger than the value must not make the quantity
    /// vanish (trunks of 0.03 tree sizes with a variance of 0.05 exist and the original keeps them): an offset
    /// that would more than halve the value is applied upwards instead.
    fn varied(&mut self, value: f32, variance: f32) -> f32 {
        let offset = self.random.symmetric(variance);
        let moved = if value + offset < value * 0.5 { value + offset.abs() } else { value + offset };
        finite_or(moved, 0.0).max(0.0)
    }

    /// The undisturbed heading of a branch after one joint at `along` (0 ..= 1) of its length: pulled towards the
    /// sky by the gravity.
    fn pulled_by_gravity(level: &BranchLevel, heading: Vector, along: f32) -> Vector {
        let gravity = finite_or(level.gravity.value(along), 0.0).clamp(-5.0, 5.0) * GRAVITY_GAIN;
        normalize_or(add(heading, scale(UP, gravity)), heading)
    }

    /// The direction of one segment: the heading turned at random by up to the disturbance curve's variance
    /// (degrees) times its value. Every segment is turned on its own, so a branch wiggles around its heading
    /// instead of wandering off (the original's turns between segments are large while its branches end up
    /// pointing nearly where they started).
    fn disturbed(&mut self, level: &BranchLevel, heading: Vector, along: f32) -> Vector {
        let disturbance = finite_or(level.disturbance.value(along), 0.0).clamp(-1.0, 1.0);
        let turn_limit = (finite_or(level.disturbance.variance, 0.0).clamp(0.0, 90.0) * disturbance * DISTURBANCE_SHARE).to_radians();
        let first_axis = any_perpendicular(heading);
        let second_axis = cross(heading, first_axis);
        rotate_around(rotate_around(heading, first_axis, self.random.symmetric(turn_limit)), second_axis, self.random.symmetric(turn_limit))
    }

    fn is_frond_level(&self, level_index: usize) -> bool {
        self.parameters.frond.enabled && level_index as u64 >= u64::from(self.parameters.frond.first_level)
    }

    fn grow_branch(&mut self, level_index: usize, start: &BranchStart) -> BranchPath {
        let level = &self.parameters.branch_levels[level_index];
        let segment_count = level.segment_count.clamp(1, MAXIMUM_SEGMENT_COUNT);
        let step = start.length / segment_count as f32;
        let moved_by_wind = level_index as u64 >= u64::from(self.parameters.wind_level) && !self.is_frond_level(level_index);
        // `heading` is where the branch is going, `direction` where the current segment points.
        let (mut position, mut heading, mut direction) = (start.position, start.direction, start.direction);
        let mut points = Vec::with_capacity(segment_count as usize + 1);
        for segment in 0..=segment_count {
            let along = segment as f32 / segment_count as f32;
            let flexibility_share = finite_or(level.flexibility_scale.value(along), 0.0);
            let own_weight = if moved_by_wind { start.flexibility * flexibility_share * flexibility_share } else { 0.0 };
            points.push(PathPoint {
                position,
                direction,
                radius: start.radius * finite_or(level.radius_scale.value(along), 1.0).max(0.0),
                wind_weight: finite_or(start.wind_weight + own_weight, 0.0).clamp(0.0, 1.0),
                distance: step * segment as f32,
            });
            if segment < segment_count {
                // The branch leaves its parent at the start angle; it bends at the joints between its segments.
                if segment > 0 {
                    heading = Self::pulled_by_gravity(level, heading, along);
                    direction = self.disturbed(level, heading, along);
                }
                position = add(position, scale(direction, step));
            }
        }
        BranchPath { level_index, points, length: start.length, wind_matrix_index: start.wind_matrix_index }
    }

    /// Grows what hangs on `parent`: branches of the next level, or leaves when the next level is the last.
    fn grow_children(&mut self, parent: &BranchPath) {
        let levels = &self.parameters.branch_levels;
        let child_level_index = parent.level_index + 1;
        let Some(child_level) = levels.get(child_level_index) else {
            return;
        };
        let parent_level = &levels[parent.level_index];
        let children_are_leaves = child_level_index + 1 == levels.len();
        let wanted = finite_or(parent_level.child_frequency * parent.length / self.size, 0.0).max(0.0).floor();
        let count = (wanted.min(MAXIMUM_LEAF_CANDIDATE_COUNT as f32)) as usize;
        let first = finite_or(parent_level.first_child_position, 0.0).clamp(0.0, 1.0);
        let last = finite_or(parent_level.last_child_position, 1.0).clamp(first, 1.0);
        for _ in 0..count {
            // Position between the first and the last child position: 0 ..= 1 for the profiles, a fraction of
            // the parent's length for the place.
            let relative = self.random.unit();
            let anchor = parent.sample(first + (last - first) * relative);
            let child_length = self.size * self.varied(child_level.length.value(relative), child_level.length.variance);
            let angle = finite_or(child_level.start_angle.value(relative) + self.random.symmetric(child_level.start_angle.variance), 0.0).to_radians();
            let tilt_axis = rotate_around(any_perpendicular(anchor.direction), anchor.direction, self.random.unit() * TAU);
            let direction = normalize_or(rotate_around(anchor.direction, tilt_axis, angle), anchor.direction);
            if children_are_leaves {
                if self.remaining_leaf_candidates == 0 {
                    return;
                }
                self.remaining_leaf_candidates -= 1;
                self.place_leaf(add(anchor.position, scale(direction, child_length * LEAF_STEM_SHARE)), anchor.wind_weight, parent.wind_matrix_index);
                continue;
            }
            let wanted_radius = self.size * self.varied(child_level.radius.value(relative), child_level.radius.variance);
            let wind_matrix_index = if parent.level_index == 0 {
                self.next_wind_matrix_index = (self.next_wind_matrix_index + 1) % WIND_MATRIX_COUNT;
                self.next_wind_matrix_index
            } else {
                parent.wind_matrix_index
            };
            if self.tubes.len() + self.fronds.len() >= MAXIMUM_BRANCH_COUNT {
                return;
            }
            if child_length <= f32::EPSILON {
                continue;
            }
            let start = BranchStart {
                position: anchor.position,
                direction,
                length: child_length,
                radius: wanted_radius.min(anchor.radius),
                wind_weight: anchor.wind_weight,
                flexibility: finite_or(child_level.flexibility.value(relative), 0.0),
                wind_matrix_index,
            };
            let child = self.grow_branch(child_level_index, &start);
            self.grow_children(&child);
            if self.is_frond_level(child_level_index) { self.fronds.push(child) } else { self.tubes.push(child) }
        }
    }

    /// Adds a leaf at `center` unless it is too close to an earlier leaf.
    fn place_leaf(&mut self, center: Vector, wind_weight: f32, wind_matrix_index: u8) {
        let textures = &self.parameters.leaf_textures;
        if textures.is_empty() || self.leaves.len() >= MAXIMUM_LEAF_COUNT || center.iter().any(|coordinate| !coordinate.is_finite()) {
            return;
        }
        let spacing = self.leaf_spacing;
        let cell = if spacing > 0.0 { center.map(|coordinate| (coordinate / spacing).floor() as i32) } else { [0; 3] };
        if spacing > 0.0 {
            for offset_x in -1..=1 {
                for offset_y in -1..=1 {
                    for offset_z in -1..=1 {
                        let neighbour = [cell[0].wrapping_add(offset_x), cell[1].wrapping_add(offset_y), cell[2].wrapping_add(offset_z)];
                        let too_close = self.leaf_cells.get(&neighbour).is_some_and(|indices| indices.iter().any(|index| length(subtract(self.leaves[*index as usize].center, center)) < spacing));
                        if too_close {
                            return;
                        }
                    }
                }
            }
            self.leaf_cells.entry(cell).or_default().push(self.leaves.len() as u32);
        }
        let texture_index = self.random.index(textures.len());
        let texture = &textures[texture_index];
        let mirrored = self.random.unit() < 0.5;
        let brightness = 1.0 - texture.color_variance.clamp(0.0, 1.0) * self.random.unit();
        self.leaves.push(LeafCard {
            center,
            normal: UP,
            size: [texture.size[0] * self.size, texture.size[1] * self.size],
            origin: texture.origin,
            texture_index,
            texture_coordinates: leaf_texture_coordinates(self.parameters.leaf_atlas_corners.get(texture_index), mirrored),
            color: [texture.color[0] * brightness, texture.color[1] * brightness, texture.color[2] * brightness, 1.0],
            wind_weight,
            wind_matrix_index,
        });
    }
}

/// File atlas corners (v up) as output texture coordinates (v down).
fn flipped(corners: &AtlasCorners) -> [[f32; 2]; 4] {
    corners.map(|corner| [corner[0], 1.0 - corner[1]])
}

/// The texture coordinates of a leaf card in corner order; without an atlas entry the whole texture.
fn leaf_texture_coordinates(corners: Option<&AtlasCorners>, mirrored: bool) -> [[f32; 2]; 4] {
    let coordinates = corners.map_or([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], flipped);
    if mirrored { [coordinates[1], coordinates[0], coordinates[3], coordinates[2]] } else { coordinates }
}

/// How many of `count` parts a level of detail keeps: all at level 0, none at the last level.
fn kept_part_count(count: usize, level_of_detail: u32, level_of_detail_count: u32) -> usize {
    if level_of_detail_count <= 1 {
        return count;
    }
    let remaining = 1.0 - level_of_detail as f32 / (level_of_detail_count - 1) as f32;
    ((count as f32 * remaining * remaining).ceil() as usize).min(count)
}

/// The tubes of the trunk and branches as one mesh, the trunk first and then the largest branches.
fn build_branch_mesh(parameters: &SpeedTreeParameters, size: f32, tubes: &mut [BranchPath]) -> TreeMesh {
    let mut mesh = TreeMesh::default();
    if tubes.is_empty() {
        return mesh;
    }
    tubes[1..].sort_by(|left, right| right.volume().total_cmp(&left.volume()));
    let mut index_count_after_tube = Vec::with_capacity(tubes.len());
    for tube in tubes.iter() {
        append_tube(&mut mesh, &parameters.branch_levels[tube.level_index], size, tube);
        index_count_after_tube.push(mesh.indices.len());
    }
    let level_of_detail_count = parameters.branch_level_of_detail_count;
    // The trunk stays in every level of detail.
    mesh.level_of_detail_index_counts = (0..level_of_detail_count).map(|level_of_detail| index_count_after_tube[kept_part_count(tubes.len() - 1, level_of_detail, level_of_detail_count)]).collect();
    mesh
}

fn append_tube(mesh: &mut TreeMesh, level: &BranchLevel, size: f32, tube: &BranchPath) {
    let side_count = level.cross_section_segment_count.clamp(MINIMUM_CROSS_SECTION_SEGMENT_COUNT, MAXIMUM_SEGMENT_COUNT);
    let ring_vertex_count = side_count + 1;
    let first_vertex = mesh.vertices.len() as u32;
    // The ring's first axis is carried from ring to ring so the tube does not twist where the branch bends.
    let mut ring_axis = any_perpendicular(tube.points[0].direction);
    for point in &tube.points {
        ring_axis = normalize_or(subtract(ring_axis, scale(point.direction, dot(ring_axis, point.direction))), any_perpendicular(point.direction));
        let second_axis = cross(point.direction, ring_axis);
        for side in 0..ring_vertex_count {
            let around = side as f32 / side_count as f32;
            let (sine, cosine) = (around * TAU).sin_cos();
            let outward = add(scale(ring_axis, cosine), scale(second_axis, sine));
            mesh.vertices.push(TreeVertex {
                position: add(point.position, scale(outward, point.radius)),
                normal: outward,
                texture_coordinate: [around * level.horizontal_texture_tiling, 1.0 - point.distance / size * level.vertical_texture_tiling],
                wind_weight: point.wind_weight,
                wind_matrix_index: tube.wind_matrix_index,
            });
        }
    }
    for ring in 0..tube.points.len() as u32 - 1 {
        for side in 0..side_count {
            let lower = first_vertex + ring * ring_vertex_count + side;
            let upper = lower + ring_vertex_count;
            mesh.indices.extend([lower, lower + 1, upper, lower + 1, upper + 1, upper]);
        }
    }
}

/// The fronds as one mesh, the longest first. Both sides of a frond are meant to be drawn (no culling).
fn build_frond_mesh(parameters: &SpeedTreeParameters, random: &mut RandomSequence, fronds: &mut [BranchPath]) -> TreeMesh {
    let mut mesh = TreeMesh::default();
    let frond = &parameters.frond;
    fronds.sort_by(|left, right| right.length.total_cmp(&left.length));
    let corners = parameters.frond_atlas_corners.first().map_or([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], flipped);
    // File corner order: tip left, tip right, base right, base left.
    let texture_coordinate = |across: f32, along: f32| {
        let base = [corners[3][0] + (corners[2][0] - corners[3][0]) * across, corners[3][1] + (corners[2][1] - corners[3][1]) * across];
        let tip = [corners[0][0] + (corners[1][0] - corners[0][0]) * across, corners[0][1] + (corners[1][1] - corners[0][1]) * across];
        [base[0] + (tip[0] - base[0]) * along, base[1] + (tip[1] - base[1]) * along]
    };
    let blade_count = frond.blade_count.clamp(1, 8);
    let mut index_count_after_frond = vec![0];
    for path in fronds.iter() {
        let half_width = finite_or(path.length * frond.size_scale * frond.aspect_ratio, 0.0).abs() * 0.5;
        let offset_angle = (frond.minimum_offset_angle + (frond.maximum_offset_angle - frond.minimum_offset_angle) * random.unit()).to_radians();
        // A blade kind frond is one straight quad from the branch's start to its end; an extrusion follows the bends.
        let stations: Vec<PathPoint> = match frond.kind {
            FrondKind::Extrusion => path.points.clone(),
            FrondKind::Blades => {
                let (start, end) = (path.points[0], path.points[path.points.len() - 1]);
                let direction = normalize_or(subtract(end.position, start.position), start.direction);
                vec![PathPoint { direction, ..start }, PathPoint { direction, ..end }]
            }
        };
        for blade in 0..blade_count {
            let blade_angle = finite_or(offset_angle, 0.0) + blade as f32 * PI / blade_count as f32;
            let first_vertex = mesh.vertices.len() as u32;
            for (station_index, station) in stations.iter().enumerate() {
                // Flat (facing the sky) at angle 0, turned around the branch by the blade's angle.
                let flat_side = normalize_or(cross(station.direction, UP), any_perpendicular(station.direction));
                let side = rotate_around(flat_side, station.direction, blade_angle);
                let mut normal = normalize_or(cross(side, station.direction), UP);
                if normal[2] < 0.0 {
                    normal = scale(normal, -1.0);
                }
                let along = station_index as f32 / (stations.len() - 1) as f32;
                for (across, sign) in [(0.0, -1.0), (1.0, 1.0)] {
                    mesh.vertices.push(TreeVertex {
                        position: add(station.position, scale(side, sign * half_width)),
                        normal,
                        texture_coordinate: texture_coordinate(across, along),
                        wind_weight: path.points[0].wind_weight,
                        wind_matrix_index: path.wind_matrix_index,
                    });
                }
            }
            for station_index in 0..stations.len() as u32 - 1 {
                let lower = first_vertex + station_index * 2;
                mesh.indices.extend([lower, lower + 1, lower + 2, lower + 2, lower + 1, lower + 3]);
            }
        }
        index_count_after_frond.push(mesh.indices.len());
    }
    mesh.level_of_detail_index_counts = (0..frond.level_of_detail_count).map(|level_of_detail| index_count_after_frond[kept_part_count(fronds.len(), level_of_detail, frond.level_of_detail_count)]).collect();
    mesh
}

/// Points the leaf normals out of the crown and picks the leaves of every level of detail.
fn finish_leaves(parameters: &SpeedTreeParameters, leaves: &mut [LeafCard]) -> Vec<LeafLevelOfDetail> {
    if !leaves.is_empty() {
        let crown_centre = scale(leaves.iter().fold([0.0; 3], |sum, leaf| add(sum, leaf.center)), 1.0 / leaves.len() as f32);
        for leaf in leaves.iter_mut() {
            leaf.normal = normalize_or(subtract(leaf.center, crown_centre), UP);
        }
    }
    let size_increase = finite_or(parameters.leaf_size_increase, 0.0).max(0.0);
    // Each level keeps the share of leaves the first enlargement implies (measured on the original's levels).
    let kept_share_per_level = (1.0 + size_increase).powf(-LEAF_REDUCTION_EXPONENT);
    (0..parameters.leaf_level_of_detail_count.min(16))
        .map(|level_of_detail| {
            let kept = ((leaves.len() as f32 * kept_share_per_level.powi(level_of_detail as i32)).round() as usize).clamp(usize::from(!leaves.is_empty()), leaves.len());
            // Evenly spread over the creation order, which runs through the whole crown.
            let leaf_indices = (0..kept).map(|position| (position * leaves.len() / kept) as u32).collect();
            LeafLevelOfDetail { leaf_indices, size_scale: 1.0 + level_of_detail as f32 * size_increase }
        })
        .collect()
}

fn bounding_box(meshes: [&TreeMesh; 2], leaves: &[LeafCard]) -> [[f32; 3]; 2] {
    let mut bounds = [[f32::INFINITY; 3], [f32::NEG_INFINITY; 3]];
    let mut include = |point: Vector, margin: f32| {
        for axis in 0..3 {
            bounds[0][axis] = bounds[0][axis].min(point[axis] - margin);
            bounds[1][axis] = bounds[1][axis].max(point[axis] + margin);
        }
    };
    meshes.iter().flat_map(|mesh| mesh.vertices.iter()).for_each(|vertex| include(vertex.position, 0.0));
    // A leaf card turns with the camera: its reach around the centre is its farthest corner.
    for leaf in leaves {
        let reach = |origin: f32, extent: f32| origin.abs().max((1.0 - origin).abs()) * extent;
        include(leaf.center, reach(leaf.origin[0], leaf.size[0]).hypot(reach(leaf.origin[1], leaf.size[1])));
    }
    if bounds[0][0] > bounds[1][0] { [[0.0; 3]; 2] } else { bounds }
}

impl TreeGeometry {
    /// Grows the tree the parameters describe. The same parameters and options always give the same geometry.
    pub fn generate(parameters: &SpeedTreeParameters, options: &GenerationOptions) -> Self {
        let size = options.size.filter(|size| size.is_finite() && *size > 0.0).unwrap_or(parameters.size);
        let mut grower = TreeGrower::new(parameters, size);
        grower.grow();
        let TreeGrower { mut tubes, mut fronds, mut leaves, mut random, .. } = grower;
        let branches = build_branch_mesh(parameters, size, &mut tubes);
        let fronds = build_frond_mesh(parameters, &mut random, &mut fronds);
        let leaf_levels_of_detail = finish_leaves(parameters, &mut leaves);
        let bounding_box = bounding_box([&branches, &fronds], &leaves);
        let widest = bounding_box.iter().flat_map(|corner| [corner[0].abs(), corner[1].abs()]).fold(0.0, f32::max);
        let billboard = TreeBillboard { half_width: widest * SQRT_2, height: bounding_box[1][2].max(0.0), texture_coordinates: parameters.billboard_atlas_corners.first().map(flipped) };
        Self { size, branches, fronds, leaves, leaf_levels_of_detail, billboard, bounding_box, textures: TreeTexturePaths::default() }
    }

    /// Reads a `.spt` file and grows its tree; `speed_tree_path` is the file's pack path, which the texture paths
    /// are made from.
    pub fn from_file(speed_tree_path: &str, data: &[u8], options: &GenerationOptions) -> Result<Self, FormatError> {
        let tree = SpeedTree::parse(data)?;
        let parameters = SpeedTreeParameters::from_tree(&tree)?;
        Ok(Self { textures: TreeTexturePaths::resolve(speed_tree_path, &tree), ..Self::generate(&parameters, options) })
    }

    /// The tree as a Wavefront `.obj` text for looking at it in a model viewer: the branch and frond meshes of the
    /// given levels of detail and every leaf as a card facing out of the crown (a file cannot face a camera).
    pub fn to_wavefront_object(&self, branch_level_of_detail: usize, leaf_level_of_detail: usize) -> String {
        use std::fmt::Write;
        let mut text = String::from("# hyunasf-assets SpeedTree geometry (z up, centimetres)\n");
        let mut vertex_offset = 1u32;
        for (name, mesh) in [("branches", &self.branches), ("fronds", &self.fronds)] {
            let _ = writeln!(text, "o {name}\nusemtl {name}");
            for vertex in &mesh.vertices {
                let (position, normal, coordinate) = (vertex.position, vertex.normal, vertex.texture_coordinate);
                let _ = writeln!(text, "v {} {} {}\nvn {} {} {}\nvt {} {}", position[0], position[1], position[2], normal[0], normal[1], normal[2], coordinate[0], 1.0 - coordinate[1]);
            }
            for triangle in mesh.indices_of_level(branch_level_of_detail).as_chunks::<3>().0 {
                let [first, second, third] = triangle.map(|index| index + vertex_offset);
                let _ = writeln!(text, "f {first}/{first}/{first} {second}/{second}/{second} {third}/{third}/{third}");
            }
            vertex_offset += mesh.vertices.len() as u32;
        }
        let _ = writeln!(text, "o leaves\nusemtl leaves");
        let level = self.leaf_levels_of_detail.get(leaf_level_of_detail).or(self.leaf_levels_of_detail.last());
        for leaf in level.iter().flat_map(|level| level.leaf_indices.iter().map(|index| &self.leaves[*index as usize])) {
            let right = normalize_or(cross(UP, leaf.normal), [1.0, 0.0, 0.0]);
            let up = cross(leaf.normal, right);
            let corners = leaf.corners(right, up, level.map_or(1.0, |level| level.size_scale));
            for (corner, coordinate) in corners.iter().zip(leaf.texture_coordinates) {
                let _ = writeln!(text, "v {} {} {}\nvn {} {} {}\nvt {} {}", corner[0], corner[1], corner[2], leaf.normal[0], leaf.normal[1], leaf.normal[2], coordinate[0], 1.0 - coordinate[1]);
            }
            let [first, second, third, fourth] = [0, 1, 2, 3].map(|corner| vertex_offset + corner);
            // Top left, bottom left, bottom right, top right: counter clockwise seen from the normal's side.
            let _ = writeln!(text, "f {first}/{first}/{first} {fourth}/{fourth}/{fourth} {third}/{third}/{third} {second}/{second}/{second}");
            vertex_offset += 4;
        }
        text
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/object/speed_tree_geometry.rs"]
mod tests;
