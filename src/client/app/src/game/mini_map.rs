//! The arithmetic of the mini map: where the pictures of the map's blocks and the marks of the actors lie in the
//! map window, for a character standing somewhere on the map and a scale.
//!
//! This is the old client's `CPythonMiniMap` (`SetCenterPosition`, `__SetPosition`, `Update`), without anything
//! that draws. The window shows the map from above with the north at the top, the played character in its middle.
//! At scale 1 one pixel of the window is one terrain cell ([`CENTIMETERS_PER_PIXEL`]); the user doubles and halves
//! the scale between [`MINIMUM_SCALE`] and [`MAXIMUM_SCALE`]. Places inside the window are told from its top left
//! corner in the window's own units (pixels at interface scale 1), to the right and downwards: a position's map x
//! grows to the east (right) and its y to the south (down), so nothing is mirrored.

use glam::Vec2;
use hyunasf_render::PixelRectangle;

use super::world_state::ActorKind;
use crate::map_coordinates::{BLOCK_SIDE_LENGTH, BlockCoordinates};

/// How many centimetres of the map one pixel of the window shows at scale 1: the side of a terrain cell
/// (`CTerrainImpl::CELLSCALE`).
pub const CENTIMETERS_PER_PIXEL: f32 = 200.0;
/// The scales the user can reach (`CPythonMiniMap::SetScale`) and the one the game starts with
/// (`uiminimap.py`: `miniMap.SetScale(2.0)`).
pub const MINIMUM_SCALE: f32 = 0.5;
pub const MAXIMUM_SCALE: f32 = 4.0;
pub const STARTING_SCALE: f32 = 2.0;
/// One press of a scale button doubles or halves the scale (`ScaleUp`, `ScaleDown`).
const SCALE_STEP_FACTOR: f32 = 2.0;
/// How far from the played character actors are marked: 64 metres (`__SetPosition`: `6400 / CELLSCALE * scale`
/// pixels), though never beyond the round window's edge.
const MARKED_DISTANCE_CENTIMETERS: f32 = 6400.0;
/// How far inside the window's edge the members of the party are marked who are farther away than the window shows
/// (`Update`: 54 of the window's 64 pixels).
const PARTY_MARK_EDGE_DISTANCE: f32 = 10.0;
/// Monsters and other players are marked only from this scale on (`Render`: `if (m_fScale >= 2.0f)`); at smaller
/// scales they would cover the map.
const CROWD_MARK_MINIMUM_SCALE: f32 = 2.0;

/// The scale one press of the enlarging button leads to.
pub fn scale_after_enlarging(scale: f32) -> f32 {
    (scale * SCALE_STEP_FACTOR).min(MAXIMUM_SCALE)
}

/// The scale one press of the reducing button leads to.
pub fn scale_after_reducing(scale: f32) -> f32 {
    (scale / SCALE_STEP_FACTOR).max(MINIMUM_SCALE)
}

/// What sort of actor a mark stands for; the sort gives the mark its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkKind {
    Monster,
    Stone,
    NonPlayer,
    Warp,
    OtherPlayer,
    /// Somebody of the played character's own party.
    PartyMember,
}

impl MarkKind {
    /// The mark of an actor of `kind` that is not the played character; `None` for sorts the mini map does not
    /// mark.
    pub fn of_actor(kind: ActorKind) -> Option<Self> {
        match kind {
            ActorKind::Monster => Some(Self::Monster),
            ActorKind::Stone => Some(Self::Stone),
            ActorKind::NonPlayer => Some(Self::NonPlayer),
            ActorKind::Warp => Some(Self::Warp),
            ActorKind::Player => Some(Self::OtherPlayer),
            ActorKind::Other(_) => None,
        }
    }

    /// The color of the mark: the color the old client writes the name of such an actor in (`colorinfo.py`,
    /// `CHR_NAME_RGB_*`; `CInstanceBase::GetIndexedNameColor`).
    pub fn color(self) -> [f32; 4] {
        let [red, green, blue]: [u8; 3] = match self {
            Self::Monster => [235, 22, 9],
            Self::Stone => [255, 0, 213],
            Self::NonPlayer => [122, 231, 93],
            Self::Warp => [136, 218, 241],
            Self::OtherPlayer => [255, 215, 76],
            Self::PartyMember => [128, 192, 255],
        };
        [f32::from(red) / 255.0, f32::from(green) / 255.0, f32::from(blue) / 255.0, 1.0]
    }

    /// Whether marks of this sort are shown at `scale`.
    pub fn is_shown_at(self, scale: f32) -> bool {
        match self {
            Self::Monster | Self::OtherPlayer => scale >= CROWD_MARK_MINIMUM_SCALE,
            Self::Stone | Self::NonPlayer | Self::Warp | Self::PartyMember => true,
        }
    }
}

/// The map window as it shows the map right now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MiniMapView {
    /// The position shown in the middle of the window (where the played character stands), in centimetres from
    /// the map's first corner.
    pub center: Vec2,
    pub scale: f32,
    /// Width and height of the window in its own units.
    pub window_size: [f32; 2],
}

impl MiniMapView {
    /// How far from the window's middle the map position `position` is shown, in the window's units.
    pub fn offset_of(&self, position: Vec2) -> Vec2 {
        (position - self.center) / CENTIMETERS_PER_PIXEL * self.scale
    }

    fn window_middle(&self) -> Vec2 {
        Vec2::new(self.window_size[0], self.window_size[1]) * 0.5
    }

    /// Where the picture of the map block `block` lies. It may lie partly or wholly outside the window.
    pub fn block_rectangle(&self, block: BlockCoordinates) -> PixelRectangle {
        let origin = block.map_origin();
        let top_left = self.window_middle() + self.offset_of(Vec2::new(origin.x, origin.y));
        let side = BLOCK_SIDE_LENGTH / CENTIMETERS_PER_PIXEL * self.scale;
        PixelRectangle { left: top_left.x, top: top_left.y, right: top_left.x + side, bottom: top_left.y + side }
    }

    /// The blocks of a map of `block_count` (x, y) blocks whose pictures reach into the window, row by row.
    pub fn visible_blocks(&self, block_count: (u16, u16)) -> Vec<BlockCoordinates> {
        let [width, height] = self.window_size;
        let all_blocks = (0..block_count.1).flat_map(|y| (0..block_count.0).map(move |x| BlockCoordinates { x, y }));
        all_blocks
            .filter(|block| {
                let rectangle = self.block_rectangle(*block);
                rectangle.right > 0.0 && rectangle.bottom > 0.0 && rectangle.left < width && rectangle.top < height
            })
            .collect()
    }

    /// How far from the window's middle marks are still shown, in the window's units.
    pub fn marked_radius(&self) -> f32 {
        let window_radius = self.window_size[0].min(self.window_size[1]) * 0.5;
        (MARKED_DISTANCE_CENTIMETERS / CENTIMETERS_PER_PIXEL * self.scale).min(window_radius)
    }

    /// Where a mark of `mark_size` (width, height) for something at the map position `position` lies, centred on
    /// that place; `None` when the place is too far from the played character to be marked.
    pub fn mark_rectangle(&self, position: Vec2, mark_size: [f32; 2]) -> Option<PixelRectangle> {
        let offset = self.offset_of(position);
        if offset.length() >= self.marked_radius() {
            return None;
        }
        Some(self.centered_rectangle(offset, mark_size))
    }

    /// Where the mark of a member of the party lies, centred on its place `position` or, when that is beyond the window,
    /// at the window's edge in its direction.
    pub fn party_mark_rectangle(&self, position: Vec2, mark_size: [f32; 2]) -> PixelRectangle {
        let farthest = (self.window_size[0].min(self.window_size[1]) * 0.5 - PARTY_MARK_EDGE_DISTANCE).max(0.0);
        self.centered_rectangle(self.offset_of(position).clamp_length_max(farthest), mark_size)
    }

    /// The rectangle of `size` whose middle lies `offset` from the window's middle.
    pub fn centered_rectangle(&self, offset: Vec2, size: [f32; 2]) -> PixelRectangle {
        let top_left = self.window_middle() + offset - Vec2::new(size[0], size[1]) * 0.5;
        PixelRectangle { left: top_left.x, top: top_left.y, right: top_left.x + size[0], bottom: top_left.y + size[1] }
    }
}

/// How far the mark of the played character is turned clockwise from pointing up (north), for a character facing
/// `facing_degrees` (0 = towards +y, the south; 90 = towards +x, the east): `540 - rotation` in the old client.
pub fn player_mark_rotation_radians(facing_degrees: f32) -> f32 {
    (180.0 - facing_degrees).rem_euclid(360.0).to_radians()
}

/// The color of the marks of the party's members at `now` (seconds): it swells and fades (`Render`).
pub fn party_mark_color(now: f64) -> [f32; 4] {
    let brightness = ((1.0 + (now * 6.0).sin()) / 5.0 + 0.8) as f32;
    let [red, green, blue, alpha] = MarkKind::PartyMember.color();
    [(red * brightness).min(1.0), (green * brightness).min(1.0), (blue * brightness).min(1.0), alpha]
}

/// The line under the map that says where the character stands: the position in metres from the map's first
/// corner, after the channel's name when there is one (`uiminimap.py`: `"%s (%.0f, %.0f)"`).
pub fn position_text(channel_name: &str, position: Vec2) -> String {
    const CENTIMETERS_PER_METER: f32 = 100.0;
    let place = format!("({:.0}, {:.0})", position.x / CENTIMETERS_PER_METER, position.y / CENTIMETERS_PER_METER);
    if channel_name.is_empty() { place } else { format!("{channel_name} {place}") }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/mini_map.rs"]
mod tests;
