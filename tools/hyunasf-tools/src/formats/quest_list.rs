//! Reader for `quest/quest_list`: the quest source files to compile, one path per line relative to the quest folder,
//! in compile order (`PreQC.LoadList` in `quest/pre_qc.py`). Blank lines and lines starting with `#` are skipped;
//! trailing white space is removed.

/// One entry of the list with its 1-based line number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestListEntry {
    pub line: usize,
    pub path: String,
}

/// Parses the list.
pub fn parse_quest_list(text: &str) -> Vec<QuestListEntry> {
    text.lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim_end()))
        .filter(|(_, path)| !path.is_empty() && !path.starts_with('#'))
        .map(|(line, path)| QuestListEntry { line, path: path.to_string() })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_and_comment_lines_are_skipped() {
        let entries = parse_quest_list("a.quest\r\n\n# old.quest\nsystems/b.quest  \n");
        assert_eq!(
            entries,
            vec![QuestListEntry { line: 1, path: "a.quest".into() }, QuestListEntry { line: 4, path: "systems/b.quest".into() }]
        );
    }
}
