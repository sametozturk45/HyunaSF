//! Locale name files (`item_names.txt`, `mob_names.txt`): `VNUM<TAB>NAME`, one header row.

use std::collections::HashMap;

use crate::csv::{CsvTable, parse_c_integer};

/// `vnum -> display name` (raw latin1 bytes). Later rows overwrite earlier ones, like the original `std::map` assignment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NameMap {
    names: HashMap<i32, Vec<u8>>,
}

impl NameMap {
    pub fn parse(source_name: &str, bytes: &[u8]) -> Self {
        let table = CsvTable::parse(source_name, bytes, b'\t');
        let mut names = HashMap::new();
        for row in table.data_rows() {
            // Rows without a name column are skipped ("skip noname").
            if let [vnum, name, ..] = row.fields() {
                names.insert(parse_c_integer(vnum) as i32, name.clone());
            }
        }
        Self { names }
    }

    pub fn get(&self, vnum: u32) -> Option<&[u8]> {
        self.names.get(&(vnum as i32)).map(Vec::as_slice)
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/proto/names.rs"]
mod tests;
