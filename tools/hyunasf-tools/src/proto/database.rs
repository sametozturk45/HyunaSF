//! Proto files vs the `item_proto` / `mob_proto` database tables (`proto db-diff`), pure part.
//!
//! The tables are what the original db wrote with `MIRROR2DB` (`CClientManager::MirrorItemTableIntoDB` /
//! `MirrorMobTableIntoDB`, `db/src/ClientManagerBoot.cpp`): one row per loaded table entry, every value written as a
//! number, also into `SET` / `ENUM` columns (MySQL stores a number as a bit mask / 1-based index there). Selecting
//! `column + 0` gives that number back, so each column compares directly with the field the file loader produces.
//!
//! The columns compared are exactly the ones the mirror writes, plus `locale_name` (written only when the locale name
//! column is not `name`).

use std::collections::BTreeMap;

use hyunasf_protocol::generated::tables::{ItemTable, MobTable};
use serde::Serialize;

use crate::formats::latin1::decode_latin1;

/// A cell, as compared.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CellValue {
    Integer(i64),
    Float(f64),
    Text(Vec<u8>),
    Null,
}

impl CellValue {
    /// Floats are `float` columns (single precision): equal within a small tolerance.
    fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Float(left), Self::Float(right)) => (left - right).abs() <= 1e-4 * left.abs().max(1.0),
            _ => self == other,
        }
    }

    pub fn display(&self) -> String {
        match self {
            Self::Integer(value) => value.to_string(),
            Self::Float(value) => format!("{value}"),
            Self::Text(bytes) => decode_latin1(bytes),
            Self::Null => "NULL".into(),
        }
    }
}

/// How the database side of a column is selected and read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnKind {
    /// Read as a signed 64-bit integer (`SET` / `ENUM` columns through `+ 0`).
    Integer,
    Float,
    Text,
}

/// One compared column: the database column and the value the file gives for it.
pub struct ColumnSpec<T> {
    pub column: &'static str,
    pub kind: ColumnKind,
    pub read: fn(&T) -> CellValue,
}

impl<T> ColumnSpec<T> {
    /// The `SELECT` expression giving the column in the compared form.
    pub fn select_expression(&self) -> String {
        match self.kind {
            ColumnKind::Integer => format!("CAST(`{}` + 0 AS SIGNED)", self.column),
            ColumnKind::Float => format!("CAST(`{}` AS DOUBLE)", self.column),
            ColumnKind::Text => format!("CAST(`{}` AS BINARY)", self.column),
        }
    }
}

macro_rules! integer {
    ($column:literal, |$table:ident: $type:ty| $value:expr) => {
        ColumnSpec::<$type> { column: $column, kind: ColumnKind::Integer, read: |$table: &$type| CellValue::Integer(i64::from($value)) }
    };
}

macro_rules! text {
    ($column:literal, |$table:ident: $type:ty| $value:expr) => {
        ColumnSpec::<$type> { column: $column, kind: ColumnKind::Text, read: |$table: &$type| CellValue::Text($value.as_bytes().to_vec()) }
    };
}

/// Columns of `item_proto` written by `MirrorItemTableIntoDB`.
pub fn item_columns() -> Vec<ColumnSpec<ItemTable>> {
    vec![
        integer!("vnum", |item: ItemTable| item.vnum),
        integer!("type", |item: ItemTable| item.kind),
        integer!("subtype", |item: ItemTable| item.sub_type),
        text!("name", |item: ItemTable| item.name),
        text!("locale_name", |item: ItemTable| item.locale_name),
        integer!("gold", |item: ItemTable| item.gold),
        integer!("shop_buy_price", |item: ItemTable| item.shop_buy_price),
        integer!("weight", |item: ItemTable| item.weight),
        integer!("size", |item: ItemTable| item.size),
        integer!("flag", |item: ItemTable| item.flags),
        integer!("wearflag", |item: ItemTable| item.wear_flags),
        integer!("antiflag", |item: ItemTable| item.anti_flags),
        // `SET('PARA','CURSE','STUN','SLEEP','SLOW','POISON','TERROR')`
        ColumnSpec { column: "immuneflag", kind: ColumnKind::Integer, read: |item: &ItemTable| stored_in_set(item.immune_flag, 7) },
        integer!("refined_vnum", |item: ItemTable| item.refined_vnum),
        integer!("refine_set", |item: ItemTable| item.refine_set),
        integer!("magic_pct", |item: ItemTable| item.alter_to_magic_item_pct),
        integer!("socket_pct", |item: ItemTable| item.gain_socket_pct),
        integer!("addon_type", |item: ItemTable| item.addon_type),
        integer!("limittype0", |item: ItemTable| item.limits[0].kind),
        integer!("limitvalue0", |item: ItemTable| item.limits[0].value),
        integer!("limittype1", |item: ItemTable| item.limits[1].kind),
        integer!("limitvalue1", |item: ItemTable| item.limits[1].value),
        integer!("applytype0", |item: ItemTable| item.applies[0].kind),
        integer!("applyvalue0", |item: ItemTable| item.applies[0].value),
        integer!("applytype1", |item: ItemTable| item.applies[1].kind),
        integer!("applyvalue1", |item: ItemTable| item.applies[1].value),
        integer!("applytype2", |item: ItemTable| item.applies[2].kind),
        integer!("applyvalue2", |item: ItemTable| item.applies[2].value),
        integer!("value0", |item: ItemTable| item.values[0]),
        integer!("value1", |item: ItemTable| item.values[1]),
        integer!("value2", |item: ItemTable| item.values[2]),
        integer!("value3", |item: ItemTable| item.values[3]),
        integer!("value4", |item: ItemTable| item.values[4]),
        integer!("value5", |item: ItemTable| item.values[5]),
    ]
}

/// Columns of `mob_proto` written by `MirrorMobTableIntoDB`.
pub fn mob_columns() -> Vec<ColumnSpec<MobTable>> {
    vec![
        integer!("vnum", |mob: MobTable| mob.vnum),
        text!("name", |mob: MobTable| mob.name),
        text!("locale_name", |mob: MobTable| mob.locale_name),
        integer!("type", |mob: MobTable| mob.kind),
        integer!("rank", |mob: MobTable| mob.rank),
        integer!("battle_type", |mob: MobTable| mob.battle_type),
        integer!("level", |mob: MobTable| mob.level),
        // `ENUM('SMALL','MEDIUM','BIG')`, `SET` of 12 AI flags, 17 race flags, 7 immune flags (table definition).
        ColumnSpec { column: "size", kind: ColumnKind::Integer, read: |mob: &MobTable| stored_in_enumeration(mob.size, 3) },
        ColumnSpec { column: "ai_flag", kind: ColumnKind::Integer, read: |mob: &MobTable| stored_in_set(mob.ai_flag, 12) },
        ColumnSpec { column: "setRaceFlag", kind: ColumnKind::Integer, read: |mob: &MobTable| stored_in_set(mob.race_flag, 17) },
        ColumnSpec { column: "setImmuneFlag", kind: ColumnKind::Integer, read: |mob: &MobTable| stored_in_set(mob.immune_flag, 7) },
        integer!("on_click", |mob: MobTable| mob.on_click_type),
        integer!("empire", |mob: MobTable| mob.empire),
        integer!("drop_item", |mob: MobTable| mob.drop_item_vnum),
        integer!("resurrection_vnum", |mob: MobTable| mob.resurrection_vnum),
        text!("folder", |mob: MobTable| mob.folder),
        integer!("st", |mob: MobTable| mob.str),
        integer!("dx", |mob: MobTable| mob.dex),
        integer!("ht", |mob: MobTable| mob.con),
        integer!("iq", |mob: MobTable| mob.int),
        integer!("damage_min", |mob: MobTable| mob.damage_range[0]),
        integer!("damage_max", |mob: MobTable| mob.damage_range[1]),
        integer!("max_hp", |mob: MobTable| mob.max_hp),
        integer!("regen_cycle", |mob: MobTable| mob.regen_cycle),
        integer!("regen_percent", |mob: MobTable| mob.regen_percent),
        integer!("exp", |mob: MobTable| mob.exp),
        integer!("gold_min", |mob: MobTable| mob.gold_min),
        integer!("gold_max", |mob: MobTable| mob.gold_max),
        integer!("def", |mob: MobTable| mob.def),
        integer!("attack_speed", |mob: MobTable| mob.attack_speed),
        integer!("move_speed", |mob: MobTable| mob.moving_speed),
        integer!("aggressive_hp_pct", |mob: MobTable| mob.aggresive_hp_pct),
        integer!("aggressive_sight", |mob: MobTable| mob.aggressive_sight),
        integer!("attack_range", |mob: MobTable| mob.attack_range),
        integer!("polymorph_item", |mob: MobTable| mob.polymorph_item_vnum),
        integer!("enchant_curse", |mob: MobTable| mob.enchants[0]),
        integer!("enchant_slow", |mob: MobTable| mob.enchants[1]),
        integer!("enchant_poison", |mob: MobTable| mob.enchants[2]),
        integer!("enchant_stun", |mob: MobTable| mob.enchants[3]),
        integer!("enchant_critical", |mob: MobTable| mob.enchants[4]),
        integer!("enchant_penetrate", |mob: MobTable| mob.enchants[5]),
        integer!("resist_sword", |mob: MobTable| mob.resists[0]),
        integer!("resist_twohand", |mob: MobTable| mob.resists[1]),
        integer!("resist_dagger", |mob: MobTable| mob.resists[2]),
        integer!("resist_bell", |mob: MobTable| mob.resists[3]),
        integer!("resist_fan", |mob: MobTable| mob.resists[4]),
        integer!("resist_bow", |mob: MobTable| mob.resists[5]),
        integer!("resist_fire", |mob: MobTable| mob.resists[6]),
        integer!("resist_elect", |mob: MobTable| mob.resists[7]),
        integer!("resist_magic", |mob: MobTable| mob.resists[8]),
        integer!("resist_wind", |mob: MobTable| mob.resists[9]),
        integer!("resist_poison", |mob: MobTable| mob.resists[10]),
        ColumnSpec { column: "dam_multiply", kind: ColumnKind::Float, read: |mob: &MobTable| CellValue::Float(f64::from(mob.dam_multiply)) },
        integer!("summon", |mob: MobTable| mob.summon_vnum),
        integer!("drain_sp", |mob: MobTable| mob.drain_sp),
        integer!("skill_vnum0", |mob: MobTable| mob.skills[0].vnum),
        integer!("skill_level0", |mob: MobTable| mob.skills[0].level),
        integer!("skill_vnum1", |mob: MobTable| mob.skills[1].vnum),
        integer!("skill_level1", |mob: MobTable| mob.skills[1].level),
        integer!("skill_vnum2", |mob: MobTable| mob.skills[2].vnum),
        integer!("skill_level2", |mob: MobTable| mob.skills[2].level),
        integer!("skill_vnum3", |mob: MobTable| mob.skills[3].vnum),
        integer!("skill_level3", |mob: MobTable| mob.skills[3].level),
        integer!("skill_vnum4", |mob: MobTable| mob.skills[4].vnum),
        integer!("skill_level4", |mob: MobTable| mob.skills[4].level),
        integer!("sp_berserk", |mob: MobTable| mob.berserk_point),
        integer!("sp_stoneskin", |mob: MobTable| mob.stone_skin_point),
        integer!("sp_godspeed", |mob: MobTable| mob.god_speed_point),
        integer!("sp_deathblow", |mob: MobTable| mob.death_blow_point),
        integer!("sp_revive", |mob: MobTable| mob.revive_point),
    ]
}

/// What MySQL stores when a number is written into an `ENUM` column with `members` values: the 1-based index, or
/// `''` (read back as 0) when the number is out of range. The mirror wrote e.g. an unset mob size (255) this way.
fn stored_in_enumeration(value: impl Into<i64>, members: u32) -> CellValue {
    let value = value.into();
    CellValue::Integer(if (1..=i64::from(members)).contains(&value) { value } else { 0 })
}

/// What MySQL stores when a number is written into a `SET` column with `members` values: bits past the last
/// member are dropped (e.g. the mob AI flag `SPAWN_ANIMATION`, which the table's `SET` does not list).
fn stored_in_set(value: impl Into<i64>, members: u32) -> CellValue {
    CellValue::Integer(value.into() & ((1i64 << members) - 1))
}

/// Rows by vnum; each row holds the cells in column order.
pub type RecordsByVnum = BTreeMap<u32, Vec<CellValue>>;

/// The file side: every loaded entry through the column readers (the first column is the vnum).
pub fn file_records<T>(columns: &[ColumnSpec<T>], entries: &[T], vnum_of: fn(&T) -> u32) -> RecordsByVnum {
    entries.iter().map(|entry| (vnum_of(entry), columns.iter().map(|column| (column.read)(entry)).collect())).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CellDifference {
    pub column: &'static str,
    pub file: String,
    pub database: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RowDifference {
    pub vnum: u32,
    pub cells: Vec<CellDifference>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DatabaseDiff {
    pub file_rows: usize,
    pub database_rows: usize,
    /// In the file, not in the table.
    pub missing_in_database: Vec<u32>,
    /// In the table, not in the file.
    pub missing_in_file: Vec<u32>,
    pub changed: Vec<RowDifference>,
    /// Column -> number of rows where it differs (most frequent first in text output).
    pub changed_columns: BTreeMap<&'static str, usize>,
}

impl DatabaseDiff {
    pub fn is_empty(&self) -> bool {
        self.missing_in_database.is_empty() && self.missing_in_file.is_empty() && self.changed.is_empty()
    }
}

pub fn compare_records<T>(columns: &[ColumnSpec<T>], file: &RecordsByVnum, database: &RecordsByVnum) -> DatabaseDiff {
    let mut diff = DatabaseDiff { file_rows: file.len(), database_rows: database.len(), ..DatabaseDiff::default() };
    for (vnum, file_cells) in file {
        let Some(database_cells) = database.get(vnum) else {
            diff.missing_in_database.push(*vnum);
            continue;
        };
        let cells: Vec<CellDifference> = columns
            .iter()
            .zip(file_cells.iter().zip(database_cells))
            .filter(|(_, (file_cell, database_cell))| !file_cell.same_as(database_cell))
            .map(|(column, (file_cell, database_cell))| CellDifference { column: column.column, file: file_cell.display(), database: database_cell.display() })
            .collect();
        for cell in &cells {
            *diff.changed_columns.entry(cell.column).or_insert(0) += 1;
        }
        if !cells.is_empty() {
            diff.changed.push(RowDifference { vnum: *vnum, cells });
        }
    }
    diff.missing_in_file = database.keys().filter(|vnum| !file.contains_key(vnum)).copied().collect();
    diff
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyunasf_protocol::wire::FixedCString;

    fn mob(vnum: u32, level: u8, name: &str) -> MobTable {
        MobTable { vnum, level, name: FixedCString::from_bytes(name.as_bytes()), dam_multiply: 1.1, ..MobTable::default() }
    }

    #[test]
    fn select_expressions_normalise_columns() {
        let columns = mob_columns();
        let expression = |name: &str| columns.iter().find(|column| column.column == name).unwrap().select_expression();
        assert_eq!(expression("ai_flag"), "CAST(`ai_flag` + 0 AS SIGNED)");
        assert_eq!(expression("name"), "CAST(`name` AS BINARY)");
        assert_eq!(expression("dam_multiply"), "CAST(`dam_multiply` AS DOUBLE)");
        assert_eq!(columns[0].column, "vnum");
        assert_eq!(item_columns()[0].column, "vnum");
    }

    #[test]
    fn rows_and_cells_are_compared() {
        let columns = mob_columns();
        let file = file_records(&columns, &[mob(101, 1, "dog"), mob(102, 2, "wolf"), mob(103, 3, "bear")], |mob| mob.vnum);
        let mut database = file_records(&columns, &[mob(101, 1, "dog"), mob(102, 5, "wolf"), mob(104, 4, "boar")], |mob| mob.vnum);
        // A float column read back from a `float` column is only nearly equal.
        let dam_index = columns.iter().position(|column| column.column == "dam_multiply").unwrap();
        database.get_mut(&101).unwrap()[dam_index] = CellValue::Float(1.100000023841858);

        let diff = compare_records(&columns, &file, &database);
        assert_eq!(diff.missing_in_database, [103]);
        assert_eq!(diff.missing_in_file, [104]);
        assert_eq!(diff.changed.len(), 1);
        assert_eq!(diff.changed[0].vnum, 102);
        assert_eq!(diff.changed[0].cells, [CellDifference { column: "level", file: "2".into(), database: "5".into() }]);
        assert_eq!(diff.changed_columns["level"], 1);
        assert!(!diff.is_empty());
    }

    #[test]
    fn values_are_stored_like_mysql_would() {
        assert_eq!(stored_in_enumeration(255u8, 3), CellValue::Integer(0));
        assert_eq!(stored_in_enumeration(2u8, 3), CellValue::Integer(2));
        assert_eq!(stored_in_enumeration(0u8, 3), CellValue::Integer(0));
        assert_eq!(stored_in_set(0b1_0000_0000_0011u32, 12), CellValue::Integer(0b11));
    }

    #[test]
    fn null_differs_from_values() {
        assert!(!CellValue::Null.same_as(&CellValue::Integer(0)));
        assert_eq!(CellValue::Text(vec![0xb5]).display(), "\u{b5}");
    }
}
