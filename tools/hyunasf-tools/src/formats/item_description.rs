//! The client's item description table (`locale/<language>/itemdesc.txt`): the tooltip text of an item.
//!
//! The format was worked out from the files of all client languages. One item per line (`\r\n` or `\n`), tab
//! separated, in the language's code page (decoding is the caller's job, [`super::code_page`]):
//! ```text
//! vnum <TAB> name <TAB> description [<TAB> summary ...]
//! ```
//! * `name` repeats the item's name (it is not cut at 24 bytes like the name in `item_proto`, but it is not always the
//!   same text either).
//! * `description` is often empty (about a third of the rows: refine levels of equipment only carry the name).
//! * `summary` is an optional second tooltip paragraph ("Research", "Only usable by the guild leader."). A few rows
//!   have more columns after it; the non empty ones are kept as further lines of the summary.
//! * A handful of vnums appear twice; the later row is the one that fits the item (its name is the one `item_proto`
//!   has), so later rows replace earlier ones.
//! * Rows whose first field is not a number are rejected; blank lines are skipped. A row with only `vnum` and `name`
//!   is kept with an empty description.

use std::collections::HashMap;

/// The tooltip text of one item.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemDescription {
    /// The item's name as this file spells it.
    pub name: String,
    /// The main tooltip paragraph; may be empty.
    pub description: String,
    /// The second tooltip paragraph; empty for most items. Extra columns are joined with `\n`.
    pub summary: String,
}

#[derive(Debug, Clone, Default)]
pub struct ItemDescriptionTable {
    descriptions: HashMap<u32, ItemDescription>,
    /// Lines that are not a description row (1 based line numbers).
    pub rejected_lines: Vec<usize>,
    /// How many rows were replaced by a later row of the same vnum.
    pub replaced_row_count: usize,
}

impl ItemDescriptionTable {
    /// Parses the decoded text of a whole file.
    pub fn parse(text: &str) -> Self {
        let mut table = Self::default();
        for (line_index, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let mut fields = line.split('\t');
            let vnum = fields.next().and_then(|field| field.trim().parse::<u32>().ok());
            let (Some(vnum), Some(name)) = (vnum, fields.next()) else {
                table.rejected_lines.push(line_index + 1);
                continue;
            };
            let description = fields.next().unwrap_or("").trim().to_string();
            let summary = fields.map(str::trim).filter(|field| !field.is_empty()).collect::<Vec<_>>().join("\n");
            let replaced = table.descriptions.insert(vnum, ItemDescription { name: name.trim_end().to_string(), description, summary });
            table.replaced_row_count += usize::from(replaced.is_some());
        }
        table
    }

    pub fn get(&self, vnum: u32) -> Option<&ItemDescription> {
        self.descriptions.get(&vnum)
    }

    /// Every row of the table, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = (u32, &ItemDescription)> {
        self.descriptions.iter().map(|(vnum, description)| (*vnum, description))
    }

    /// Number of distinct vnums.
    pub fn len(&self) -> usize {
        self.descriptions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.descriptions.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn description(name: &str, description: &str, summary: &str) -> ItemDescription {
        ItemDescription { name: name.to_string(), description: description.to_string(), summary: summary.to_string() }
    }

    #[test]
    fn rows_with_and_without_description_and_summary_parse() {
        let text = "300\tZodyak Bıçak+0\t\r\n50300\tBeceri Kitabı\tMaster beceri seviyesini arttırır.\r\n50701\tŞeftali Çiçeği\tCilt kremi yapılırdı.\tAraştırma\r\n";
        let table = ItemDescriptionTable::parse(text);
        assert_eq!((table.len(), table.is_empty(), table.replaced_row_count), (3, false, 0));
        assert!(table.rejected_lines.is_empty());
        assert_eq!(table.get(300), Some(&description("Zodyak Bıçak+0", "", "")));
        assert_eq!(table.get(50300), Some(&description("Beceri Kitabı", "Master beceri seviyesini arttırır.", "")));
        assert_eq!(table.get(50701), Some(&description("Şeftali Çiçeği", "Cilt kremi yapılırdı.", "Araştırma")));
        assert_eq!(table.get(1), None);
        assert_eq!(table.iter().count(), 3);
    }

    #[test]
    fn extra_columns_extend_the_summary_and_empty_ones_are_dropped() {
        let table = ItemDescriptionTable::parse("79505\tCarta Okey\tUm baralho.\tPrimeira.\tSegunda.\n70428\tPoeira\tMaterial.\t\t\t\n50567\tKitap\tMetin.\t\t Sonraki.\n");
        assert_eq!(table.get(79505).unwrap().summary, "Primeira.\nSegunda.");
        assert_eq!(table.get(70428), Some(&description("Poeira", "Material.", "")));
        assert_eq!(table.get(50567).unwrap().summary, "Sonraki.");
    }

    #[test]
    fn later_rows_replace_earlier_ones() {
        let table = ItemDescriptionTable::parse("50340\tCharisma of an Expert\tOld.\n50340\tHP Passive\tNew.\tGuild leader only.\n");
        assert_eq!(table.len(), 1);
        assert_eq!(table.replaced_row_count, 1);
        assert_eq!(table.get(50340), Some(&description("HP Passive", "New.", "Guild leader only.")));
    }

    #[test]
    fn malformed_and_blank_lines() {
        let table = ItemDescriptionTable::parse("\n  \nVNUM\tNAME\tDESC\n42\n50512\tRegenboog met deze steen\n -7\tx\ty\n 19 \tSword+9 \t  Sharp. \n");
        assert_eq!(table.rejected_lines, [3, 4, 6]);
        // Two fields: a name without description.
        assert_eq!(table.get(50512), Some(&description("Regenboog met deze steen", "", "")));
        // The vnum and the texts are trimmed; a name keeps its leading spaces.
        assert_eq!(table.get(19), Some(&description("Sword+9", "Sharp.", "")));
        assert_eq!(ItemDescriptionTable::parse(" 1\t  Indented\t").get(1).unwrap().name, "  Indented");
        assert!(ItemDescriptionTable::parse("").is_empty());
    }
}
