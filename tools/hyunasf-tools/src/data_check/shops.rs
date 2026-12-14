//! Checks of `shop_table_ex.txt` (NPC shops with tabs). The Rust server takes its shops from the database only; the
//! rules are the original's (`CShopManager::ReadShopTableEx` / `ConvertToShopItemTable`,
//! `game/src/shop_manager.cpp:396-509`), where almost every problem stops the server from booting:
//! * `Group ShopNPC` binds NPCs to shop groups (`<n> <npc vnum> <group name>`), at most [`SHOP_TAB_COUNT_MAX`] per NPC;
//! * a shop group needs `Vnum`, `Name` (shorter than [`SHOP_TAB_NAME_MAX`]), an optional `CoinType`
//!   (`Gold` / `SecondaryCoin`) and a child `Group Items` with `<n> <vnum> <count> <price>` rows, fewer than
//!   [`SHOP_HOST_ITEM_MAX_NUM`], every vnum an item (by number only);
//! * rows are taken in text order of their numbers (`10` before `2`).
//!
//! Not checked here (needs the database): an NPC that also has a database shop, an extended shop vnum that collides
//! with a database shop. The original reads the file only when the database has shops at all.

use std::collections::{BTreeMap, BTreeSet};

use super::groups::check_group_syntax;
use super::{DataCheck, DataSet, issue};
use crate::formats::group_text::{GroupNode, parse_group_text};
use crate::issues::{Issue, Severity};

const FILE: &str = "shop_table_ex.txt";
const NPC_GROUP: &str = "ShopNPC";
const ITEMS_GROUP: &str = "Items";
/// Tabs one NPC may have.
pub const SHOP_TAB_COUNT_MAX: usize = 3;
/// A tab name must be shorter than this.
pub const SHOP_TAB_NAME_MAX: usize = 32;
/// A tab must have fewer rows than this.
pub const SHOP_HOST_ITEM_MAX_NUM: usize = 40;
/// The count column is a `short` (`ENABLE_MAXIMUM_STACK`).
const MAXIMUM_COUNT: i64 = i16::MAX as i64;

pub struct ShopCheck;

impl DataCheck for ShopCheck {
    fn name(&self) -> &'static str {
        "shops"
    }

    fn description(&self) -> &'static str {
        "Sekmeli NPC dükkanları: shop_table_ex.txt"
    }

    fn locale_files(&self) -> &'static [&'static str] {
        &[FILE]
    }

    fn check(&self, data: &DataSet) -> Vec<Issue> {
        let mut issues = Vec::new();
        // A missing file is fine for the original (the extended shops are optional).
        let Some(text) = data.locale_text(FILE) else { return issues };
        let parsed = parse_group_text(text);
        check_group_syntax(FILE, text, &parsed, &mut issues);
        let fatal = |line: usize, message: String| issue(Severity::Error, FILE, line, format!("{message}; orijinal sunucu açılmaz"));
        let Some(npc_group) = parsed.groups.iter().find(|group| group.name.eq_ignore_ascii_case(NPC_GROUP)) else {
            issues.push(fatal(0, "'Group ShopNPC' yok".into()));
            return issues;
        };
        // Shop groups by lower case name; the first of a name wins.
        let mut shops: BTreeMap<String, &GroupNode> = BTreeMap::new();
        for group in parsed.groups.iter().filter(|group| !group.name.eq_ignore_ascii_case(NPC_GROUP)) {
            shops.entry(group.name.to_ascii_lowercase()).or_insert(group);
        }
        let mut tabs_per_npc: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        let mut used_shops = BTreeSet::new();
        for row in npc_group.numbered_lines() {
            let (Some(npc), Some(shop_name)) = (row.fields.first().and_then(|field| field.parse::<u32>().ok()), row.fields.get(1)) else {
                issues.push(fatal(row.line, "ShopNPC satırında 'npc' ve 'group' sütunları olmalı".into()));
                continue;
            };
            if data.references.has_mobs() && !data.references.mobs.contains(npc) {
                issues.push(issue(Severity::Warning, FILE, row.line, format!("NPC {npc} mob_proto'da yok; dükkan açılamaz")));
            }
            if !shops.contains_key(&shop_name.to_ascii_lowercase()) {
                issues.push(fatal(row.line, format!("'{shop_name}' grubu yok")));
                continue;
            }
            used_shops.insert(shop_name.to_ascii_lowercase());
            tabs_per_npc.entry(npc).or_default().push(row.line);
        }
        for (npc, lines) in &tabs_per_npc {
            if lines.len() > SHOP_TAB_COUNT_MAX {
                issues.push(fatal(lines[SHOP_TAB_COUNT_MAX], format!("NPC {npc} için {} sekme (en fazla {SHOP_TAB_COUNT_MAX})", lines.len())));
            }
        }
        let mut first_line_of_vnum: BTreeMap<u32, usize> = BTreeMap::new();
        for (name, shop) in &shops {
            if !used_shops.contains(name) {
                issues.push(issue(Severity::Info, FILE, shop.line, format!("'{}' grubunu hiçbir NPC kullanmıyor", shop.name)));
                continue;
            }
            check_shop(shop, data, &mut first_line_of_vnum, &mut issues);
        }
        issues
    }
}

fn check_shop(shop: &GroupNode, data: &DataSet, first_line_of_vnum: &mut BTreeMap<u32, usize>, issues: &mut Vec<Issue>) {
    let fatal = |line: usize, message: String| issue(Severity::Error, FILE, line, format!("{message}; orijinal sunucu açılmaz"));
    match shop.first_value_of("Vnum").and_then(|field| field.parse::<u32>().ok()) {
        None => issues.push(fatal(shop.line, format!("'{}' grubunda Vnum yok", shop.name))),
        Some(vnum) => {
            if let Some(first_line) = first_line_of_vnum.insert(vnum, shop.line) {
                issues.push(issue(Severity::Warning, FILE, shop.line, format!("dükkan vnum'u {vnum} {first_line}. satırdaki grupta da var")));
            }
        }
    }
    match shop.value_of("Name").map(|fields| fields.join(" ")) {
        None => issues.push(fatal(shop.line, format!("'{}' grubunda Name yok", shop.name))),
        Some(name) if name.chars().count() >= SHOP_TAB_NAME_MAX => issues.push(fatal(shop.line, format!("sekme adı '{name}' {SHOP_TAB_NAME_MAX} karakterden kısa olmalı"))),
        Some(_) => {}
    }
    if let Some(coin) = shop.first_value_of("CoinType").filter(|coin| !coin.eq_ignore_ascii_case("gold") && !coin.eq_ignore_ascii_case("secondarycoin")) {
        issues.push(fatal(shop.line, format!("bilinmeyen CoinType '{coin}' (Gold / SecondaryCoin)")));
    }
    if let Some(sort) = shop.first_value_of("Sort").filter(|sort| !sort.eq_ignore_ascii_case("asc") && !sort.eq_ignore_ascii_case("desc")) {
        issues.push(issue(Severity::Info, FILE, shop.line, format!("Sort '{sort}' tanınmıyor (Asc / Desc); sıralanmaz")));
    }
    let Some(items) = shop.children.iter().find(|child| child.name.eq_ignore_ascii_case(ITEMS_GROUP)) else {
        issues.push(fatal(shop.line, format!("'{}' grubunda 'Group Items' yok", shop.name)));
        return;
    };
    let rows: Vec<_> = items.numbered_lines().collect();
    if rows.len() >= SHOP_HOST_ITEM_MAX_NUM {
        issues.push(fatal(items.line, format!("{} eşya satırı (en fazla {})", rows.len(), SHOP_HOST_ITEM_MAX_NUM - 1)));
    }
    if rows.len() >= 10 {
        issues.push(issue(Severity::Info, FILE, items.line, "10 ya da daha çok satır: orijinal satırları metin sırasıyla dizer ('10', '2'den önce gelir)"));
    }
    for row in rows {
        let number = |position: usize| row.fields.get(position).and_then(|field| field.parse::<i64>().ok());
        let (Some(vnum), Some(count), Some(_price)) = (number(0), number(1), number(2)) else {
            issues.push(fatal(row.line, "satırda vnum, adet ve fiyat sütunları olmalı".into()));
            continue;
        };
        let exists = u32::try_from(vnum).is_ok_and(|vnum| data.references.items.contains(vnum));
        if data.references.has_items() && !exists {
            issues.push(fatal(row.line, format!("eşya {vnum} item_proto'da yok")));
        }
        if !(1..=MAXIMUM_COUNT).contains(&count) {
            issues.push(issue(Severity::Warning, FILE, row.line, format!("adet {count} 1..{MAXIMUM_COUNT} aralığında değil")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_check::test_support::{data_set, summarize};

    #[test]
    fn shop_rules() {
        let text = "Group ShopNPC\n{\n\t#--#\tNPC\tGroup\n\t1\t20001\tA\n\t2\t20001\tmissing\n\t3\t777\tB\n}\n\
                    Group A\n{\n\tVnum\t1\n\tName\tPotions\n\tCoinType\tGems\n\tGroup Items\n\t{\n\t\t#--#\tVnum\tCount\tPrice\n\t\t1\t27001\t5\t10\n\t\t2\t555\t1\t1\n\t\t3\t19\t0\t1\n\t\t4\t19\n\t}\n}\n\
                    Group B\n{\n\tVnum\t1\n\tName\tNo items\n}\n\
                    Group Unused\n{\n\tVnum\t9\n}\n";
        let data = data_set(&[(FILE, text)]);
        let found = summarize(&ShopCheck.check(&data));
        let lines: Vec<(Severity, &str)> = found.iter().map(|(severity, location, _)| (*severity, location.as_str())).collect();
        assert_eq!(
            lines,
            vec![
                (Severity::Error, "shop_table_ex.txt:5"),
                (Severity::Warning, "shop_table_ex.txt:6"),
                (Severity::Error, "shop_table_ex.txt:8"),
                (Severity::Error, "shop_table_ex.txt:17"),
                (Severity::Warning, "shop_table_ex.txt:18"),
                (Severity::Error, "shop_table_ex.txt:19"),
                (Severity::Warning, "shop_table_ex.txt:22"),
                (Severity::Error, "shop_table_ex.txt:22"),
                (Severity::Info, "shop_table_ex.txt:27"),
            ],
            "{found:#?}"
        );
    }
}
