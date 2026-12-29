//! Reader for `special_item_group.txt` (what chests and similar items hold).
//!
//! What a chest gives and how likely comes from the server's own reader (`hyunasf_game_service::treasure_chests`, used by
//! `game_data::chests`). This reader is for the whole file as written, with the groups that are no chests (`attr`,
//! `quest`, `special`) and the rows the server leaves out; nothing here says how the server rolls a group.
//!
//! ```text
//! Group <name>
//! {
//!     Vnum  <group vnum>
//!     Type  <word>              optional (`pct`, `attr`, `quest`, `special`, ...)
//!     <n>   <item vnum>  <count>  <value>  [<extra>]
//!     <n>   <word>       <count>  <value>             a named entry (`mob`, `exp`, `slow`, `drain_hp`, `poison`, ...)
//!     <n>   <number>     <value>                      two number rows of the `attr` groups
//!     <key> <fields...>                               anything else (`effect "<path>"`)
//! }
//! ```

use serde::Serialize;

use super::group_text::{FormatProblem, GroupNode, parse_group_text};

/// What the second field of a row names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpecialItemGroupTarget {
    /// A number followed by a count and a value: an item vnum.
    Item { vnum: u32 },
    /// A word instead of a vnum (`mob`, `exp`, ...).
    Named { name: String },
    /// A number in a row too short to be `vnum count value`.
    Number { value: i64 },
}

/// One numbered row of a group, in file order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpecialItemGroupRow {
    /// The row number as written.
    pub index: u32,
    pub target: SpecialItemGroupTarget,
    /// The field after the target of item and named rows (the item count; for named rows the file's number).
    pub count: Option<i64>,
    /// File value: the field after the count (the last field of two number rows). Not interpreted.
    pub raw_value: Option<i64>,
    /// File value: the optional fifth field. Not interpreted.
    pub raw_extra: Option<i64>,
    /// Every field after the row number, as written.
    pub fields: Vec<String>,
}

impl SpecialItemGroupRow {
    /// The item vnum of an item row.
    pub fn item_vnum(&self) -> Option<u32> {
        match self.target {
            SpecialItemGroupTarget::Item { vnum } => Some(vnum),
            _ => None,
        }
    }
}

/// A line of a group that is neither `Vnum`, `Type` nor a numbered row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpecialItemGroupExtra {
    pub key: String,
    pub fields: Vec<String>,
}

/// One `Group`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpecialItemGroup {
    /// 1-based line number of the `Group` line.
    pub line: usize,
    pub name: String,
    pub vnum: u32,
    /// The `Type` word in lower case; `None` when the group has no `Type` line.
    pub group_type: Option<String>,
    pub rows: Vec<SpecialItemGroupRow>,
    pub extras: Vec<SpecialItemGroupExtra>,
}

/// The groups of the file in file order (a vnum may repeat) and what could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SpecialItemGroupFile {
    pub groups: Vec<SpecialItemGroup>,
    pub problems: Vec<FormatProblem>,
}

fn parse_row(index: u32, fields: &[String]) -> SpecialItemGroupRow {
    let number = |position: usize| fields.get(position).and_then(|field| field.parse::<i64>().ok());
    let first = fields.first().map(String::as_str).unwrap_or_default();
    let (target, count, raw_value, raw_extra) = match first.parse::<u32>() {
        Ok(vnum) if fields.len() >= 3 => (SpecialItemGroupTarget::Item { vnum }, number(1), number(2), number(3)),
        _ => match first.parse::<i64>() {
            Ok(value) => (SpecialItemGroupTarget::Number { value }, None, number(1), None),
            Err(_) => (SpecialItemGroupTarget::Named { name: first.to_string() }, number(1), number(2), number(3)),
        },
    };
    SpecialItemGroupRow { index, target, count, raw_value, raw_extra, fields: fields.to_vec() }
}

fn parse_group(node: &GroupNode, problems: &mut Vec<FormatProblem>) -> Option<SpecialItemGroup> {
    let Some(vnum) = node.first_value_of("vnum").and_then(|field| field.parse::<u32>().ok()) else {
        problems.push(FormatProblem { line: node.line, message: format!("'{}' grubunun Vnum satırı yok ya da sayı değil", node.name) });
        return None;
    };
    let mut rows = Vec::new();
    let mut extras = Vec::new();
    for line in &node.lines {
        if line.is_numbered() {
            match line.key.parse::<u32>() {
                Ok(index) if !line.fields.is_empty() => rows.push(parse_row(index, &line.fields)),
                _ => problems.push(FormatProblem { line: line.line, message: "satır okunamadı".into() }),
            }
        } else if !line.key.eq_ignore_ascii_case("vnum") && !line.key.eq_ignore_ascii_case("type") {
            extras.push(SpecialItemGroupExtra { key: line.key.to_lowercase(), fields: line.fields.clone() });
        }
    }
    Some(SpecialItemGroup { line: node.line, name: node.name.clone(), vnum, group_type: node.first_value_of("type").map(str::to_lowercase), rows, extras })
}

/// Reads the file.
pub fn parse_special_item_groups(text: &str) -> SpecialItemGroupFile {
    let parsed = parse_group_text(text);
    let mut problems = parsed.problems;
    let groups = parsed.groups.iter().filter_map(|node| parse_group(node, &mut problems)).collect();
    SpecialItemGroupFile { groups, problems }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Group r\r\n{\r\n\tVnum\t50300\r\n\tType\tPCT\r\n\t1\t72001\t1\t30\r\n\t2\t132\t1\t46\t40\r\n\t3\tmob\t691\t100\r\n\t4\texp\t5000\t10\r\n}\r\nGroup r2\r\n{\r\n\tVnum\t100000\r\n\ttype\tATTR\r\n\t1\t66\t30\r\n\teffect\t\"d:\\ymir work\\buff_item5.mse\"\r\n}\r\nGroup broken\r\n{\r\n\t1\t5\t1\t1\r\n}\r\n";

    #[test]
    fn rows_keep_file_order_and_raw_values() {
        let file = parse_special_item_groups(SAMPLE);
        assert_eq!(file.groups.len(), 2);
        let chest = &file.groups[0];
        assert_eq!((chest.vnum, chest.group_type.as_deref(), chest.name.as_str(), chest.line), (50300, Some("pct"), "r", 1));
        assert_eq!(chest.rows[0].target, SpecialItemGroupTarget::Item { vnum: 72001 });
        assert_eq!((chest.rows[0].count, chest.rows[0].raw_value, chest.rows[0].raw_extra), (Some(1), Some(30), None));
        assert_eq!((chest.rows[1].item_vnum(), chest.rows[1].raw_extra), (Some(132), Some(40)));
        assert_eq!(chest.rows[2].target, SpecialItemGroupTarget::Named { name: "mob".into() });
        assert_eq!((chest.rows[2].count, chest.rows[2].raw_value), (Some(691), Some(100)));
        assert_eq!(chest.rows[3].item_vnum(), None);
    }

    #[test]
    fn short_number_rows_and_extra_lines_are_kept_neutrally() {
        let file = parse_special_item_groups(SAMPLE);
        let attributes = &file.groups[1];
        assert_eq!(attributes.group_type.as_deref(), Some("attr"));
        assert_eq!(attributes.rows[0].target, SpecialItemGroupTarget::Number { value: 66 });
        assert_eq!((attributes.rows[0].count, attributes.rows[0].raw_value), (None, Some(30)));
        assert_eq!(attributes.extras, [SpecialItemGroupExtra { key: "effect".into(), fields: vec!["d:\\ymir work\\buff_item5.mse".into()] }]);
    }

    #[test]
    fn a_group_without_vnum_is_a_problem() {
        let file = parse_special_item_groups(SAMPLE);
        assert_eq!(file.problems.len(), 1);
        assert_eq!(file.problems[0].line, 17);
    }
}
