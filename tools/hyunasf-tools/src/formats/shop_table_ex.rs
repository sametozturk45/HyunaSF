//! Reader for `shop_table_ex.txt` (shops with several tabs and their own prices).
//!
//! The Rust server does not read this file (its shops come from the `shop` / `shop_item` database tables, see
//! `hyunasf_game_service::shop`), so the structure is taken from the data and prices stay file values.
//!
//! ```text
//! Group ShopNPC
//! {
//!     <n>  <npc vnum>  <shop group name>
//! }
//! Group <shop group name>
//! {
//!     Vnum      <shop vnum>
//!     Name      <tab name>
//!     CoinType  <word>
//!     Group Items
//!     {
//!         <n>  <item vnum>  <count>  <price>
//!     }
//! }
//! ```

use serde::Serialize;

use super::group_text::{FormatProblem, parse_group_text};

/// Name of the group that binds NPCs to shop groups.
const NPC_GROUP_NAME: &str = "ShopNPC";
/// Name of the nested group holding a shop's items.
const ITEMS_GROUP_NAME: &str = "Items";

/// One row of a shop's `Items` group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtendedShopItem {
    pub index: u32,
    pub vnum: u32,
    pub count: u32,
    /// File value of the price column, in the shop's coin type. Not interpreted.
    pub raw_price: i64,
}

/// One shop group (a tab of an NPC's shop).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtendedShop {
    /// 1-based line number of the `Group` line.
    pub line: usize,
    pub group_name: String,
    pub vnum: Option<u32>,
    /// The `Name` line: the tab title.
    pub name: Option<String>,
    /// The `CoinType` word as written.
    pub coin_type: Option<String>,
    /// NPCs whose `ShopNPC` rows name this group.
    pub npc_vnums: Vec<u32>,
    pub items: Vec<ExtendedShopItem>,
}

/// The shops in file order and what could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtendedShopFile {
    pub shops: Vec<ExtendedShop>,
    pub problems: Vec<FormatProblem>,
}

/// Reads the file.
pub fn parse_shop_table_ex(text: &str) -> ExtendedShopFile {
    let parsed = parse_group_text(text);
    let mut file = ExtendedShopFile { shops: Vec::new(), problems: parsed.problems };
    // (npc vnum, shop group name) rows of the `ShopNPC` groups.
    let mut npc_bindings: Vec<(u32, &str)> = Vec::new();
    for group in parsed.groups.iter().filter(|group| group.name.eq_ignore_ascii_case(NPC_GROUP_NAME)) {
        for line in group.numbered_lines() {
            match (line.fields.first().and_then(|field| field.parse::<u32>().ok()), line.fields.get(1)) {
                (Some(npc_vnum), Some(group_name)) => npc_bindings.push((npc_vnum, group_name)),
                _ => file.problems.push(FormatProblem { line: line.line, message: "ShopNPC satırı okunamadı".into() }),
            }
        }
    }
    for group in parsed.groups.iter().filter(|group| !group.name.eq_ignore_ascii_case(NPC_GROUP_NAME)) {
        let mut items = Vec::new();
        for line in group.children.iter().filter(|child| child.name.eq_ignore_ascii_case(ITEMS_GROUP_NAME)).flat_map(|child| child.numbered_lines()) {
            let number = |position: usize| line.fields.get(position).and_then(|field| field.parse::<i64>().ok());
            let item = (|| Some(ExtendedShopItem { index: line.key.parse().ok()?, vnum: u32::try_from(number(0)?).ok()?, count: u32::try_from(number(1)?).ok()?, raw_price: number(2)? }))();
            match item {
                Some(item) => items.push(item),
                None => file.problems.push(FormatProblem { line: line.line, message: "eşya satırı okunamadı".into() }),
            }
        }
        file.shops.push(ExtendedShop {
            line: group.line,
            group_name: group.name.clone(),
            vnum: group.first_value_of("vnum").and_then(|field| field.parse().ok()),
            name: group.value_of("name").map(|fields| fields.join(" ")),
            coin_type: group.first_value_of("cointype").map(str::to_string),
            npc_vnums: npc_bindings.iter().filter(|(_, group_name)| group_name.eq_ignore_ascii_case(&group.name)).map(|(npc_vnum, _)| *npc_vnum).collect(),
            items,
        });
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shops_are_bound_to_their_npcs() {
        let text = "Group ShopNPC\r\n{\r\n\t#--#\tNPC\tGroup\r\n\t1\t9010\tA01\r\n\t2\t9011\tA01\r\n\t3\tbad\r\n}\r\n\r\nGroup A01\r\n{\r\n\tVnum\t90001\r\n\tName\tPotions\r\n\tCoinType\tGold\r\n\tGroup Items\r\n\t{\r\n\t\t#--#\tVnum\tCount\tPrice\r\n\t\t1\t27001\t50\t5\r\n\t\t2\t27002\t100\t1000000\r\n\t}\r\n}\r\n";
        let file = parse_shop_table_ex(text);
        assert_eq!(file.problems.len(), 1);
        assert_eq!(file.shops.len(), 1);
        let shop = &file.shops[0];
        assert_eq!((shop.group_name.as_str(), shop.vnum, shop.name.as_deref(), shop.coin_type.as_deref()), ("A01", Some(90001), Some("Potions"), Some("Gold")));
        assert_eq!(shop.npc_vnums, [9010, 9011]);
        assert_eq!(shop.items[1], ExtendedShopItem { index: 2, vnum: 27002, count: 100, raw_price: 1_000_000 });
    }
}
