//! The relations that live in the database: upgrade recipes (`refine_proto`), the bonuses an item can roll
//! (`item_attr`, `item_attr_rare`) and the NPC shops (`shop`, `shop_item`).
//!
//! The queries and the meaning of the columns follow the Rust db service
//! (`src/db/src/repository/boot.rs`: `load_refine_table`, `load_item_attr_table`, `load_item_rare_table`,
//! `load_shop_table`); the connection is the one `proto db-diff` uses ([`crate::proto::database_client`]), whose
//! password is never printed. A shop's price is not stored: `hyunasf_game_service::shop` charges the item's `gold`
//! column times the count.
//!
//! Not defined by the Rust server yet, and therefore shown as plain table values: what `prob` of `refine_proto` and
//! of the attribute tables means, and which attribute set an item uses. The set is taken from the item's wear flag by
//! name (`WEAR_BODY` -> column `body`), which is how the columns are named.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result};
use hyunasf_proto::tables::ITEM_WEAR_FLAG_NAMES;
use serde::Serialize;
use sqlx::Row;

use super::catalog::{ItemCatalog, ItemFacts};
use crate::context::DataPaths;
use crate::proto::database_client::DatabaseTarget;

/// Where the compose stack publishes the database on this machine.
pub const DEFAULT_DATABASE_HOST: &str = "127.0.0.1";
pub const DEFAULT_DATABASE_PORT: u16 = 3306;
/// The set columns of `item_attr`, as `load_item_attr_table` lists them.
const ATTRIBUTE_SET_COLUMNS: [&str; 10] = ["weapon", "body", "wrist", "foots", "neck", "head", "shield", "ear", "pendant", "glove"];
/// Materials a `refine_proto` row can hold (`vnum0..4`, `count0..4`).
const REFINE_MATERIAL_SLOTS: usize = 5;
/// Longest upgrade chain that is followed (guards against loops in the data).
const LONGEST_REFINE_CHAIN: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RefineMaterial {
    pub vnum: u32,
    pub count: u32,
}

/// One row of `refine_proto`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RefineRecipe {
    pub id: u32,
    /// Yang the upgrade costs.
    pub cost: i64,
    /// The table's `prob` value, as stored.
    pub raw_probability: i64,
    /// The materials up to the first empty slot (as `load_refine_table` reads them).
    pub materials: Vec<RefineMaterial>,
}

/// One row of an attribute table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AttributeRow {
    /// The apply name without the table's spelling differences (`MAX_HP`).
    pub apply: String,
    /// The table's `prob` value, as stored.
    pub raw_probability: i64,
    /// `lv1 ..= lv5`.
    pub values: [i64; 5],
    /// Highest level per set column (0: the set cannot roll this bonus).
    pub maximum_level_by_set: BTreeMap<String, u8>,
}

/// A bonus an item can roll: the row and the values up to the set's highest level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PossibleBonus {
    pub apply: String,
    pub raw_probability: i64,
    /// The values of level 1 up to the set's highest level.
    pub values: Vec<i64>,
    /// From `item_attr_rare` (the sixth / seventh bonus).
    pub rare: bool,
}

/// One item on sale at an NPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShopOffer {
    pub shop_vnum: u32,
    pub npc_vnum: u32,
    pub item_vnum: u32,
    pub count: u32,
}

/// One step of an upgrade chain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RefineStep {
    pub from_vnum: u32,
    pub to_vnum: u32,
    /// `None` when the item's refine set has no row in `refine_proto`.
    pub recipe: Option<RefineRecipe>,
}

/// Everything read from the database.
#[derive(Debug, Clone, Default)]
pub struct DatabaseTables {
    /// `user@host:port/database` the tables came from.
    pub source: String,
    refine_recipes: BTreeMap<u32, RefineRecipe>,
    refine_sets_by_material: BTreeMap<u32, BTreeSet<u32>>,
    attributes: Vec<AttributeRow>,
    rare_attributes: Vec<AttributeRow>,
    offers: Vec<ShopOffer>,
}

/// The set column an item rolls its bonuses from: the name of its first wear flag that is a set column.
pub fn attribute_set_of(item: &ItemFacts) -> Option<&'static str> {
    ITEM_WEAR_FLAG_NAMES.iter().enumerate().filter(|(bit, _)| item.wear_flags & (1 << bit) != 0).find_map(|(_, name)| {
        let column = name.strip_prefix("WEAR_")?.to_ascii_lowercase();
        ATTRIBUTE_SET_COLUMNS.into_iter().find(|known| *known == column)
    })
}

impl DatabaseTables {
    /// Builds the tables from rows (the loader and the tests use this).
    pub fn from_rows(source: String, recipes: Vec<RefineRecipe>, attributes: Vec<AttributeRow>, rare_attributes: Vec<AttributeRow>, offers: Vec<ShopOffer>) -> Self {
        let mut refine_sets_by_material: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
        for recipe in &recipes {
            for material in &recipe.materials {
                refine_sets_by_material.entry(material.vnum).or_default().insert(recipe.id);
            }
        }
        Self { source, refine_recipes: recipes.into_iter().map(|recipe| (recipe.id, recipe)).collect(), refine_sets_by_material, attributes, rare_attributes, offers }
    }

    /// Connects like `proto db-diff` and reads every table. Blocks; fails with a message that carries no secret.
    pub fn load(paths: &DataPaths) -> Result<Self> {
        let target = DatabaseTarget::from_config(&paths.database_config_file(), DEFAULT_DATABASE_HOST, DEFAULT_DATABASE_PORT)?;
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        runtime.block_on(Self::load_from(&target))
    }

    async fn load_from(target: &DatabaseTarget) -> Result<Self> {
        let mut connection = target.connect().await?;
        let integer = |row: &sqlx::mysql::MySqlRow, position: usize| -> Result<i64> { Ok(row.try_get::<Option<i64>, _>(position)?.unwrap_or(0)) };

        let material_columns: String = (0..REFINE_MATERIAL_SLOTS).map(|slot| format!(", CAST(vnum{slot} AS SIGNED), CAST(count{slot} AS SIGNED)")).collect();
        let sql = format!("SELECT CAST(id AS SIGNED), CAST(cost AS SIGNED), CAST(prob AS SIGNED){material_columns} FROM `{}`", target.table_name("refine_proto"));
        let rows = sqlx::query(&sql).fetch_all(&mut connection).await.context("refine_proto okunamadı")?;
        let mut recipes = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut materials = Vec::new();
            for slot in 0..REFINE_MATERIAL_SLOTS {
                let vnum = integer(row, 3 + slot * 2)? as u32;
                // The list ends at the first empty material.
                if vnum == 0 {
                    break;
                }
                materials.push(RefineMaterial { vnum, count: integer(row, 4 + slot * 2)?.max(0) as u32 });
            }
            recipes.push(RefineRecipe { id: integer(row, 0)? as u32, cost: integer(row, 1)?, raw_probability: integer(row, 2)?, materials });
        }

        let mut attribute_tables = Vec::new();
        for table in ["item_attr", "item_attr_rare"] {
            let set_columns: String = ATTRIBUTE_SET_COLUMNS.iter().map(|column| format!(", CAST(`{column}` AS SIGNED)")).collect();
            let sql = format!("SELECT CAST(apply AS CHAR), CAST(prob AS SIGNED), CAST(lv1 AS SIGNED), CAST(lv2 AS SIGNED), CAST(lv3 AS SIGNED), CAST(lv4 AS SIGNED), CAST(lv5 AS SIGNED){set_columns} FROM `{}` ORDER BY apply", target.table_name(table));
            let rows = sqlx::query(&sql).fetch_all(&mut connection).await.with_context(|| format!("{table} okunamadı"))?;
            let mut attributes = Vec::with_capacity(rows.len());
            for row in &rows {
                let apply = String::from_utf8_lossy(&row.try_get::<Option<Vec<u8>>, _>(0)?.unwrap_or_default()).into_owned();
                let mut values = [0i64; 5];
                for (level, value) in values.iter_mut().enumerate() {
                    *value = integer(row, 2 + level)?;
                }
                let mut maximum_level_by_set = BTreeMap::new();
                for (position, column) in ATTRIBUTE_SET_COLUMNS.iter().enumerate() {
                    maximum_level_by_set.insert((*column).to_string(), integer(row, 7 + position)?.clamp(0, 5) as u8);
                }
                attributes.push(AttributeRow { apply, raw_probability: integer(row, 1)?, values, maximum_level_by_set });
            }
            attribute_tables.push(attributes);
        }
        let rare_attributes = attribute_tables.pop().unwrap_or_default();
        let attributes = attribute_tables.pop().unwrap_or_default();

        let sql = "SELECT CAST(shop.vnum AS SIGNED), CAST(shop.npc_vnum AS SIGNED), CAST(shop_item.item_vnum AS SIGNED), CAST(shop_item.count AS SIGNED) \
                   FROM shop JOIN shop_item ON shop.vnum = shop_item.shop_vnum ORDER BY shop.vnum, shop_item.item_vnum";
        let rows = sqlx::query(sql).fetch_all(&mut connection).await.context("shop / shop_item okunamadı")?;
        let mut offers = Vec::with_capacity(rows.len());
        for row in &rows {
            offers.push(ShopOffer { shop_vnum: integer(row, 0)? as u32, npc_vnum: integer(row, 1)? as u32, item_vnum: integer(row, 2)? as u32, count: integer(row, 3)?.max(1) as u32 });
        }
        Ok(Self::from_rows(target.describe(), recipes, attributes, rare_attributes, offers))
    }

    pub fn refine_recipe(&self, refine_set: u32) -> Option<&RefineRecipe> {
        self.refine_recipes.get(&refine_set)
    }

    /// The whole upgrade chain `vnum` belongs to, from its first item to its last.
    pub fn refine_chain(&self, items: &ItemCatalog, vnum: u32) -> Vec<RefineStep> {
        // Walk back to the start of the chain, then forward.
        let mut first = items.canonical_vnum(vnum);
        let mut visited = BTreeSet::from([first]);
        while let Some(previous) = items.refine_predecessors(first).iter().min().copied().filter(|previous| visited.insert(*previous)) {
            first = previous;
            if visited.len() > LONGEST_REFINE_CHAIN {
                break;
            }
        }
        let mut steps = Vec::new();
        let mut current = first;
        let mut seen = BTreeSet::from([first]);
        while let Some(item) = items.get(current).filter(|item| item.refined_vnum != 0 && steps.len() < LONGEST_REFINE_CHAIN) {
            if !seen.insert(item.refined_vnum) || !items.contains(item.refined_vnum) {
                break;
            }
            steps.push(RefineStep { from_vnum: item.vnum, to_vnum: item.refined_vnum, recipe: self.refine_recipe(item.refine_set).cloned() });
            current = item.refined_vnum;
        }
        steps
    }

    /// The items whose upgrade needs `material_vnum`: (item, refine recipe).
    pub fn upgrades_using(&self, items: &ItemCatalog, material_vnum: u32) -> Vec<(u32, &RefineRecipe)> {
        let mut uses = Vec::new();
        for set in self.refine_sets_by_material.get(&material_vnum).into_iter().flatten() {
            let Some(recipe) = self.refine_recipes.get(set) else { continue };
            uses.extend(items.vnums_with_refine_set(*set).iter().filter(|vnum| items.get(**vnum).is_some_and(|item| item.refined_vnum != 0)).map(|vnum| (*vnum, recipe)));
        }
        uses.sort_by_key(|(vnum, _)| *vnum);
        uses
    }

    pub fn refine_material_vnums(&self) -> impl Iterator<Item = u32> + '_ {
        self.refine_sets_by_material.keys().copied()
    }

    /// The bonuses the set column `set` can roll, normal ones first.
    pub fn possible_bonuses(&self, set: &str) -> Vec<PossibleBonus> {
        let of_table = |rows: &[AttributeRow], rare: bool| -> Vec<PossibleBonus> {
            rows.iter()
                .filter_map(|row| {
                    let maximum_level = usize::from(*row.maximum_level_by_set.get(set)?);
                    (maximum_level > 0).then(|| PossibleBonus { apply: row.apply.clone(), raw_probability: row.raw_probability, values: row.values[..maximum_level.min(5)].to_vec(), rare })
                })
                .collect()
        };
        let mut bonuses = of_table(&self.attributes, false);
        bonuses.extend(of_table(&self.rare_attributes, true));
        bonuses
    }

    /// The NPC shops that sell `item_vnum`.
    pub fn shops_selling(&self, item_vnum: u32) -> Vec<&ShopOffer> {
        self.offers.iter().filter(|offer| offer.item_vnum == item_vnum).collect()
    }

    /// What the shops of `npc_vnum` sell.
    pub fn offers_of_npc(&self, npc_vnum: u32) -> Vec<&ShopOffer> {
        self.offers.iter().filter(|offer| offer.npc_vnum == npc_vnum).collect()
    }

    pub fn sold_item_vnums(&self) -> BTreeSet<u32> {
        self.offers.iter().map(|offer| offer.item_vnum).collect()
    }

    /// (refine recipes, attribute rows, rare attribute rows, shop offers).
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        (self.refine_recipes.len(), self.attributes.len(), self.rare_attributes.len(), self.offers.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_data::catalog::test_support::item;

    fn tables() -> DatabaseTables {
        let recipe = |id: u32, material: u32| RefineRecipe { id, cost: 1000 * i64::from(id), raw_probability: 90, materials: vec![RefineMaterial { vnum: material, count: 2 }] };
        let attribute = |apply: &str, weapon: u8, body: u8| AttributeRow { apply: apply.to_string(), raw_probability: 10, values: [1, 2, 3, 4, 5], maximum_level_by_set: BTreeMap::from([("weapon".to_string(), weapon), ("body".to_string(), body)]) };
        DatabaseTables::from_rows(
            "test".to_string(),
            vec![recipe(1, 30001), recipe(2, 30002)],
            vec![attribute("MAX_HP", 0, 5), attribute("CRITICAL_PCT", 3, 0)],
            vec![attribute("ATT_GRADE_BONUS", 5, 0)],
            vec![ShopOffer { shop_vnum: 1, npc_vnum: 9001, item_vnum: 10, count: 1 }],
        )
    }

    #[test]
    fn the_chain_is_walked_from_its_first_item_whatever_item_is_asked() {
        let items = ItemCatalog::from_tables(&[item(10, 0, "a", 11, 1), item(11, 0, "b", 12, 2), item(12, 0, "c", 0, 0)]);
        let tables = tables();
        for asked in [10, 11, 12] {
            let chain = tables.refine_chain(&items, asked);
            assert_eq!(chain.iter().map(|step| (step.from_vnum, step.to_vnum)).collect::<Vec<_>>(), [(10, 11), (11, 12)]);
            assert_eq!(chain[1].recipe.as_ref().map(|recipe| recipe.cost), Some(2000));
        }
        assert_eq!(tables.upgrades_using(&items, 30002).iter().map(|(vnum, _)| *vnum).collect::<Vec<_>>(), [11]);
        assert!(tables.upgrades_using(&items, 5).is_empty());
        // A loop in the data ends the chain instead of running forever.
        let looped = ItemCatalog::from_tables(&[item(10, 0, "a", 11, 1), item(11, 0, "b", 10, 1)]);
        assert!(tables.refine_chain(&looped, 10).len() <= 2);
    }

    #[test]
    fn bonuses_are_cut_at_the_highest_level_of_the_set() {
        let tables = tables();
        let weapon = tables.possible_bonuses("weapon");
        assert_eq!(weapon.len(), 2);
        assert_eq!((weapon[0].apply.as_str(), weapon[0].values.as_slice(), weapon[0].rare), ("CRITICAL_PCT", &[1, 2, 3][..], false));
        assert!(weapon[1].rare);
        assert_eq!(tables.possible_bonuses("body").len(), 1);
        assert!(tables.possible_bonuses("ear").is_empty());
        assert_eq!(tables.shops_selling(10).len(), 1);
        assert_eq!(tables.counts(), (2, 2, 1, 1));
    }

    #[test]
    fn the_attribute_set_is_named_by_the_wear_flag() {
        let facts = |wear_flags: u32| ItemFacts { vnum: 1, range_end: 1, item_type: 1, sub_type: 0, wear_flags, refined_vnum: 0, refine_set: 0 };
        assert_eq!(attribute_set_of(&facts(1 << 4)), Some("weapon"));
        assert_eq!(attribute_set_of(&facts(1)), Some("body"));
        assert_eq!(attribute_set_of(&facts(1 << 8)), None, "WEAR_UNIQUE has no set column");
        assert_eq!(attribute_set_of(&facts(0)), None);
    }
}
