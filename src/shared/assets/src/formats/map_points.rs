//! The places a map's large picture (the area map) marks: where the map's NPCs and gates stand. One file per map
//! and language, `locale/<language>/map/<map>_point.txt`, one place per line:
//! `<number> <x> <y> <vnum>`, separated by tabs or spaces, x and y in centimetres from the map's first corner.
//!
//! This is the layout the old client reads when built with `ENABLE_GF_ATLAS_MARK_INFO`
//! (`CPythonMiniMap::__LoadAtlasMarkInfo`): the name and the kind of each place come from the monster table by
//! its vnum, not from the file. The line's number only keys the line there and is not kept.

use super::latin1::decode_latin1;

/// One marked place of a map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapPoint {
    /// Centimetres from the map's first corner.
    pub x: f32,
    pub y: f32,
    /// Who stands there, by the monster table's number.
    pub vnum: u32,
}

/// Pack path of the places of the map `map_name` in `language` (the locale folder: `tr`, `en`, ...).
pub fn map_points_path(language: &str, map_name: &str) -> String {
    format!("locale/{language}/map/{map_name}_point.txt")
}

/// Reads the places of a map. A line that is not a place (too few fields, something that is no number) is left
/// out, as the old client leaves out what it cannot look up.
pub fn parse_map_points(data: &[u8]) -> Vec<MapPoint> {
    decode_latin1(data).lines().filter_map(point_of_line).collect()
}

fn point_of_line(line: &str) -> Option<MapPoint> {
    let mut fields = line.split_whitespace().skip(1);
    let (x, y, vnum) = (fields.next()?.parse().ok()?, fields.next()?.parse().ok()?, fields.next()?.parse().ok()?);
    Some(MapPoint { x, y, vnum })
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/assets/formats/map_points.rs"]
mod tests;
