//! The generation parameters of a SpeedTree `.spt` file by name: the raw tokens of [`SpeedTree`] turned into branch
//! levels (with their profile curves), leaf textures, the frond settings, the level of detail counts and the wind
//! level. This is what `speed_tree_geometry` grows a tree from.
//!
//! The file format has no public description. The token ids were named by comparing files with what the original
//! SpeedTreeRT library reports and generates for them (size, level of detail limits, branch / leaf / frond counts
//! and coordinates); ids whose effect could not be observed stay unnamed in [`SpeedTree::tokens`].
//!
//! | id | meaning |
//! |---|---|
//! | 1016 ... 1017 | one branch level; level 0 is the trunk, the last level describes the leaves |
//! | 6000 .. 6007 | curves: disturbance, gravity, flexibility, flexibility scale, length, radius, radius scale, start angle |
//! | 6008, 6009 | cross section segments, segments along the branch |
//! | 6010, 6011 | first / last position of child branches along the branch (0 ..= 1) |
//! | 6012 | child frequency: children = frequency x branch length / tree size |
//! | 6013, 6014 | texture repeats around the branch / along a tree size of branch |
//! | 3007 | leaf spacing tolerance: leaves closer than this x mean leaf size to an earlier leaf are dropped |
//! | 1007 ... 1008 | one leaf texture: 4001 colour, 4002 colour variance, 4003 file, 4004 origin, 4005 size / tree size |
//! | 9007, 9011 | branch / leaf level of detail counts; 9009 leaf growth per leaf level of detail |
//! | 11002 | first branch level the wind moves |
//! | 13002, 13007 | first branch level drawn as fronds, fronds enabled |
//! | 13003, 13004, 13009 | frond kind (0 blades, 1 extrusion), blade count, frond level of detail count |
//! | 14003 .. 14006 | frond aspect ratio, size scale, minimum / maximum offset angle (degrees) |

use super::speed_tree::{AtlasCorners, SpeedTree, Token};
use super::speed_tree_curve::ProfileCurve;
use crate::formats::format_error::FormatError;

const BRANCH_LEVEL_BEGIN: u32 = 1016;
const BRANCH_LEVEL_END: u32 = 1017;
const LEAF_TEXTURE_BEGIN: u32 = 1007;
const LEAF_TEXTURE_END: u32 = 1008;

/// One branch level: how branches of this depth grow and where their children sit.
#[derive(Debug, Clone, PartialEq)]
pub struct BranchLevel {
    /// Random bending along the branch.
    pub disturbance: ProfileCurve,
    /// Bending towards the sky (positive) or the ground (negative) along the branch.
    pub gravity: ProfileCurve,
    /// How far the wind moves the branch, by position on the parent.
    pub flexibility: ProfileCurve,
    /// Share of the flexibility reached along the branch (0 at a rigid base, 1 at the tip).
    pub flexibility_scale: ProfileCurve,
    /// Length as a fraction of the tree size, by position on the parent.
    pub length: ProfileCurve,
    /// Radius at the base as a fraction of the tree size, by position on the parent.
    pub radius: ProfileCurve,
    /// Radius along the branch as a factor of the base radius.
    pub radius_scale: ProfileCurve,
    /// Angle to the parent's direction in degrees, by position on the parent.
    pub start_angle: ProfileCurve,
    pub cross_section_segment_count: u32,
    pub segment_count: u32,
    /// Children sit between these fractions of the branch.
    pub first_child_position: f32,
    pub last_child_position: f32,
    /// Children per tree size of branch length.
    pub child_frequency: f32,
    /// Texture repeats around the branch.
    pub horizontal_texture_tiling: f32,
    /// Texture repeats along one tree size of branch.
    pub vertical_texture_tiling: f32,
}

impl Default for BranchLevel {
    fn default() -> Self {
        Self {
            disturbance: ProfileCurve::constant(0.0),
            gravity: ProfileCurve::constant(0.0),
            flexibility: ProfileCurve::constant(0.0),
            flexibility_scale: ProfileCurve::constant(1.0),
            length: ProfileCurve::constant(0.0),
            radius: ProfileCurve::constant(0.0),
            radius_scale: ProfileCurve::constant(1.0),
            start_angle: ProfileCurve::constant(0.0),
            cross_section_segment_count: 3,
            segment_count: 1,
            first_child_position: 0.0,
            last_child_position: 1.0,
            child_frequency: 0.0,
            horizontal_texture_tiling: 1.0,
            vertical_texture_tiling: 1.0,
        }
    }
}

/// One leaf texture and the card it is drawn on.
#[derive(Debug, Clone, PartialEq)]
pub struct LeafTexture {
    pub file_name: String,
    pub color: [f32; 3],
    /// How far single leaves are darkened at random (0 ..= 1).
    pub color_variance: f32,
    /// The point of the card (fractions of its width / height from the left / bottom) that sits on the leaf position.
    pub origin: [f32; 2],
    /// Width and height of the card as fractions of the tree size.
    pub size: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrondKind {
    /// Flat quads through the branch axis.
    Blades,
    /// A ribbon that follows the bends of the branch.
    Extrusion,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FrondParameters {
    pub enabled: bool,
    /// Branches of this level and deeper are drawn as fronds (textured cards) instead of tubes.
    pub first_level: u32,
    pub kind: FrondKind,
    pub blade_count: u32,
    pub level_of_detail_count: u32,
    pub aspect_ratio: f32,
    pub size_scale: f32,
    /// Rotation of the blades around the branch, degrees.
    pub minimum_offset_angle: f32,
    pub maximum_offset_angle: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpeedTreeParameters {
    /// Centimetres.
    pub size: f32,
    pub size_variance: f32,
    pub seed: u32,
    /// Level 0 is the trunk; the last level describes the leaves (stem length and angle), not branches.
    pub branch_levels: Vec<BranchLevel>,
    pub leaf_textures: Vec<LeafTexture>,
    pub leaf_spacing_tolerance: f32,
    pub branch_level_of_detail_count: u32,
    pub leaf_level_of_detail_count: u32,
    /// Leaf cards grow by this share of their size per leaf level of detail (fewer, larger leaves far away).
    pub leaf_size_increase: f32,
    /// Branch levels below this one stand still in the wind.
    pub wind_level: u32,
    pub frond: FrondParameters,
    pub leaf_atlas_corners: Vec<AtlasCorners>,
    pub billboard_atlas_corners: Vec<AtlasCorners>,
    pub frond_atlas_corners: Vec<AtlasCorners>,
}

fn curve(token: &Token) -> Result<ProfileCurve, FormatError> {
    ProfileCurve::parse(&token.text())
}

fn real(token: &Token) -> f32 {
    token.real().filter(|value| value.is_finite()).unwrap_or(0.0)
}

fn unsigned(token: &Token) -> u32 {
    token.unsigned().unwrap_or(0)
}

fn vector<const LENGTH: usize>(token: &Token) -> [f32; LENGTH] {
    let values = token.reals();
    std::array::from_fn(|index| values.get(index).copied().filter(|value| value.is_finite()).unwrap_or(0.0))
}

impl BranchLevel {
    fn apply(&mut self, token: &Token) -> Result<(), FormatError> {
        match token.id {
            6000 => self.disturbance = curve(token)?,
            6001 => self.gravity = curve(token)?,
            6002 => self.flexibility = curve(token)?,
            6003 => self.flexibility_scale = curve(token)?,
            6004 => self.length = curve(token)?,
            6005 => self.radius = curve(token)?,
            6006 => self.radius_scale = curve(token)?,
            6007 => self.start_angle = curve(token)?,
            6008 => self.cross_section_segment_count = unsigned(token),
            6009 => self.segment_count = unsigned(token),
            6010 => self.first_child_position = real(token),
            6011 => self.last_child_position = real(token),
            6012 => self.child_frequency = real(token),
            6013 => self.horizontal_texture_tiling = real(token),
            6014 => self.vertical_texture_tiling = real(token),
            _ => {}
        }
        Ok(())
    }
}

impl SpeedTreeParameters {
    pub fn from_tree(tree: &SpeedTree) -> Result<Self, FormatError> {
        let mut branch_levels: Vec<BranchLevel> = Vec::new();
        let mut leaf_textures: Vec<LeafTexture> = Vec::new();
        let (mut inside_branch_level, mut inside_leaf_texture) = (false, false);
        for token in &tree.tokens {
            match token.id {
                BRANCH_LEVEL_BEGIN => {
                    branch_levels.push(BranchLevel::default());
                    inside_branch_level = true;
                }
                BRANCH_LEVEL_END => inside_branch_level = false,
                LEAF_TEXTURE_BEGIN => {
                    leaf_textures.push(LeafTexture { file_name: String::new(), color: [1.0; 3], color_variance: 0.0, origin: [0.5; 2], size: [0.0; 2] });
                    inside_leaf_texture = true;
                }
                LEAF_TEXTURE_END => inside_leaf_texture = false,
                _ if inside_branch_level => branch_levels.last_mut().expect("a level was begun").apply(token)?,
                _ if inside_leaf_texture => {
                    let texture = leaf_textures.last_mut().expect("a leaf texture was begun");
                    match token.id {
                        4001 => texture.color = vector(token),
                        4002 => texture.color_variance = real(token),
                        4003 => texture.file_name = token.text(),
                        4004 => texture.origin = vector(token),
                        4005 => texture.size = vector(token),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        let find = |id: u32| tree.tokens.iter().find(|token| token.id == id);
        let real_of = |id: u32, default: f32| find(id).map_or(default, real);
        let unsigned_of = |id: u32, default: u32| find(id).map_or(default, unsigned);
        let flag_of = |id: u32| find(id).is_some_and(|token| token.payload.first().is_some_and(|byte| *byte != 0));
        Ok(Self {
            size: tree.size.filter(|size| size.is_finite() && *size > 0.0).ok_or_else(|| FormatError::new("spt: ağaç boyu (2006) yok ya da geçersiz"))?,
            size_variance: tree.size_variance.filter(|variance| variance.is_finite()).unwrap_or(0.0),
            seed: tree.seed.unwrap_or(0),
            branch_levels,
            leaf_textures,
            leaf_spacing_tolerance: real_of(3007, 0.0),
            branch_level_of_detail_count: unsigned_of(9007, 1).max(1),
            leaf_level_of_detail_count: unsigned_of(9011, 1).max(1),
            leaf_size_increase: real_of(9009, 0.0),
            wind_level: unsigned_of(11002, 0),
            frond: FrondParameters {
                enabled: flag_of(13007),
                first_level: unsigned_of(13002, u32::MAX),
                kind: if unsigned_of(13003, 0) == 1 { FrondKind::Extrusion } else { FrondKind::Blades },
                blade_count: unsigned_of(13004, 1).max(1),
                level_of_detail_count: unsigned_of(13009, 1).max(1),
                aspect_ratio: real_of(14003, 1.0),
                size_scale: real_of(14004, 1.0),
                minimum_offset_angle: real_of(14005, 0.0),
                maximum_offset_angle: real_of(14006, 0.0),
            },
            leaf_atlas_corners: tree.leaf_atlas_corners.clone(),
            billboard_atlas_corners: tree.billboard_atlas_corners.clone(),
            frond_atlas_corners: tree.frond_atlas_corners.clone(),
        })
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/object/speed_tree_parameters_test_data.rs"]
pub(crate) mod test_data;

#[cfg(test)]
#[path = "../../../../../../tests/unit/shared/assets/formats/object/speed_tree_parameters.rs"]
mod tests;
