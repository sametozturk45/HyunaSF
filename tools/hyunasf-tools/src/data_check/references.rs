//! What the data files point at: items and mobs of the proto tables, mob groups (`group.txt`) and group groups
//! (`group_group.txt`). Item fields are resolved like the servers do: a number that is an item (or inside an item's
//! vnum range), otherwise the item's internal name from `item_proto.txt` (the bytes of the name column).

use std::collections::BTreeSet;

use crate::formats::group_text::parse_group_text;
use crate::game_data::catalog::{ItemCatalog, MobCatalog};

#[derive(Debug, Default)]
pub struct DataReferences {
    pub items: ItemCatalog,
    pub mobs: MobCatalog,
    /// `Vnum` of every `group.txt` group the server loads (it needs a numeric `Vnum` and a `Leader <name> <vnum>`
    /// line, see `MobGroups::parse_groups`).
    pub group_vnums: BTreeSet<u32>,
    /// `Vnum` of every `group_group.txt` group (needs a numeric `Vnum`).
    pub group_group_vnums: BTreeSet<u32>,
}

impl DataReferences {
    pub fn new(items: ItemCatalog, mobs: MobCatalog, group_text: &str, group_group_text: &str) -> Self {
        Self { items, mobs, group_vnums: loaded_group_vnums(group_text), group_group_vnums: group_group_vnums(group_group_text) }
    }

    /// Whether the proto tables were loaded (cross checks are skipped without them).
    pub fn has_items(&self) -> bool {
        !self.items.is_empty()
    }

    pub fn has_mobs(&self) -> bool {
        !self.mobs.is_empty()
    }

    /// The vnum an item field names: a known vnum, or an internal item name. Text is one character per byte.
    pub fn resolve_item(&self, field: &str) -> Option<u32> {
        if let Some(vnum) = field.parse::<u32>().ok().filter(|vnum| self.items.contains(*vnum)) {
            return Some(vnum);
        }
        let bytes: Vec<u8> = field.chars().map(|character| character as u32 as u8).collect();
        self.items.vnum_by_name(&bytes)
    }
}

fn loaded_group_vnums(text: &str) -> BTreeSet<u32> {
    parse_group_text(text)
        .groups
        .iter()
        .filter(|group| group.value_of("Leader").and_then(|fields| fields.get(1)).is_some_and(|vnum| vnum.parse::<u32>().is_ok()))
        .filter_map(|group| group.first_value_of("Vnum")?.parse().ok())
        .collect()
}

fn group_group_vnums(text: &str) -> BTreeSet<u32> {
    parse_group_text(text).groups.iter().filter_map(|group| group.first_value_of("Vnum")?.parse().ok()).collect()
}

#[cfg(test)]
mod tests {
    use crate::data_check::test_support::data_set;

    #[test]
    fn items_resolve_by_vnum_or_name() {
        let data = data_set(&[("group.txt", "Group a\n{\n\tLeader\tx\t101\n\tVnum\t7\n}\nGroup b\n{\n\tVnum\t8\n}\n")]);
        let references = &data.references;
        assert_eq!(references.resolve_item("19"), Some(19));
        assert_eq!(references.resolve_item("potion"), Some(27001));
        assert_eq!(references.resolve_item("99999"), None);
        assert!(references.group_vnums.contains(&7));
        // Without a leader the server does not load the group.
        assert!(!references.group_vnums.contains(&8));
    }
}
