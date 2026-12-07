//! A compact `vnum -> name` table of one language: every name lives in one string, the entries are sorted by vnum
//! and looked up with a binary search. Pure data; building it from the client's files is [`super::language_data`].
//!
//! An entry may stand for a vnum range (`vnum ..= last_vnum`, the dragon soul stones); [`NameTable::get`] resolves a
//! vnum inside a range to the range's name.

/// One name with the vnums it stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameRecord<'table> {
    /// The (first) vnum.
    pub vnum: u32,
    /// The last vnum of the range; equal to `vnum` for a normal entry.
    pub last_vnum: u32,
    pub name: &'table str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct NameEntry {
    vnum: u32,
    last_vnum: u32,
    text_start: u32,
    text_length: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NameTable {
    /// Every name, one after the other.
    text: String,
    /// Sorted by vnum, one entry per vnum.
    entries: Vec<NameEntry>,
    /// Positions (in `entries`) of the entries that stand for a range, in vnum order.
    range_positions: Vec<usize>,
}

/// Collects names in any order and builds the sorted table.
#[derive(Debug, Default)]
pub struct NameTableBuilder {
    text: String,
    entries: Vec<NameEntry>,
}

impl NameTableBuilder {
    pub fn with_capacity(entry_count: usize, text_bytes: usize) -> Self {
        Self { text: String::with_capacity(text_bytes), entries: Vec::with_capacity(entry_count) }
    }

    /// Adds a name for `vnum ..= last_vnum`. Only trailing whitespace is removed from the name; a name that is empty
    /// after that is not added (an empty name is "no translation").
    pub fn push(&mut self, vnum: u32, last_vnum: u32, name: &str) {
        let name = name.trim_end();
        if name.is_empty() {
            return;
        }
        let text_start = self.text.len() as u32;
        self.text.push_str(name);
        self.entries.push(NameEntry { vnum, last_vnum: last_vnum.max(vnum), text_start, text_length: name.len() as u32 });
    }

    /// Sorts the entries; when a vnum was added more than once the first name wins.
    pub fn finish(mut self) -> NameTable {
        // Stable, so equal vnums keep their insertion order and `dedup_by_key` keeps the first.
        self.entries.sort_by_key(|entry| entry.vnum);
        self.entries.dedup_by_key(|entry| entry.vnum);
        let range_positions = self.entries.iter().enumerate().filter(|(_, entry)| entry.last_vnum > entry.vnum).map(|(position, _)| position).collect();
        NameTable { text: self.text, entries: self.entries, range_positions }
    }
}

impl NameTable {
    fn record(&self, entry: &NameEntry) -> NameRecord<'_> {
        let start = entry.text_start as usize;
        NameRecord { vnum: entry.vnum, last_vnum: entry.last_vnum, name: &self.text[start..start + entry.text_length as usize] }
    }

    /// The record that names `vnum`: the entry with exactly that vnum, otherwise the range that contains it.
    pub fn find(&self, vnum: u32) -> Option<NameRecord<'_>> {
        if let Ok(position) = self.entries.binary_search_by_key(&vnum, |entry| entry.vnum) {
            return Some(self.record(&self.entries[position]));
        }
        // The last range that starts at or before `vnum`.
        let following_range = self.range_positions.partition_point(|&position| self.entries[position].vnum <= vnum);
        let entry = &self.entries[*self.range_positions.get(following_range.checked_sub(1)?)?];
        (vnum <= entry.last_vnum).then(|| self.record(entry))
    }

    /// The name of `vnum` (also when it lies inside a range).
    pub fn get(&self, vnum: u32) -> Option<&str> {
        self.find(vnum).map(|record| record.name)
    }

    /// Every record in vnum order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = NameRecord<'_>> {
        self.entries.iter().map(|entry| self.record(entry))
    }

    /// Number of records (a range counts once).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(names: &[(u32, u32, &str)]) -> NameTable {
        let mut builder = NameTableBuilder::default();
        for (vnum, last_vnum, name) in names {
            builder.push(*vnum, *last_vnum, name);
        }
        builder.finish()
    }

    #[test]
    fn names_are_found_by_vnum_whatever_the_insertion_order() {
        let table = table(&[(299, 299, "Dolunay Kılıcı+9"), (19, 19, "Kılıç+9"), (27001, 27001, "Kırmızı İksir(K)")]);
        assert_eq!((table.len(), table.is_empty()), (3, false));
        assert_eq!(table.get(19), Some("Kılıç+9"));
        assert_eq!(table.get(299), Some("Dolunay Kılıcı+9"));
        assert_eq!(table.get(27001), Some("Kırmızı İksir(K)"));
        assert_eq!(table.get(20), None);
        assert_eq!(table.get(0), None);
        assert_eq!(table.get(u32::MAX), None);
        assert_eq!(table.iter().map(|record| record.vnum).collect::<Vec<_>>(), [19, 299, 27001]);
    }

    #[test]
    fn a_vnum_inside_a_range_resolves_to_the_range() {
        let table = table(&[(100, 100, "before"), (110_000, 110_099, "Elmas Ejderha Taşı"), (110_100, 110_199, "Yakut Ejderha Taşı"), (110_150, 110_150, "exact"), (200_000, 200_000, "after")]);
        assert_eq!(table.get(110_000), Some("Elmas Ejderha Taşı"));
        assert_eq!(table.get(110_057), Some("Elmas Ejderha Taşı"));
        assert_eq!(table.get(110_099), Some("Elmas Ejderha Taşı"));
        assert_eq!(table.get(110_100), Some("Yakut Ejderha Taşı"));
        assert_eq!(table.get(110_199), Some("Yakut Ejderha Taşı"));
        // An exact entry wins over the range around it.
        assert_eq!(table.get(110_150), Some("exact"));
        assert_eq!(table.get(110_200), None);
        assert_eq!(table.get(109_999), None);
        assert_eq!(table.get(101), None);
        assert_eq!(table.find(110_057), Some(NameRecord { vnum: 110_000, last_vnum: 110_099, name: "Elmas Ejderha Taşı" }));
        assert_eq!(table.find(100).map(|record| record.last_vnum), Some(100));
    }

    #[test]
    fn only_trailing_whitespace_is_removed_and_empty_names_are_skipped() {
        let table = table(&[(1, 1, "Kılıç+9 \t"), (2, 2, "  leading"), (3, 3, "   "), (4, 4, "")]);
        assert_eq!(table.len(), 2);
        assert_eq!(table.get(1), Some("Kılıç+9"));
        assert_eq!(table.get(2), Some("  leading"));
        assert_eq!(table.get(3), None);
    }

    #[test]
    fn the_first_name_of_a_repeated_vnum_wins() {
        let table = table(&[(51_999, 51_999, "first"), (7, 7, "other"), (51_999, 51_999, "second")]);
        assert_eq!(table.len(), 2);
        assert_eq!(table.get(51_999), Some("first"));
    }

    #[test]
    fn a_range_that_ends_before_it_starts_is_a_single_vnum() {
        let table = table(&[(50, 10, "odd")]);
        assert_eq!(table.find(50), Some(NameRecord { vnum: 50, last_vnum: 50, name: "odd" }));
        assert_eq!(table.get(51), None);
        assert_eq!(NameTable::default().get(1), None);
    }
}
