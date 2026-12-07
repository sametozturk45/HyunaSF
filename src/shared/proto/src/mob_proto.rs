//! `mob_proto.txt` -> `MobTable` (port of `Set_Proto_Mob_Table` and `InitializeMobTable`).

use hyunasf_protocol::generated::tables::MobTable;
use hyunasf_protocol::wire::FixedCString;

use crate::csv::CsvTable;
use crate::error::ProtoError;
use crate::flags::{lookup_index, numeric_shortcut, parse_flag_list};
use crate::names::NameMap;
use crate::reader::ColumnReader;
use crate::tables::{MOB_AI_FLAG_NAMES, MOB_BATTLE_TYPE_NAMES, MOB_IMMUNE_FLAG_NAMES, MOB_RACE_FLAG_NAMES, MOB_RANK_NAMES, MOB_SIZE_NAMES, MOB_TYPE_NAMES};

pub const MOB_PROTO_FILE_NAME: &str = "mob_proto.txt";

/// `MOB_ENCHANTS_MAX_NUM` and `MOB_RESISTS_MAX_NUM`.
const ENCHANT_COLUMN_COUNT: usize = 6;
const RESIST_COLUMN_COUNT: usize = 11;
/// Skill slots of a mob (level + vnum column pairs).
const SKILL_SLOT_COUNT: usize = 5;

/// Loaded mob table, sorted by vnum, plus non-fatal findings in the data.
#[derive(Debug, Default)]
pub struct MobProtoSet {
    pub mobs: Vec<MobTable>,
    pub warnings: Vec<String>,
}

pub fn load_mob_proto(proto: &[u8], names: &[u8]) -> Result<MobProtoSet, ProtoError> {
    let names = NameMap::parse("mob_names.txt", names);
    let table = CsvTable::parse(MOB_PROTO_FILE_NAME, proto, b'\t');
    let mut set = MobProtoSet::default();
    for row in table.data_rows() {
        let mob = parse_mob_row(&table.source_name, row, &names, &mut set.warnings)?;
        set.mobs.push(mob);
    }
    set.mobs.sort_by_key(|mob| mob.vnum);
    Ok(set)
}

/// Mob enums resolve to `-1` for unknown names, which the original stored without complaint
/// (a `u8` of 255). That is kept; names that are present but unknown are reported. An empty
/// cell is a legitimate "unset" (the shipped file leaves every SIZE blank) and is not reported.
fn enum_value(names: &[&str], text: &str, kind: &'static str, reader: &ColumnReader, warnings: &mut Vec<String>) -> u8 {
    let value = numeric_shortcut(text).unwrap_or_else(|| lookup_index(names, text.trim()));
    if value == -1 && !text.trim().is_empty() {
        warnings.push(format!("{}: line {}: unknown mob {kind} `{text}`", reader.source_name(), reader.line()));
    }
    value as u8
}

fn flag_value(names: &[&str], text: &str, kind: &'static str, reader: &ColumnReader, warnings: &mut Vec<String>) -> u32 {
    // Mob flag lists are comma separated (item flag lists use `|`).
    let report = parse_flag_list(names, text, ',');
    if !report.unknown_tokens.is_empty() {
        warnings.push(format!("{}: line {}: unknown mob {kind} {:?} ignored", reader.source_name(), reader.line(), report.unknown_tokens));
    }
    report.value as u32
}

fn parse_mob_row(source_name: &str, row: &crate::csv::CsvRow, names: &NameMap, warnings: &mut Vec<String>) -> Result<MobTable, ProtoError> {
    let mut reader = ColumnReader::new(source_name, row);
    let mut mob = MobTable::default();

    mob.vnum = reader.integer("VNUM")? as u32;
    mob.name = FixedCString::from_bytes(reader.raw("NAME")?);
    mob.locale_name = names.get(mob.vnum).map_or(mob.name, FixedCString::from_bytes);

    let text = reader.text("RANK")?;
    mob.rank = enum_value(MOB_RANK_NAMES, &text, "rank", &reader, warnings);
    let text = reader.text("TYPE")?;
    mob.kind = enum_value(MOB_TYPE_NAMES, &text, "type", &reader, warnings);
    let text = reader.text("BATTLE_TYPE")?;
    mob.battle_type = enum_value(MOB_BATTLE_TYPE_NAMES, &text, "battle type", &reader, warnings);
    mob.level = reader.integer("LEVEL")? as u8;
    let text = reader.text("SIZE")?;
    mob.size = enum_value(MOB_SIZE_NAMES, &text, "size", &reader, warnings);
    let text = reader.text("AI_FLAG")?;
    mob.ai_flag = flag_value(MOB_AI_FLAG_NAMES, &text, "AI flag", &reader, warnings);
    // MOUNT_CAPACITY is present in the file but the original never copies it.
    reader.skip("MOUNT_CAPACITY")?;
    let text = reader.text("RACE_FLAG")?;
    mob.race_flag = flag_value(MOB_RACE_FLAG_NAMES, &text, "race flag", &reader, warnings);
    let text = reader.text("IMMUNE_FLAG")?;
    mob.immune_flag = flag_value(MOB_IMMUNE_FLAG_NAMES, &text, "immune flag", &reader, warnings);

    mob.empire = reader.integer("EMPIRE")? as u8;
    mob.folder = FixedCString::from_bytes(reader.raw("FOLDER")?);
    mob.on_click_type = reader.integer("ON_CLICK")? as u8;

    mob.str = reader.integer("ST")? as u8;
    mob.dex = reader.integer("DX")? as u8;
    mob.con = reader.integer("HT")? as u8;
    mob.int = reader.integer("IQ")? as u8;
    mob.damage_range[0] = reader.integer("DAMAGE_MIN")? as u32;
    mob.damage_range[1] = reader.integer("DAMAGE_MAX")? as u32;
    mob.max_hp = reader.integer("MAX_HP")? as u32;
    mob.regen_cycle = reader.integer("REGEN_CYCLE")? as u8;
    mob.regen_percent = reader.integer("REGEN_PERCENT")? as u8;
    mob.gold_min = reader.integer("GOLD_MIN")? as u32;
    mob.gold_max = reader.integer("GOLD_MAX")? as u32;
    mob.exp = reader.integer("EXP")? as u32;
    mob.def = reader.integer("DEF")? as u16;
    mob.attack_speed = reader.integer("ATTACK_SPEED")? as i16;
    mob.moving_speed = reader.integer("MOVE_SPEED")? as i16;
    mob.aggresive_hp_pct = reader.integer("AGGRESSIVE_HP_PCT")? as u8;
    mob.aggressive_sight = reader.integer("AGGRESSIVE_SIGHT")? as u16;
    mob.attack_range = reader.integer("ATTACK_RANGE")? as u16;

    mob.drop_item_vnum = reader.integer("DROP_ITEM_GROUP")? as u32;
    mob.resurrection_vnum = reader.integer("RESURRECTION_VNUM")? as u32;
    for index in 0..ENCHANT_COLUMN_COUNT {
        mob.enchants[index] = reader.integer("ENCHANT")? as i8;
    }
    for index in 0..RESIST_COLUMN_COUNT {
        mob.resists[index] = reader.integer("RESIST")? as i8;
    }
    mob.dam_multiply = reader.float("DAM_MULTIPLY")? as f32;
    mob.summon_vnum = reader.integer("SUMMON")? as u32;
    mob.drain_sp = reader.integer("DRAIN_SP")? as u32;
    // MOB_COLOR is present in the file but the original never copies it.
    reader.skip("MOB_COLOR")?;
    mob.polymorph_item_vnum = reader.integer("POLYMORPH_ITEM")? as u32;

    for slot in 0..SKILL_SLOT_COUNT {
        mob.skills[slot].level = reader.integer("SKILL_LEVEL")? as u8;
        mob.skills[slot].vnum = reader.integer("SKILL_VNUM")? as u32;
    }
    mob.berserk_point = reader.integer("SP_BERSERK")? as u8;
    mob.stone_skin_point = reader.integer("SP_STONESKIN")? as u8;
    mob.god_speed_point = reader.integer("SP_GODSPEED")? as u8;
    mob.death_blow_point = reader.integer("SP_DEATHBLOW")? as u8;
    mob.revive_point = reader.integer("SP_REVIVE")? as u8;
    Ok(mob)
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/proto/mob_proto.rs"]
mod tests;
