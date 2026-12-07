//! Placed map objects whose model or tree file exists in no pack, and area files without them.
//!
//! A map block's `areadata.txt` names what stands on it by the CRC of a property file; the property names the model
//! (`.gr2`) or the tree (`.spt`). The shipped client data places objects of decoration sets whose models were never
//! packed: the client finds nothing to draw and skips them. Removing those placements changes nothing that is seen
//! and frees every client from asking for the files again and again.
//!
//! Two property files can carry the same CRC and name different files; which one the old client ends up with
//! depends on its internal order. A CRC therefore counts as dead only when *none* of its property files names a file
//! that exists: nothing the old client may be drawing is ever removed.

use std::collections::HashMap;

use hyunasf_assets::formats::terrain::property::{ObjectProperty, PropertyKind};

/// The lines that open and close one placed object in `areadata.txt`.
const OBJECT_START_PREFIX: &[u8] = b"Start Object";
const OBJECT_END: &[u8] = b"End Object";
/// The CRC is the second value line of an object: after the `Start` line and the position.
const CRC_LINE_INDEX_IN_OBJECT: usize = 2;

/// The model or tree file a property makes the client load for a placed object; `None` for kinds that load none
/// here (effects, sounds, unknown kinds).
pub fn drawn_file(property: &ObjectProperty) -> Option<&str> {
    match &property.kind {
        PropertyKind::Building { building_file, .. } => Some(building_file),
        PropertyKind::DungeonBlock { dungeon_block_file } => Some(dungeon_block_file),
        PropertyKind::Tree { tree_file, .. } => Some(tree_file),
        PropertyKind::Effect { .. } | PropertyKind::Ambience { .. } | PropertyKind::Unknown { .. } => None,
    }
}

/// Collects, per CRC, whether any property file with that CRC can be drawn.
#[derive(Debug, Default)]
pub struct DeadPropertyIndex {
    /// CRC -> (a file one of its properties names, whether some property's file exists or needs none).
    by_crc: HashMap<u32, (String, bool)>,
}

impl DeadPropertyIndex {
    /// Notes one property file. `file_exists` answers whether a pack holds the path.
    pub fn add(&mut self, property: &ObjectProperty, file_exists: impl Fn(&str) -> bool) {
        let (named_file, is_alive) = match drawn_file(property) {
            Some(file) => (file.to_owned(), file_exists(file)),
            // Nothing to load: such an object is never "missing".
            None => (String::new(), true),
        };
        let entry = self.by_crc.entry(property.crc).or_insert((named_file, false));
        entry.1 |= is_alive;
    }

    /// The missing file of the CRC when every property file carrying it names a file no pack holds.
    pub fn missing_file_of(&self, crc: u32) -> Option<&str> {
        self.by_crc.get(&crc).filter(|(_, is_alive)| !is_alive).map(|(file, _)| file.as_str())
    }

    /// How many CRCs are dead.
    pub fn dead_count(&self) -> usize {
        self.by_crc.values().filter(|(_, is_alive)| !is_alive).count()
    }
}

/// An `areadata.txt` without some of its objects.
#[derive(Debug, PartialEq, Eq)]
pub struct StrippedArea {
    pub content: Vec<u8>,
    /// The CRC of every removed object, in file order.
    pub removed_crcs: Vec<u32>,
}

/// Removes the objects of an `areadata.txt` whose CRC `is_dead`. Everything else stays byte for byte, the numbers
/// of the remaining objects and the `ObjectCount` line included: the client visits `Object000` up to the count and
/// skips numbers that are not there. `None` when nothing has to go.
pub fn strip_dead_objects(area_data: &[u8], is_dead: impl Fn(u32) -> bool) -> Option<StrippedArea> {
    let (mut content, mut removed_crcs) = (Vec::with_capacity(area_data.len()), Vec::new());
    // The lines of the object being read, the `Start` line first; empty outside of objects.
    let mut object_lines: Vec<&[u8]> = Vec::new();
    for line in area_data.split_inclusive(|&byte| byte == b'\n') {
        let trimmed = line.trim_ascii();
        if object_lines.is_empty() && !trimmed.starts_with(OBJECT_START_PREFIX) {
            content.extend_from_slice(line);
            continue;
        }
        object_lines.push(line);
        if trimmed != OBJECT_END {
            continue;
        }
        let value_lines: Vec<&[u8]> = object_lines.iter().map(|line| line.trim_ascii()).filter(|line| !line.is_empty()).collect();
        let crc = value_lines.get(CRC_LINE_INDEX_IN_OBJECT).and_then(|line| std::str::from_utf8(line).ok()).and_then(|text| text.parse::<u32>().ok());
        match crc.filter(|crc| is_dead(*crc)) {
            Some(crc) => removed_crcs.push(crc),
            None => object_lines.iter().for_each(|line| content.extend_from_slice(line)),
        }
        object_lines.clear();
    }
    // An object the file never closes is kept as it is.
    object_lines.iter().for_each(|line| content.extend_from_slice(line));
    (!removed_crcs.is_empty()).then_some(StrippedArea { content, removed_crcs })
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: &str = "AreaDataFile\r\nStart Object000\r\n    1.0 -2.0 3.0\r\n    111\r\n    0.0#0.0#90.0\r\nEnd Object\r\nStart Object001\r\n    4.0 -5.0 6.0\r\n    222\r\nEnd Object\r\nStart Object002\r\n    7.0 -8.0 9.0\r\n    111\r\n    0.0#0.0#0.0\r\n    31.0\r\nEnd Object\r\nObjectCount 3\r\n";

    fn property(crc: u32, kind: PropertyKind) -> ObjectProperty {
        let mut property = ObjectProperty::parse(format!("YPRT\r\n{crc}\r\npropertyname \"x\"\r\npropertytype \"Effect\"\r\neffectfile \"x.mse\"\r\n").as_bytes()).unwrap();
        property.kind = kind;
        property
    }

    fn building(crc: u32, file: &str) -> ObjectProperty {
        property(crc, PropertyKind::Building { building_file: file.to_owned(), casts_shadow: false })
    }

    #[test]
    fn dead_objects_are_removed_and_the_rest_stays_byte_for_byte() {
        let stripped = strip_dead_objects(AREA.as_bytes(), |crc| crc == 111).unwrap();
        assert_eq!(stripped.removed_crcs, [111, 111]);
        assert_eq!(String::from_utf8(stripped.content).unwrap(), "AreaDataFile\r\nStart Object001\r\n    4.0 -5.0 6.0\r\n    222\r\nEnd Object\r\nObjectCount 3\r\n");
    }

    #[test]
    fn a_file_without_dead_objects_is_left_alone() {
        assert_eq!(strip_dead_objects(AREA.as_bytes(), |crc| crc == 999), None);
        assert_eq!(strip_dead_objects(b"AreaDataFile\nObjectCount 0\n", |_| true), None);
    }

    #[test]
    fn an_unclosed_or_odd_object_is_kept() {
        let odd = "AreaDataFile\nStart Object000\n    1 2 3\n    not-a-number\nEnd Object\nStart Object001\n    1 2 3\n    111\n";
        assert_eq!(strip_dead_objects(odd.as_bytes(), |_| true), None);
    }

    #[test]
    fn a_crc_is_dead_only_when_none_of_its_properties_can_be_drawn() {
        let exists = |file: &str| file == "there.gr2";
        let mut index = DeadPropertyIndex::default();
        index.add(&building(1, "gone.gr2"), exists);
        index.add(&building(2, "gone.gr2"), exists);
        index.add(&building(2, "there.gr2"), exists);
        index.add(&building(3, "there.gr2"), exists);
        index.add(&property(4, PropertyKind::Effect { effect_file: "gone.mse".to_owned() }), exists);
        index.add(&property(5, PropertyKind::Tree { tree_file: "gone.spt".to_owned(), size: 0.0, variance: 0.0 }), exists);
        assert_eq!(index.missing_file_of(1), Some("gone.gr2"));
        assert_eq!(index.missing_file_of(2), None, "another property file with the same CRC names a model that exists");
        assert_eq!(index.missing_file_of(3), None);
        assert_eq!(index.missing_file_of(4), None, "effects are not loaded as models");
        assert_eq!(index.missing_file_of(5), Some("gone.spt"));
        assert_eq!(index.missing_file_of(6), None, "a CRC without a property is not known to be dead");
        assert_eq!(index.dead_count(), 2);
    }
}
