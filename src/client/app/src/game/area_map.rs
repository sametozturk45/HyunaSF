//! The arithmetic of the area map: the large picture of the whole map the played character is on, with the marks
//! of the map's people and gates and the blinking mark of the character itself.
//!
//! This is the old client's atlas (`CPythonMiniMap::LoadAtlas`, `__LoadAtlasMarkInfo`, `UpdateAtlas`,
//! `RenderAtlas`, `GetAtlasInfo`), without anything that draws. Unlike the mini map the picture does not move:
//! it shows the whole map, the north at the top, and a place of the map lies at the same share of the picture's
//! width and height as of the map's. Places inside the picture are told from its top left corner in the
//! picture's own pixels (which are the units of the part a theme draws it in).
//!
//! Not here yet: the marks the server sends (dungeons, bosses with the time until they come back), way points, the
//! lands of guilds.

use std::ops::RangeInclusive;

use glam::Vec2;
use hyunasf_assets::formats::map_points::MapPoint;
use hyunasf_render::PixelRectangle;

use super::mini_map::MarkKind;
use super::world_state::ActorKind;

/// The mark of the played character on the area map (`LoadAtlas`); it points where the character faces.
pub const PLAYER_MARK_PICTURE_PATH: &str = "d:/ymir work/ui/minimap/playermark.sub";
/// The stones the area map marks like NPCs although the monster table calls them stones (`__LoadAtlasMarkInfo`).
const STONES_MARKED_AS_NON_PLAYERS: RangeInclusive<u32> = 20702..=20706;
/// How near the pointer has to be to a marked place to name it, in pixels of the picture (`GetAtlasInfo`).
const POINTING_REACH_PIXELS: f32 = 5.0;
/// The mark of the played character is shown for this long, then hidden for as long (`RenderAtlas`).
const PLAYER_MARK_BLINK_MILLISECONDS: u128 = 500;
const CENTIMETERS_PER_METER: i32 = 100;

/// The pictures a map's area map may be, the first that exists counts (`LoadAtlas`): one in the map's own
/// folder, else the one among the interface pictures.
pub fn area_picture_paths(map_name: &str) -> [String; 2] {
    [format!("{map_name}/atlas.sub"), format!("d:/ymir work/ui/atlas/{map_name}/atlas.sub")]
}

/// A marked place of the map: somebody who always stands there.
#[derive(Debug, Clone, PartialEq)]
pub struct AreaMark {
    /// [`MarkKind::NonPlayer`] or [`MarkKind::Warp`]: the sort gives the mark its color.
    pub kind: MarkKind,
    pub name: String,
    /// Centimetres from the map's first corner.
    pub position: Vec2,
}

/// The mark of the place `point`, whose vnum the monster table names `name` and calls an actor of `actor_type`
/// (a `CHAR_TYPE_*` number). `None` for somebody the table does not list and for sorts the area map does not
/// mark (monsters, ordinary stones). A gate is named by the first word of its name only, as in the old client.
pub fn area_mark(point: MapPoint, name: Option<&str>, actor_type: Option<u8>) -> Option<AreaMark> {
    let kind = match ActorKind::from_wire(actor_type?) {
        ActorKind::NonPlayer => MarkKind::NonPlayer,
        ActorKind::Warp => MarkKind::Warp,
        ActorKind::Stone if STONES_MARKED_AS_NON_PLAYERS.contains(&point.vnum) => MarkKind::NonPlayer,
        _ => return None,
    };
    let name = name.unwrap_or_default();
    let shown_name = if kind == MarkKind::Warp { name.split(' ').next().unwrap_or_default() } else { name };
    Some(AreaMark { kind, name: shown_name.to_owned(), position: Vec2::new(point.x, point.y) })
}

/// What the pointer names on the area map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointedPlace<'names> {
    pub name: &'names str,
    /// Centimetres from the map's first corner.
    pub position: Vec2,
    /// `None` for the played character itself.
    pub kind: Option<MarkKind>,
}

impl PointedPlace<'_> {
    /// The line shown at the pointer: the name and the place in metres (`uiminimap.py`: `"%s(%d, %d)"`).
    pub fn text(&self) -> String {
        format!("{}({}, {})", self.name, self.position.x as i32 / CENTIMETERS_PER_METER, self.position.y as i32 / CENTIMETERS_PER_METER)
    }
}

/// A map and the picture that shows all of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AreaMapView {
    /// Width and height of the map in centimetres.
    pub map_size: Vec2,
    /// Width and height of the picture in its own pixels.
    pub picture_size: [f32; 2],
}

impl AreaMapView {
    fn picture_extent(&self) -> Vec2 {
        Vec2::new(self.picture_size[0], self.picture_size[1])
    }

    /// Where on the picture the map position `position` is shown.
    pub fn picture_point(&self, position: Vec2) -> Vec2 {
        position / self.map_size * self.picture_extent()
    }

    /// The map position shown at `point` of the picture.
    pub fn map_position(&self, point: Vec2) -> Vec2 {
        point * self.map_size / self.picture_extent()
    }

    /// Where a mark of `mark_size` (width, height) for something at the map position `position` lies: centred
    /// on that place.
    pub fn mark_rectangle(&self, position: Vec2, mark_size: [f32; 2]) -> PixelRectangle {
        let top_left = self.picture_point(position) - Vec2::new(mark_size[0], mark_size[1]) * 0.5;
        PixelRectangle { left: top_left.x, top: top_left.y, right: top_left.x + mark_size[0], bottom: top_left.y + mark_size[1] }
    }

    /// Whom a pointer at `pointer` of the picture names: the played character (`player`: its name and where it
    /// stands) before the people of the map, those before its gates and the gates before the members of the party (their
    /// names and where they stand), as the old client looks them up. The reach around a person or a gate is the old client's,
    /// lopsided as it is there: half of it to the left and above the place,
    /// all of it to the right and below.
    pub fn pointed_place<'names>(&self, pointer: [f32; 2], player: Option<(&'names str, Vec2)>, marks: &'names [AreaMark], party_members: &[(&'names str, Vec2)]) -> Option<PointedPlace<'names>> {
        let pointed = self.map_position(Vec2::new(pointer[0], pointer[1]));
        let reach = self.map_size / self.picture_extent() * POINTING_REACH_PIXELS;
        let is_person_pointed_at = |person: &(&str, Vec2)| (person.1 - pointed).abs().cmplt(reach).all();
        if let Some((name, position)) = player.filter(is_person_pointed_at) {
            return Some(PointedPlace { name, position, kind: None });
        }
        let is_pointed_at = |mark: &AreaMark| mark.position.x - reach.x / 2.0 < pointed.x && mark.position.x + reach.x > pointed.x && mark.position.y - reach.x / 2.0 < pointed.y && mark.position.y + reach.y > pointed.y;
        let pointed_mark = [MarkKind::NonPlayer, MarkKind::Warp].into_iter().find_map(|kind| marks.iter().find(|mark| mark.kind == kind && is_pointed_at(mark))).map(|mark| PointedPlace { name: &mark.name, position: mark.position, kind: Some(mark.kind) });
        pointed_mark.or_else(|| party_members.iter().copied().find(is_person_pointed_at).map(|(name, position)| PointedPlace { name, position, kind: Some(MarkKind::PartyMember) }))
    }
}

/// Whether the blinking mark of the played character is shown `elapsed_milliseconds` after the game began.
pub fn is_player_mark_shown(elapsed_milliseconds: u128) -> bool {
    (elapsed_milliseconds / PLAYER_MARK_BLINK_MILLISECONDS) % 2 == 1
}

#[cfg(test)]
#[path = "../../../../../tests/unit/client/app/game/area_map.rs"]
mod tests;
