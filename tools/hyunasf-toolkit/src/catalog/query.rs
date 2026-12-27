//! Searching, filtering and sorting the catalog for the gallery pages. Pure: works on record slices and returns
//! positions, so the galleries never copy records.

use hyunasf_tools::management::players::CharacterSummary;

use super::filters::{ItemFilters, MobFilters, RelationSets};
use super::records::{ItemRecord, MobRecord};

/// What the search box of a gallery holds, prepared once per change.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchText {
    lowered: String,
    vnum: Option<u32>,
}

/// Text prepared for searching: lower case, with the Turkish letters and common accents folded to their plain
/// Latin letter, so "kilic" finds "Kılıç" and "iksir" finds "İksir".
pub fn fold_for_search(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            'İ' | 'I' | 'ı' | 'î' | 'í' | 'ì' | 'Î' | 'Í' => folded.push('i'),
            'ş' | 'Ş' | 'ß' => folded.push('s'),
            'ğ' | 'Ğ' => folded.push('g'),
            'ç' | 'Ç' => folded.push('c'),
            'ö' | 'Ö' | 'ó' | 'ô' | 'Ó' | 'Ô' => folded.push('o'),
            'ü' | 'Ü' | 'ú' | 'û' | 'Ú' | 'Û' => folded.push('u'),
            'â' | 'á' | 'à' | 'ä' | 'Â' | 'Á' | 'À' | 'Ä' => folded.push('a'),
            'é' | 'è' | 'ê' | 'É' | 'È' | 'Ê' => folded.push('e'),
            other => folded.extend(other.to_lowercase()),
        }
    }
    folded
}

impl SearchText {
    pub fn new(text: &str) -> Self {
        let trimmed = text.trim();
        Self { lowered: fold_for_search(trimmed), vnum: trimmed.trim_start_matches('#').parse().ok() }
    }

    /// True when `folded_names` (already passed through [`fold_for_search`]) contains the text.
    pub fn matches_folded(&self, folded_names: &str) -> bool {
        !self.is_empty() && folded_names.contains(&self.lowered)
    }

    pub fn is_empty(&self) -> bool {
        self.lowered.is_empty()
    }

    /// True for an empty search, a name containing the text, or a vnum range containing the typed number.
    pub fn matches(&self, name: &str, vnum: u32, vnum_end: u32) -> bool {
        if self.is_empty() {
            return true;
        }
        if self.vnum.is_some_and(|wanted| (vnum..=vnum_end).contains(&wanted) || vnum.to_string().starts_with(&wanted.to_string())) {
            return true;
        }
        fold_for_search(name).contains(&self.lowered)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortOrder {
    /// File order (ascending vnum in practice).
    #[default]
    Number,
    Name,
    /// Highest level first.
    LevelDescending,
    LevelAscending,
}

impl SortOrder {
    pub const ALL: [SortOrder; 4] = [Self::Number, Self::Name, Self::LevelAscending, Self::LevelDescending];

    pub fn label(self) -> &'static str {
        match self {
            Self::Number => "Numaraya göre",
            Self::Name => "Ada göre",
            Self::LevelAscending => "Seviye (artan)",
            Self::LevelDescending => "Seviye (azalan)",
        }
    }
}

/// One result of the global search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchHit {
    Item(u32),
    Mob(u32),
    /// A character, by its id.
    Player(u32),
    Quest(String),
}

/// How well a name answers the search: lower is better; `None` is no match.
fn match_rank(search: &SearchText, name: &str, search_names: &str, vnum: u32, vnum_end: u32) -> Option<u8> {
    if search.vnum.is_some_and(|wanted| (vnum..=vnum_end).contains(&wanted)) {
        return Some(0);
    }
    let folded = fold_for_search(name);
    if folded == search.lowered {
        Some(1)
    } else if folded.starts_with(&search.lowered) {
        Some(2)
    } else if folded.contains(&search.lowered) {
        Some(3)
    } else if search.matches_folded(search_names) {
        Some(4)
    } else {
        None
    }
}

/// The best matches for `text` among items, mobs and quest names: at most `limit_per_kind` of each, best first.
pub fn global_search(items: &[ItemRecord], mobs: &[MobRecord], quest_names: &[&str], players: &[CharacterSummary], text: &str, limit_per_kind: usize) -> Vec<SearchHit> {
    let search = SearchText::new(text);
    if search.is_empty() {
        return Vec::new();
    }
    let best = |mut ranked: Vec<(u8, usize, SearchHit)>| -> Vec<SearchHit> {
        ranked.sort_by_key(|(rank, length, _)| (*rank, *length));
        ranked.into_iter().take(limit_per_kind).map(|(_, _, hit)| hit).collect()
    };
    let mut hits = best(items.iter().filter_map(|item| Some((match_rank(&search, &item.name, &item.search_names, item.vnum, item.vnum_end)?, item.name.len(), SearchHit::Item(item.vnum)))).collect());
    hits.extend(best(mobs.iter().filter_map(|mob| Some((match_rank(&search, &mob.name, &mob.search_names, mob.vnum, mob.vnum)?, mob.name.len(), SearchHit::Mob(mob.vnum)))).collect()));
    hits.extend(best(players.iter().filter_map(|player| Some((match_rank(&search, &player.name, &fold_for_search(&player.login), player.id, player.id)?, player.name.len(), SearchHit::Player(player.id)))).collect()));
    hits.extend(best(quest_names.iter().filter_map(|name| Some((match_rank(&search, name, "", 0, 0).filter(|rank| *rank > 0)?, name.len(), SearchHit::Quest((*name).to_string())))).collect()));
    hits
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemQuery {
    pub search: SearchText,
    pub filters: ItemFilters,
    pub sort: SortOrder,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MobQuery {
    pub search: SearchText,
    pub filters: MobFilters,
    pub sort: SortOrder,
}

fn sorted_positions<Record>(records: &[Record], mut positions: Vec<usize>, sort: SortOrder, name: impl Fn(&Record) -> &str, level: impl Fn(&Record) -> i64) -> Vec<usize> {
    match sort {
        SortOrder::Number => {}
        SortOrder::Name => positions.sort_by_cached_key(|position| name(&records[*position]).to_lowercase()),
        SortOrder::LevelAscending => positions.sort_by_key(|position| level(&records[*position])),
        SortOrder::LevelDescending => positions.sort_by_key(|position| std::cmp::Reverse(level(&records[*position]))),
    }
    positions
}

/// Positions of the items matching `query`, in the query's order.
pub fn filter_items(records: &[ItemRecord], query: &ItemQuery, relations: Option<&RelationSets>) -> Vec<usize> {
    let positions = records
        .iter()
        .enumerate()
        .filter(|(_, record)| query.filters.matches(record, relations))
        .filter(|(_, record)| query.search.matches(&record.name, record.vnum, record.vnum_end) || query.search.matches_folded(&record.search_names))
        .map(|(position, _)| position)
        .collect();
    sorted_positions(records, positions, query.sort, |record| &record.name, |record| record.level_limit.unwrap_or(0))
}

/// Positions of the mobs matching `query`, in the query's order.
pub fn filter_mobs(records: &[MobRecord], query: &MobQuery, relations: Option<&RelationSets>) -> Vec<usize> {
    let positions = records
        .iter()
        .enumerate()
        .filter(|(_, record)| query.filters.matches(record, relations))
        .filter(|(_, record)| query.search.matches(&record.name, record.vnum, record.vnum) || query.search.matches_folded(&record.search_names))
        .map(|(position, _)| position)
        .collect();
    sorted_positions(records, positions, query.sort, |record| &record.name, |record| record.level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::filters::ItemCategory;

    fn item(vnum: u32, name: &str, item_type: &str, level: Option<i64>) -> ItemRecord {
        ItemRecord { vnum, vnum_end: vnum, name: name.to_string(), item_type: item_type.to_string(), level_limit: level, ..ItemRecord::default() }
    }

    fn items() -> Vec<ItemRecord> {
        vec![item(10, "Sword+0", "ITEM_WEAPON", Some(1)), item(19, "Sword+9", "ITEM_WEAPON", Some(30)), item(27001, "Red Potion", "ITEM_USE", None), ItemRecord { vnum_end: 110_099, ..item(110_000, "Dragon Ring", "ITEM_UNIQUE", Some(75)) }]
    }

    #[test]
    fn search_by_name_number_and_range() {
        let records = items();
        let hits = |text: &str| filter_items(&records, &ItemQuery { search: SearchText::new(text), ..ItemQuery::default() }, None);
        assert_eq!(hits(""), [0, 1, 2, 3]);
        assert_eq!(hits("sWORD"), [0, 1]);
        assert_eq!(hits("19"), [1]);
        assert_eq!(hits("#1"), [0, 1, 3]);
        assert_eq!(hits("110050"), [3]);
        assert_eq!(hits("nothing"), Vec::<usize>::new());
    }

    #[test]
    fn search_ignores_turkish_letters_and_looks_into_every_language() {
        let mut records = vec![item(19, "Kılıç+9", "ITEM_WEAPON", None), item(27001, "Kırmızı İksir(K)", "ITEM_USE", None)];
        records[0].search_names = fold_for_search("Sword+9\nSchwert+9");
        let hits = |text: &str| filter_items(&records, &ItemQuery { search: SearchText::new(text), ..ItemQuery::default() }, None);
        assert_eq!(hits("kilic"), [0]);
        assert_eq!(hits("KILIÇ"), [0]);
        assert_eq!(hits("iksir"), [1]);
        assert_eq!(hits("schwert"), [0]);
        assert_eq!(fold_for_search("İĞÜŞÖÇ ığüşöç"), "igusoc igusoc");
    }

    #[test]
    fn global_search_ranks_exact_and_prefix_matches_first() {
        let records = items();
        let mobs = vec![MobRecord { vnum: 101, name: "Sword Master".to_string(), ..MobRecord::default() }];
        let hits = global_search(&records, &mobs, &["sword_quest", "other"], &[], "sword", 1);
        assert_eq!(hits, [SearchHit::Item(10), SearchHit::Mob(101), SearchHit::Quest("sword_quest".to_string())]);
        assert_eq!(global_search(&records, &mobs, &[], &[], "19", 5)[0], SearchHit::Item(19));
        assert!(global_search(&records, &mobs, &["a"], &[], "  ", 5).is_empty());
    }

    #[test]
    fn filters_and_sorting() {
        let records = items();
        let weapons = ItemQuery { filters: ItemFilters { categories: [ItemCategory::Weapon].into(), ..ItemFilters::default() }, sort: SortOrder::LevelDescending, ..ItemQuery::default() };
        assert_eq!(filter_items(&records, &weapons, None), [1, 0]);
        let by_name = ItemQuery { sort: SortOrder::Name, ..ItemQuery::default() };
        assert_eq!(filter_items(&records, &by_name, None), [3, 2, 0, 1]);
    }

    #[test]
    fn mobs_filter_by_type_rank_and_search() {
        let mob = |vnum: u32, name: &str, mob_type: &str, rank: &str, level: i64| MobRecord { vnum, name: name.to_string(), mob_type: mob_type.to_string(), rank: rank.to_string(), level, ..MobRecord::default() };
        let records = vec![mob(101, "Wild Dog", "MONSTER", "PAWN", 1), mob(691, "Chief Orc", "MONSTER", "BOSS", 50), mob(9001, "Armour Shop", "NPC", "PAWN", 1)];
        let query = MobQuery { filters: MobFilters { types: ["MONSTER".to_string()].into(), ..MobFilters::default() }, sort: SortOrder::LevelDescending, ..MobQuery::default() };
        assert_eq!(filter_mobs(&records, &query, None), [1, 0]);
        let query = MobQuery { filters: MobFilters { ranks: ["BOSS".to_string()].into(), ..MobFilters::default() }, ..MobQuery::default() };
        assert_eq!(filter_mobs(&records, &query, None), [1]);
        let query = MobQuery { search: SearchText::new("shop"), ..MobQuery::default() };
        assert_eq!(filter_mobs(&records, &query, None), [2]);
    }
}
