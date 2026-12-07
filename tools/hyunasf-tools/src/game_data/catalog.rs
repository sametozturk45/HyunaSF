//! The few item / mob proto columns the relation index needs, taken from the tables the server's own proto reader
//! builds (`hyunasf_proto::item_proto::load_item_proto`, `hyunasf_proto::mob_proto::load_mob_proto`).
//!
//! Vnum ranges: an `ITEM_VNUM~RANGE` row (`110000~110099`) is one item whose "canonical" vnum is the first of the
//! range. Every vnum of the range resolves to that row, as `hyunasf_game_service::boot_tables::BootTables::item` does.
//! The last vnum of the range is included here (as the proto file writes it and as `formats::proto_text::VnumRange`
//! reads it).

use std::collections::{BTreeMap, HashMap};

use hyunasf_protocol::generated::tables::{ItemTable, MobTable};
use serde::Serialize;

/// The proto columns of one item row that relations are built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ItemFacts {
    /// First (canonical) vnum of the row.
    pub vnum: u32,
    /// Last vnum of the row; equals `vnum` for a row that is not a range.
    pub range_end: u32,
    /// `ITEM_TYPE` as a number (index into `hyunasf_proto::tables::ITEM_TYPE_NAMES`).
    pub item_type: u8,
    /// `SUB_TYPE` as a number (index into the type's list of `hyunasf_proto::tables::ITEM_SUB_TYPE_NAMES`).
    pub sub_type: u8,
    /// Wear flags as a bit mask (bit = index into `hyunasf_proto::tables::ITEM_WEAR_FLAG_NAMES`).
    pub wear_flags: u32,
    /// The item this one becomes when upgraded (0: none).
    pub refined_vnum: u32,
    /// The `refine_proto` row with the upgrade's cost and materials (0: none).
    pub refine_set: u32,
}

/// Items by vnum, with the lookups relations need.
#[derive(Debug, Clone, Default)]
pub struct ItemCatalog {
    items: BTreeMap<u32, ItemFacts>,
    /// `(first, last)` of the range rows, sorted by first vnum.
    ranges: Vec<(u32, u32)>,
    /// Internal name (`ITEM_NAME(K)` bytes as the server stores them) -> vnum.
    vnum_by_name: HashMap<Vec<u8>, u32>,
    vnums_by_refine_set: BTreeMap<u32, Vec<u32>>,
    refine_predecessors: HashMap<u32, Vec<u32>>,
}

impl ItemCatalog {
    /// Builds the catalog from loaded proto rows.
    pub fn from_tables(tables: &[ItemTable]) -> Self {
        let mut catalog = Self::default();
        let mut sorted: Vec<&ItemTable> = tables.iter().collect();
        sorted.sort_by_key(|item| item.vnum);
        for item in sorted {
            let facts = ItemFacts {
                vnum: item.vnum,
                range_end: item.vnum + item.vnum_range,
                item_type: item.kind,
                sub_type: item.sub_type,
                wear_flags: item.wear_flags,
                refined_vnum: item.refined_vnum,
                refine_set: u32::from(item.refine_set),
            };
            if facts.range_end > facts.vnum {
                catalog.ranges.push((facts.vnum, facts.range_end));
            }
            // The lowest vnum keeps a name that several items share.
            catalog.vnum_by_name.entry(item.name.as_bytes().to_vec()).or_insert(item.vnum);
            if facts.refine_set != 0 {
                catalog.vnums_by_refine_set.entry(facts.refine_set).or_default().push(facts.vnum);
            }
            if facts.refined_vnum != 0 && facts.refined_vnum != facts.vnum {
                catalog.refine_predecessors.entry(facts.refined_vnum).or_default().push(facts.vnum);
            }
            catalog.items.insert(facts.vnum, facts);
        }
        catalog
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The row holding `vnum`: its own row, or the range row containing it.
    pub fn get(&self, vnum: u32) -> Option<&ItemFacts> {
        self.items.get(&vnum).or_else(|| {
            let (first, _) = self.ranges.iter().find(|(first, last)| (*first..=*last).contains(&vnum))?;
            self.items.get(first)
        })
    }

    pub fn contains(&self, vnum: u32) -> bool {
        self.get(vnum).is_some()
    }

    /// The first vnum of the row holding `vnum`; `vnum` itself when no row holds it.
    pub fn canonical_vnum(&self, vnum: u32) -> u32 {
        self.get(vnum).map_or(vnum, |facts| facts.vnum)
    }

    /// The item with this internal name (the bytes of the proto's name column).
    pub fn vnum_by_name(&self, name: &[u8]) -> Option<u32> {
        self.vnum_by_name.get(name).copied()
    }

    /// Items whose upgrade uses this `refine_proto` row, by vnum.
    pub fn vnums_with_refine_set(&self, refine_set: u32) -> &[u32] {
        self.vnums_by_refine_set.get(&refine_set).map(Vec::as_slice).unwrap_or_default()
    }

    /// Items that become `vnum` when upgraded, by vnum.
    pub fn refine_predecessors(&self, vnum: u32) -> &[u32] {
        self.refine_predecessors.get(&vnum).map(Vec::as_slice).unwrap_or_default()
    }

    /// Every row, by vnum.
    pub fn iter(&self) -> impl Iterator<Item = &ItemFacts> {
        self.items.values()
    }
}

/// The proto columns of one mob row that relations are built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MobFacts {
    pub vnum: u32,
    pub level: u8,
    /// `RANK` as a number (index into `hyunasf_proto::tables::MOB_RANK_NAMES`).
    pub rank: u8,
    /// `TYPE` as a number (index into `hyunasf_proto::tables::MOB_TYPE_NAMES`).
    pub mob_type: u8,
    /// The `DROP_ITEM` column: the item whose chance `etc_drop_item.txt` names (0: none).
    pub drop_item_vnum: u32,
}

/// Mobs by vnum.
#[derive(Debug, Clone, Default)]
pub struct MobCatalog {
    mobs: BTreeMap<u32, MobFacts>,
}

impl MobCatalog {
    pub fn from_tables(tables: &[MobTable]) -> Self {
        let mobs = tables.iter().map(|mob| (mob.vnum, MobFacts { vnum: mob.vnum, level: mob.level, rank: mob.rank, mob_type: mob.kind, drop_item_vnum: mob.drop_item_vnum })).collect();
        Self { mobs }
    }

    pub fn len(&self) -> usize {
        self.mobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.mobs.is_empty()
    }

    pub fn get(&self, vnum: u32) -> Option<&MobFacts> {
        self.mobs.get(&vnum)
    }

    pub fn contains(&self, vnum: u32) -> bool {
        self.mobs.contains_key(&vnum)
    }

    /// Every row, by vnum.
    pub fn iter(&self) -> impl Iterator<Item = &MobFacts> {
        self.mobs.values()
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use hyunasf_protocol::wire::FixedCString;

    use super::*;

    /// An item row with the columns the catalog reads.
    pub fn item(vnum: u32, range: u32, name: &str, refined_vnum: u32, refine_set: u16) -> ItemTable {
        ItemTable { vnum, vnum_range: range, name: FixedCString::from_text(name), refined_vnum, refine_set, ..ItemTable::default() }
    }

    pub fn mob(vnum: u32, drop_item_vnum: u32) -> MobTable {
        MobTable { vnum, drop_item_vnum, level: 10, ..MobTable::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{item, mob};
    use super::*;

    #[test]
    fn range_rows_answer_for_every_vnum_of_the_range() {
        let catalog = ItemCatalog::from_tables(&[item(10, 0, "Sword", 11, 1), item(11, 0, "Sword", 0, 0), item(110_000, 99, "Ring", 0, 0)]);
        assert_eq!(catalog.len(), 3);
        assert_eq!(catalog.get(110_050).map(|facts| (facts.vnum, facts.range_end)), Some((110_000, 110_099)));
        assert_eq!(catalog.canonical_vnum(110_099), 110_000);
        assert_eq!(catalog.canonical_vnum(110_100), 110_100, "outside the range: unchanged");
        assert!(!catalog.contains(12));
    }

    #[test]
    fn names_refine_sets_and_predecessors_are_indexed() {
        let catalog = ItemCatalog::from_tables(&[item(11, 0, "Sword", 12, 1), item(10, 0, "Sword", 11, 1), item(12, 0, "Blade", 12, 0)]);
        assert_eq!(catalog.vnum_by_name(b"Sword"), Some(10), "the lowest vnum keeps a shared name");
        assert_eq!(catalog.vnums_with_refine_set(1), [10, 11]);
        assert_eq!(catalog.refine_predecessors(11), [10]);
        assert_eq!(catalog.refine_predecessors(12), [11], "an item that refines into itself is not its own predecessor");
    }

    #[test]
    fn mobs_keep_their_drop_item() {
        let catalog = MobCatalog::from_tables(&[mob(101, 30_001)]);
        assert_eq!(catalog.get(101).map(|facts| facts.drop_item_vnum), Some(30_001));
        assert!(!catalog.contains(102));
    }
}
