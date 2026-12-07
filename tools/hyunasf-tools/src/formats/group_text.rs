//! The `Group <name> { key fields... }` text layout of the legacy data files, read as a tree with line numbers.
//!
//! The Rust server reads the flat variant of this layout with `hyunasf_game_service::text_blocks` (spawn groups,
//! monster drops). That reader drops group names, line numbers and nested groups, which the files without a Rust
//! implementation (`special_item_group.txt`, `shop_table_ex.txt`) need, so they share this reader instead.
//!
//! Rules, all visible in the data: a `Group <name>` line is followed by `{` ... `}`; groups nest; a line inside is a
//! key and whitespace separated fields; a quoted field keeps its spaces; `#` and `//` start comment lines.

/// One `key field field...` line of a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupLine {
    /// 1-based line number in the file.
    pub line: usize,
    /// The first field as written.
    pub key: String,
    /// The fields after the key.
    pub fields: Vec<String>,
}

impl GroupLine {
    /// Whether the key is a row number (`1`, `2`, ...).
    pub fn is_numbered(&self) -> bool {
        !self.key.is_empty() && self.key.bytes().all(|byte| byte.is_ascii_digit())
    }
}

/// One `Group <name> { ... }` block.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroupNode {
    /// 1-based line number of the `Group` line.
    pub line: usize,
    pub name: String,
    pub lines: Vec<GroupLine>,
    pub children: Vec<GroupNode>,
}

impl GroupNode {
    /// Fields of the first line whose key equals `key` (ASCII case insensitive).
    pub fn value_of(&self, key: &str) -> Option<&[String]> {
        self.lines.iter().find(|line| line.key.eq_ignore_ascii_case(key)).map(|line| line.fields.as_slice())
    }

    /// The first field of [`GroupNode::value_of`].
    pub fn first_value_of(&self, key: &str) -> Option<&str> {
        self.value_of(key).and_then(|fields| fields.first()).map(String::as_str)
    }

    /// The numbered lines in file order.
    pub fn numbered_lines(&self) -> impl Iterator<Item = &GroupLine> {
        self.lines.iter().filter(|line| line.is_numbered())
    }
}

/// Something in the file the reader could not place.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FormatProblem {
    /// 1-based line number.
    pub line: usize,
    pub message: String,
}

/// The top level groups of a file and what could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroupText {
    pub groups: Vec<GroupNode>,
    pub problems: Vec<FormatProblem>,
}

/// Splits a line into whitespace separated fields; a `"quoted field"` keeps its spaces (without the quotes).
pub fn split_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut characters = line.chars().peekable();
    while let Some(&character) = characters.peek() {
        if character.is_whitespace() {
            characters.next();
        } else if character == '"' {
            characters.next();
            fields.push(characters.by_ref().take_while(|character| *character != '"').collect());
        } else {
            let mut field = String::new();
            while let Some(&character) = characters.peek().filter(|character| !character.is_whitespace()) {
                field.push(character);
                characters.next();
            }
            fields.push(field);
        }
    }
    fields
}

/// Reads the groups of `text`.
pub fn parse_group_text(text: &str) -> GroupText {
    let mut result = GroupText::default();
    // Groups that are open, outermost first; the bool tells whether the `{` was seen.
    let mut open_groups: Vec<(GroupNode, bool)> = Vec::new();
    for (line_index, raw_line) in text.lines().enumerate() {
        let line_number = line_index + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        if line == "{" {
            match open_groups.last_mut() {
                Some((_, opened)) if !*opened => *opened = true,
                _ => result.problems.push(FormatProblem { line: line_number, message: "'{' bir Group satırını izlemiyor".into() }),
            }
            continue;
        }
        if line == "}" {
            match open_groups.pop() {
                Some((group, _)) => match open_groups.last_mut() {
                    Some((parent, _)) => parent.children.push(group),
                    None => result.groups.push(group),
                },
                None => result.problems.push(FormatProblem { line: line_number, message: "eşleşmeyen '}'".into() }),
            }
            continue;
        }
        let mut fields = split_fields(line);
        let key = fields.remove(0);
        let starts_group = key.eq_ignore_ascii_case("group") && open_groups.last().is_none_or(|(_, opened)| *opened);
        if starts_group {
            open_groups.push((GroupNode { line: line_number, name: fields.join(" "), ..GroupNode::default() }, false));
            continue;
        }
        match open_groups.last_mut() {
            Some((group, true)) => group.lines.push(GroupLine { line: line_number, key, fields }),
            _ => result.problems.push(FormatProblem { line: line_number, message: "satır bir grubun içinde değil".into() }),
        }
    }
    for (group, _) in open_groups {
        result.problems.push(FormatProblem { line: group.line, message: format!("'{}' grubu kapatılmamış", group.name) });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_split_and_quotes_keep_spaces() {
        assert_eq!(split_fields("\teffect\t\"d:\\ymir work\\buff.mse\"  7"), ["effect", "d:\\ymir work\\buff.mse", "7"]);
        assert_eq!(split_fields("  "), Vec::<String>::new());
    }

    #[test]
    fn groups_keep_names_lines_and_children() {
        let text = "Group ShopNPC\r\n{\r\n\t#--#\tNPC\r\n\t1\t9010\tA01\r\n}\r\n\r\nGroup A01\r\n{\r\n\tVnum\t5\r\n\tGroup Items\r\n\t{\r\n\t\t1\t27001\t50\t5\r\n\t}\r\n}\r\n";
        let parsed = parse_group_text(text);
        assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
        assert_eq!(parsed.groups.len(), 2);
        assert_eq!((parsed.groups[0].name.as_str(), parsed.groups[0].line), ("ShopNPC", 1));
        assert_eq!(parsed.groups[0].numbered_lines().next().unwrap().fields, ["9010", "A01"]);
        let shop = &parsed.groups[1];
        assert_eq!(shop.first_value_of("vnum"), Some("5"));
        assert_eq!(shop.children[0].name, "Items");
        assert_eq!(shop.children[0].lines[0], GroupLine { line: 12, key: "1".into(), fields: vec!["27001".into(), "50".into(), "5".into()] });
    }

    #[test]
    fn broken_structure_is_reported_not_fatal() {
        let parsed = parse_group_text("stray 1\n}\nGroup open\n{\n1 2 3\n");
        assert!(parsed.groups.is_empty());
        assert_eq!(parsed.problems.iter().map(|problem| problem.line).collect::<Vec<_>>(), [1, 2, 3]);
    }
}
