//! `item_proto.txt` -> `ItemTable` (port of `Set_Proto_Item_Table` and `InitializeItemTable`).

use hyunasf_protocol::generated::constants::{LIMIT_REAL_TIME_START_FIRST_USE, LIMIT_TIMER_BASED_ON_WEAR};
use hyunasf_protocol::generated::tables::ItemTable;
use hyunasf_protocol::wire::FixedCString;

use crate::csv::{CsvTable, parse_c_integer};
use crate::error::ProtoError;
use crate::flags::{lookup_index, numeric_shortcut, parse_flag_list};
use crate::names::NameMap;
use crate::reader::ColumnReader;
use crate::tables::{
    ITEM_ANTI_FLAG_NAMES, ITEM_APPLY_TYPE_NAMES, ITEM_FLAG_NAMES, ITEM_IMMUNE_NAMES, ITEM_LIMIT_TYPE_NAMES, ITEM_SUB_TYPE_NAMES, ITEM_TYPE_NAMES,
    ITEM_WEAR_FLAG_NAMES,
};

pub const ITEM_PROTO_FILE_NAME: &str = "item_proto.txt";

/// Columns the loader consumes, in file order (the file may carry extra trailing columns).
const COLUMN_NAMES: [&str; 33] = [
    "ITEM_VNUM", "ITEM_NAME", "ITEM_TYPE", "SUB_TYPE", "SIZE", "ANTI_FLAG", "FLAG", "ITEM_WEAR", "IMMUNE", "GOLD", "SHOP_BUY_PRICE", "REFINE",
    "REFINESET", "MAGIC_PCT", "LIMIT_TYPE0", "LIMIT_VALUE0", "LIMIT_TYPE1", "LIMIT_VALUE1", "ADDON_TYPE0", "ADDON_VALUE0", "ADDON_TYPE1",
    "ADDON_VALUE1", "ADDON_TYPE2", "ADDON_VALUE2", "VALUE0", "VALUE1", "VALUE2", "VALUE3", "VALUE4", "VALUE5", "Specular", "SOCKET", "ATTU_ADDON",
];

// Column positions with a meaning of their own.
const TYPE_COLUMN: usize = 2;
const SUB_TYPE_COLUMN: usize = 3;
const LIMIT_COLUMNS: [(usize, usize); 2] = [(14, 15), (16, 17)];
const APPLY_COLUMNS: [(usize, usize); 3] = [(18, 19), (20, 21), (22, 23)];
const VALUE_COLUMNS_START: usize = 24;
const GAIN_SOCKET_COLUMN: usize = 31;
const ADDON_TYPE_COLUMN: usize = 32;

/// The sell price may never exceed what the shop would pay (`ENABLE_CHECK_SELL_PRICE`, price divided by 5).
const SELL_PRICE_DIVISOR: u32 = 5;

/// Languages with an optional per-language name file (`ikashop_search/<code>/item_names.txt`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemLanguage {
    English,
    Romanian,
    German,
    Turkish,
    Polish,
    Spanish,
    Hungarian,
    Portuguese,
    French,
    Italian,
    Danish,
    Czech,
}

impl ItemLanguage {
    pub const ALL: [ItemLanguage; 12] = [
        Self::English, Self::Romanian, Self::German, Self::Turkish, Self::Polish, Self::Spanish, Self::Hungarian, Self::Portuguese, Self::French,
        Self::Italian, Self::Danish, Self::Czech,
    ];

    /// Directory name of the language (`en`, `ro`, ...).
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Romanian => "ro",
            Self::German => "de",
            Self::Turkish => "tr",
            Self::Polish => "pl",
            Self::Spanish => "es",
            Self::Hungarian => "hu",
            Self::Portuguese => "pt",
            Self::French => "fr",
            Self::Italian => "it",
            Self::Danish => "dk",
            Self::Czech => "cz",
        }
    }

    fn field(self, item: &mut ItemTable) -> &mut FixedCString<25> {
        match self {
            Self::English => &mut item.locale_name_en,
            Self::Romanian => &mut item.locale_name_ro,
            Self::German => &mut item.locale_name_de,
            Self::Turkish => &mut item.locale_name_tr,
            Self::Polish => &mut item.locale_name_pl,
            Self::Spanish => &mut item.locale_name_es,
            Self::Hungarian => &mut item.locale_name_hu,
            Self::Portuguese => &mut item.locale_name_pt,
            Self::French => &mut item.locale_name_fr,
            Self::Italian => &mut item.locale_name_it,
            Self::Danish => &mut item.locale_name_dk,
            Self::Czech => &mut item.locale_name_cz,
        }
    }
}

/// Everything the loader needs: the proto file, the base name file and the optional language files.
pub struct ItemProtoSources<'a> {
    pub proto: &'a [u8],
    pub names: &'a [u8],
    pub language_names: &'a [(ItemLanguage, &'a [u8])],
}

/// Loaded item table, sorted by vnum, plus non-fatal findings in the data.
#[derive(Debug, Default)]
pub struct ItemProtoSet {
    pub items: Vec<ItemTable>,
    pub warnings: Vec<String>,
}

pub fn load_item_proto(sources: &ItemProtoSources) -> Result<ItemProtoSet, ProtoError> {
    let names = NameMap::parse("item_names.txt", sources.names);
    let language_maps: Vec<(ItemLanguage, NameMap)> = sources
        .language_names
        .iter()
        .map(|(language, bytes)| (*language, NameMap::parse(&format!("{}/item_names.txt", language.code()), bytes)))
        .collect();

    let table = CsvTable::parse(ITEM_PROTO_FILE_NAME, sources.proto, b'\t');
    let mut set = ItemProtoSet::default();
    for row in table.data_rows() {
        let mut item = parse_item_row(&table.source_name, row, &names, &mut set.warnings)?;
        for (language, map) in &language_maps {
            if let Some(name) = map.get(item.vnum) {
                *language.field(&mut item) = FixedCString::from_bytes(name);
            }
        }
        set.items.push(item);
    }
    set.items.sort_by_key(|item| item.vnum);
    Ok(set)
}

/// How a column's text is turned into a number.
#[derive(Clone, Copy)]
enum ColumnKind {
    Integer,
    Type,
    SubType,
    AntiFlags,
    Flags,
    WearFlags,
    Immune,
    LimitType,
    ApplyType,
}

fn column_kind(column: usize) -> ColumnKind {
    match column {
        2 => ColumnKind::Type,
        3 => ColumnKind::SubType,
        5 => ColumnKind::AntiFlags,
        6 => ColumnKind::Flags,
        7 => ColumnKind::WearFlags,
        8 => ColumnKind::Immune,
        14 | 16 => ColumnKind::LimitType,
        18 | 20 | 22 => ColumnKind::ApplyType,
        _ => ColumnKind::Integer,
    }
}

fn parse_item_row(source_name: &str, row: &crate::csv::CsvRow, names: &NameMap, warnings: &mut Vec<String>) -> Result<ItemTable, ProtoError> {
    let mut reader = ColumnReader::new(source_name, row);
    let mut values = [0i64; 33];
    let mut raw_vnum_text = String::new();
    let mut raw_name: &[u8] = &[];

    for (column, column_name) in COLUMN_NAMES.iter().enumerate() {
        let text = reader.text(column_name)?;
        let kind = column_kind(column);
        let (value, validated) = match kind {
            ColumnKind::Integer => (parse_c_integer(text.as_bytes()), false),
            ColumnKind::Type => (numeric_shortcut(&text).unwrap_or_else(|| lookup_index(ITEM_TYPE_NAMES, &text)), true),
            ColumnKind::SubType => (resolve_sub_type(values[TYPE_COLUMN], &text), true),
            ColumnKind::AntiFlags => (flag_value(ITEM_ANTI_FLAG_NAMES, &text, "|", &reader, column, column_name, warnings), false),
            ColumnKind::Flags => (flag_value(ITEM_FLAG_NAMES, &text, "|", &reader, column, column_name, warnings), false),
            ColumnKind::WearFlags => (flag_value(ITEM_WEAR_FLAG_NAMES, &text, "|", &reader, column, column_name, warnings), false),
            ColumnKind::Immune => (flag_value(ITEM_IMMUNE_NAMES, &text, "|", &reader, column, column_name, warnings), false),
            ColumnKind::LimitType => (numeric_shortcut(&text).unwrap_or_else(|| lookup_index(ITEM_LIMIT_TYPE_NAMES, text.trim())), true),
            ColumnKind::ApplyType => (numeric_shortcut(&text).unwrap_or_else(|| apply_type_value(text.trim())), true),
        };
        // The original aborted the whole db boot on an unresolvable type, sub type, limit or apply.
        if validated && value == -1 {
            return Err(reader.invalid(column, column_name, "name or number", &text));
        }
        values[column] = value;
        if column == 0 {
            raw_vnum_text = text;
        } else if column == 1 {
            raw_name = row.raw(source_name, 1, "ITEM_NAME")?;
        }
    }

    let (vnum, vnum_range) = parse_vnum(source_name, row.line, &raw_vnum_text, values[0])?;
    let name = FixedCString::from_bytes(raw_name);
    let locale_name = names.get(vnum).map_or(name, FixedCString::from_bytes);

    let mut item = ItemTable {
        vnum,
        vnum_range,
        name,
        locale_name,
        kind: values[TYPE_COLUMN] as u8,
        sub_type: values[SUB_TYPE_COLUMN] as u8,
        // Item icons are 1 to 3 slots tall.
        size: values[4].clamp(1, 3) as u8,
        anti_flags: values[5] as u32,
        flags: values[6] as u32,
        wear_flags: values[7] as u32,
        immune_flag: values[8] as u32,
        gold: values[9] as u32,
        shop_buy_price: values[10] as u32,
        refined_vnum: values[11] as u32,
        refine_set: values[12] as u16,
        alter_to_magic_item_pct: values[13] as u8,
        limit_real_time_first_use_index: -1,
        limit_timer_based_on_wear_index: -1,
        gain_socket_pct: values[GAIN_SOCKET_COLUMN] as u8,
        addon_type: values[ADDON_TYPE_COLUMN] as i16,
        weight: 0,
        ..ItemTable::default()
    };

    for (index, (type_column, value_column)) in LIMIT_COLUMNS.iter().enumerate() {
        item.limits[index].kind = values[*type_column] as u8;
        item.limits[index].value = values[*value_column] as i32;
        if u32::from(item.limits[index].kind) == LIMIT_REAL_TIME_START_FIRST_USE {
            item.limit_real_time_first_use_index = index as i8;
        }
        if u32::from(item.limits[index].kind) == LIMIT_TIMER_BASED_ON_WEAR {
            item.limit_timer_based_on_wear_index = index as i8;
        }
    }
    for (index, (type_column, value_column)) in APPLY_COLUMNS.iter().enumerate() {
        item.applies[index].kind = values[*type_column] as u8;
        item.applies[index].value = values[*value_column] as i32;
    }
    for (index, value) in item.values.iter_mut().enumerate() {
        *value = values[VALUE_COLUMNS_START + index] as i32;
    }

    // `ENABLE_CHECK_SELL_PRICE`: selling must never pay more than the shop price allows.
    let allowed_price = item.shop_buy_price / SELL_PRICE_DIVISOR;
    if allowed_price > item.gold {
        warnings.push(format!("{source_name}: line {}: item {vnum}: gold {} raised to {allowed_price} (sell price check)", row.line, item.gold));
        item.gold = allowed_price;
    }
    Ok(item)
}

/// An apply type name: the original list (`arApplyType`, value = position) and the types this project adds with
/// Owsap's numbers ([`hyunasf_protocol::apply_types`]); `-1` when it is neither.
pub fn apply_type_value(name: &str) -> i64 {
    match lookup_index(ITEM_APPLY_TYPE_NAMES, name) {
        -1 => hyunasf_protocol::apply_types::extension_by_name(name).map_or(-1, i64::from),
        value => value,
    }
}

fn flag_value(
    names: &[&str],
    text: &str,
    separator: &str,
    reader: &ColumnReader,
    column: usize,
    column_name: &str,
    warnings: &mut Vec<String>,
) -> i64 {
    let report = parse_flag_list(names, text, separator.chars().next().expect("separator is not empty"));
    if !report.unknown_tokens.is_empty() {
        warnings.push(format!(
            "{}: line {}, column {column} ({column_name}): unknown flag(s) {:?} ignored",
            reader.source_name(),
            reader.line(),
            report.unknown_tokens
        ));
    }
    report.value
}

/// `get_Item_SubType_Value`: sub type names depend on the item type.
fn resolve_sub_type(type_value: i64, text: &str) -> i64 {
    let text = text.trim();
    if let Some(number) = numeric_shortcut(text) {
        return number;
    }
    ITEM_SUB_TYPE_NAMES
        .iter()
        .find(|(candidate_type, _)| i64::from(*candidate_type) == type_value)
        .map_or(-1, |(_, names)| lookup_index(names, text))
}

/// `ITEM_VNUM` is a number or a range `start~end`.
fn parse_vnum(source_name: &str, line: usize, text: &str, plain_value: i64) -> Result<(u32, u32), ProtoError> {
    let Some((start_text, end_text)) = text.split_once('~') else { return Ok((plain_value as u32, 0)) };
    let start = parse_c_integer(start_text.as_bytes());
    let end = parse_c_integer(end_text.as_bytes());
    if start == 0 || (end != 0 && end < start) {
        return Err(ProtoError::InvalidVnum { source_name: source_name.to_string(), line, value: text.to_string() });
    }
    Ok((start as u32, (end - start) as u32))
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/proto/item_proto.rs"]
mod tests;
