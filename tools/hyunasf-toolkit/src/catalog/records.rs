//! Items and mobs as the friendly pages show them: typed fields picked out of the proto text tables by column name,
//! plus every raw cell for the "technical details" section. Pure: built from tables already in memory.
//!
//! The tables are read at text level (`hyunasf_tools::formats::proto_text`), so a row the server's loader would reject
//! is still listed; validation is the job of the checks page.

use hyunasf_tools::formats::latin1::decode_latin1;
use hyunasf_tools::formats::proto_text::{ProtoTextRow, ProtoTextTable, VnumRange};
use hyunasf_tools::proto::browse::DisplayNames;

/// One labelled bonus of an item (`APPLY_ATT_SPEED`, 27).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemBonus {
    pub apply: String,
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemRecord {
    pub vnum: u32,
    /// Last vnum of the row's range (equal to `vnum` for a single item).
    pub vnum_end: u32,
    /// Display name, or the internal name when the name file has none.
    pub name: String,
    pub has_display_name: bool,
    /// The name in the server's own name file (the internal name when there is none).
    pub server_name: String,
    /// The names in every language, folded for searching (`fold_for_search`), one per line.
    pub search_names: String,
    /// `ITEM_WEAPON`.
    pub item_type: String,
    /// `WEAPON_SWORD`; empty or a number for types without named sub types.
    pub sub_type: String,
    /// Inventory height in cells.
    pub size: u32,
    pub anti_flags: Vec<String>,
    pub flags: Vec<String>,
    pub wear_flags: Vec<String>,
    /// Sale price to an NPC.
    pub gold: i64,
    /// Purchase price from an NPC.
    pub shop_buy_price: i64,
    /// Vnum this item becomes when refined (0: cannot be refined further).
    pub refined_vnum: u32,
    pub level_limit: Option<i64>,
    /// Other limits as (`REAL_TIME`, value).
    pub other_limits: Vec<(String, i64)>,
    pub bonuses: Vec<ItemBonus>,
    /// `VALUE0`..`VALUE5`.
    pub values: [i64; 6],
    pub socket_count: i64,
    /// Every cell as (column, text) for the technical details.
    pub raw_cells: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MobRecord {
    pub vnum: u32,
    pub name: String,
    pub has_display_name: bool,
    /// The name in the server's own name file (the internal name when there is none).
    pub server_name: String,
    /// The names in every language, folded for searching (`fold_for_search`), one per line.
    pub search_names: String,
    /// `PAWN` .. `KING`.
    pub rank: String,
    /// `MONSTER`, `NPC`, `STONE`, ...
    pub mob_type: String,
    pub battle_type: String,
    pub level: i64,
    pub ai_flags: Vec<String>,
    pub race_flags: Vec<String>,
    pub immune_flags: Vec<String>,
    /// Model folder name of the server data (`stray_dog`).
    pub folder: String,
    pub strength: i64,
    pub dexterity: i64,
    pub vitality: i64,
    pub intelligence: i64,
    pub damage_min: i64,
    pub damage_max: i64,
    pub max_hp: i64,
    pub gold_min: i64,
    pub gold_max: i64,
    pub experience: i64,
    pub defence: i64,
    pub attack_speed: i64,
    pub move_speed: i64,
    pub raw_cells: Vec<(String, String)>,
}

/// Reads cells of one row by column name.
struct RowReader<'table> {
    table: &'table ProtoTextTable,
    row: &'table ProtoTextRow,
}

impl RowReader<'_> {
    fn text(&self, column: &str) -> String {
        self.table.column_index(column).map(|index| decode_latin1(self.row.field(index)).trim().to_string()).unwrap_or_default()
    }

    fn number(&self, column: &str) -> i64 {
        self.text(column).parse().unwrap_or(0)
    }

    /// A flag cell (`A | B`, `A,B`): the names without `NONE`, `0` and empty parts.
    fn flags(&self, column: &str) -> Vec<String> {
        self.text(column).split(['|', ',']).map(str::trim).filter(|flag| !flag.is_empty() && *flag != "NONE" && *flag != "0").map(str::to_string).collect()
    }

    fn raw_cells(&self) -> Vec<(String, String)> {
        self.table
            .column_keys()
            .into_iter()
            .enumerate()
            .map(|(index, key)| (key, decode_latin1(self.row.field(index))))
            .filter(|(key, value)| !(key.starts_with("COLUMN_") && value.is_empty()))
            .collect()
    }
}

/// Display name of `vnum`, falling back to the internal name (which is Korean in the original files and reads as
/// mojibake, so the fallback is marked).
fn resolved_name(names: &DisplayNames, vnum: u32, internal_name: String) -> (String, bool) {
    match names.get(vnum).map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => (name.to_string(), true),
        None => (internal_name, false),
    }
}

/// One record per row with a readable vnum, in file order; a repeated vnum keeps its last row, as the server does.
pub fn build_item_records(table: &ProtoTextTable, names: &DisplayNames) -> Vec<ItemRecord> {
    let mut records: Vec<ItemRecord> = Vec::with_capacity(table.rows.len());
    let mut position_by_vnum = std::collections::HashMap::new();
    for row in &table.rows {
        let Some(range) = VnumRange::parse(row.field(0)) else { continue };
        let reader = RowReader { table, row };
        let (name, has_display_name) = resolved_name(names, range.start, decode_latin1(row.field(1)));
        let mut level_limit = None;
        let mut other_limits = Vec::new();
        for slot in 0..2 {
            let limit_type = reader.text(&format!("LIMIT_TYPE{slot}"));
            let value = reader.number(&format!("LIMIT_VALUE{slot}"));
            match limit_type.as_str() {
                "" | "LIMIT_NONE" | "0" => {}
                "LEVEL" => level_limit = Some(value),
                _ => other_limits.push((limit_type, value)),
            }
        }
        let bonuses = (0..3)
            .map(|slot| ItemBonus { apply: reader.text(&format!("ADDON_TYPE{slot}")), value: reader.number(&format!("ADDON_VALUE{slot}")) })
            .filter(|bonus| !bonus.apply.is_empty() && bonus.apply != "APPLY_NONE" && bonus.apply != "0")
            .collect();
        let record = ItemRecord {
            vnum: range.start,
            vnum_end: range.end,
            server_name: name.clone(),
            name,
            has_display_name,
            search_names: String::new(),
            item_type: reader.text("ITEM_TYPE"),
            sub_type: reader.text("SUB_TYPE"),
            size: reader.number("SIZE").clamp(1, 3) as u32,
            anti_flags: reader.flags("ANTI_FLAG"),
            flags: reader.flags("FLAG"),
            wear_flags: reader.flags("ITEM_WEAR"),
            gold: reader.number("GOLD"),
            shop_buy_price: reader.number("SHOP_BUY_PRICE"),
            refined_vnum: reader.number("REFINE").max(0) as u32,
            level_limit,
            other_limits,
            bonuses,
            values: std::array::from_fn(|slot| reader.number(&format!("VALUE{slot}"))),
            socket_count: reader.number("SOCKET"),
            raw_cells: reader.raw_cells(),
        };
        match position_by_vnum.get(&record.vnum) {
            Some(position) => records[*position] = record,
            None => {
                position_by_vnum.insert(record.vnum, records.len());
                records.push(record);
            }
        }
    }
    records
}

pub fn build_mob_records(table: &ProtoTextTable, names: &DisplayNames) -> Vec<MobRecord> {
    let mut records: Vec<MobRecord> = Vec::with_capacity(table.rows.len());
    let mut position_by_vnum = std::collections::HashMap::new();
    for row in &table.rows {
        let Some(range) = VnumRange::parse(row.field(0)) else { continue };
        let reader = RowReader { table, row };
        let (name, has_display_name) = resolved_name(names, range.start, decode_latin1(row.field(1)));
        let record = MobRecord {
            vnum: range.start,
            server_name: name.clone(),
            name,
            has_display_name,
            search_names: String::new(),
            rank: reader.text("RANK"),
            mob_type: reader.text("TYPE"),
            battle_type: reader.text("BATTLE_TYPE"),
            level: reader.number("LEVEL"),
            ai_flags: reader.flags("AI_FLAG"),
            race_flags: reader.flags("RACE_FLAG"),
            immune_flags: reader.flags("IMMUNE_FLAG"),
            folder: reader.text("FOLDER"),
            strength: reader.number("ST"),
            dexterity: reader.number("DX"),
            vitality: reader.number("HT"),
            intelligence: reader.number("IQ"),
            damage_min: reader.number("DAMAGE_MIN"),
            damage_max: reader.number("DAMAGE_MAX"),
            max_hp: reader.number("MAX_HP"),
            gold_min: reader.number("GOLD_MIN"),
            gold_max: reader.number("GOLD_MAX"),
            experience: reader.number("EXP"),
            defence: reader.number("DEF"),
            attack_speed: reader.number("ATTACK_SPEED"),
            move_speed: reader.number("MOVE_SPEED"),
            raw_cells: reader.raw_cells(),
        };
        match position_by_vnum.get(&record.vnum) {
            Some(position) => records[*position] = record,
            None => {
                position_by_vnum.insert(record.vnum, records.len());
                records.push(record);
            }
        }
    }
    records
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &[u8]) -> DisplayNames {
        DisplayNames::from_table(&ProtoTextTable::parse("names.txt", text))
    }

    #[test]
    fn item_fields_are_picked_by_column_name() {
        let table = ProtoTextTable::parse(
            "item_proto.txt",
            b"ITEM_VNUM~RANGE\tITEM_NAME(K)\tITEM_TYPE\tSUB_TYPE\tSIZE\tANTI_FLAG\tFLAG\tITEM_WEAR\tGOLD\tSHOP_BUY_PRICE\tREFINE\tLIMIT_TYPE0\tLIMIT_VALUE0\tLIMIT_TYPE1\tLIMIT_VALUE1\tADDON_TYPE0\tADDON_VALUE0\tADDON_TYPE1\tADDON_VALUE1\tVALUE3\tVALUE4\tSOCKET\r\n\
              16\tkal\tITEM_WEAPON\tWEAPON_SWORD\t2\tANTI_MUDANG | ANTI_WOLFMAN\tITEM_TUNABLE\tWEAR_WEAPON\t100\t200\t17\tLEVEL\t5\tREAL_TIME\t60\tAPPLY_ATT_SPEED\t27\tAPPLY_NONE\t0\t15\t19\t3\r\n\
              50~59\trange\tITEM_QUEST\t0\t1\tNONE\tNONE\tNONE\t0\t0\t0\tLIMIT_NONE\t0\tLIMIT_NONE\t0\tAPPLY_NONE\t0\tAPPLY_NONE\t0\t0\t0\t0\r\n\
              16\tkal2\tITEM_WEAPON\tWEAPON_SWORD\t2\tNONE\tNONE\tNONE\t1\t2\t0\tLIMIT_NONE\t0\tLIMIT_NONE\t0\tAPPLY_NONE\t0\tAPPLY_NONE\t0\t0\t0\t0\r\n\
              broken\tx\r\n",
        );
        let records = build_item_records(&table, &names(b"VNUM\tLOCALE_NAME\r\n16\tSword+6\r\n"));
        assert_eq!(records.len(), 2);
        // The repeated vnum keeps its last row.
        assert_eq!(records[0].gold, 1);
        assert_eq!(records[0].name, "Sword+6");
        assert_eq!(records[1].name, "range");
        assert!(!records[1].has_display_name);
        assert_eq!((records[1].vnum, records[1].vnum_end), (50, 59));

        let first_row = ProtoTextTable { header: table.header.clone(), rows: vec![table.rows[0].clone()] };
        let sword = &build_item_records(&first_row, &DisplayNames::default())[0];
        assert_eq!(sword.anti_flags, ["ANTI_MUDANG", "ANTI_WOLFMAN"]);
        assert_eq!(sword.flags, ["ITEM_TUNABLE"]);
        assert_eq!(sword.level_limit, Some(5));
        assert_eq!(sword.other_limits, [("REAL_TIME".to_string(), 60)]);
        assert_eq!(sword.bonuses, [ItemBonus { apply: "APPLY_ATT_SPEED".to_string(), value: 27 }]);
        assert_eq!((sword.values[3], sword.values[4], sword.socket_count, sword.refined_vnum), (15, 19, 3, 17));
        assert_eq!(sword.raw_cells[0], ("ITEM_VNUM~RANGE".to_string(), "16".to_string()));
    }

    #[test]
    fn mob_fields_are_picked_by_column_name() {
        let table = ProtoTextTable::parse(
            "mob_proto.txt",
            b"VNUM\tNAME\tRANK\tTYPE\tBATTLE_TYPE\tLEVEL\tAI_FLAG\tRACE_FLAG\tIMMUNE_FLAG\tFOLDER\tDAMAGE_MIN\tDAMAGE_MAX\tMAX_HP\tEXP\r\n101\tdog\tPAWN\tMONSTER\tMELEE\t1\tAGGR,NOMOVE\tANIMAL\t\tstray_dog\t20\t24\t126\t135\r\n",
        );
        let records = build_mob_records(&table, &names(b"VNUM\tLOCALE_NAME\r\n101\tWild Dog\r\n"));
        let dog = &records[0];
        assert_eq!((dog.vnum, dog.name.as_str(), dog.level, dog.max_hp), (101, "Wild Dog", 1, 126));
        assert_eq!(dog.ai_flags, ["AGGR", "NOMOVE"]);
        assert_eq!(dog.race_flags, ["ANIMAL"]);
        assert!(dog.immune_flags.is_empty());
        assert_eq!(dog.folder, "stray_dog");
    }
}
