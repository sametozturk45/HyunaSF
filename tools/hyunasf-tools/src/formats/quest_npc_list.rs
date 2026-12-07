//! Reader for `quest/questnpc.txt`: which NPC vnum the named quest object folders (`object/<name>/`) belong to.
//!
//! Counterpart of the loading loop in the original `CQuestManager::Initialize` (`game/src/questmanager.cpp`):
//! * each record is `<vnum> <name>`; the name is the rest of the line, trimmed;
//! * a record whose vnum cannot be read stops the whole file (`inf >> vnum` fails -> `break`);
//! * an empty name is an error (`npc name error`) and the record is skipped;
//! * a name that reads as a non-zero number is skipped (numeric folders are loaded per vnum, not through this file).

/// One loaded `<vnum> <name>` record.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct QuestNpcEntry {
    pub line: usize,
    pub vnum: u32,
    pub name: String,
}

/// A record the server reports or ignores.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct QuestNpcProblem {
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestNpcList {
    /// Records the server loads, in file order.
    pub entries: Vec<QuestNpcEntry>,
    /// Records the server rejects or skips.
    pub problems: Vec<QuestNpcProblem>,
}

impl QuestNpcList {
    pub fn parse(text: &str) -> Self {
        let mut list = Self::default();
        for (index, line) in text.lines().enumerate() {
            let line_number = index + 1;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (vnum_text, rest) = trimmed.split_once(char::is_whitespace).unwrap_or((trimmed, ""));
            let Ok(vnum) = vnum_text.parse::<u32>() else {
                list.problems.push(QuestNpcProblem {
                    line: line_number,
                    message: format!("vnum okunamadı ('{vnum_text}'); sunucu dosyanın geri kalanını okumaz"),
                });
                break;
            };
            let name = rest.trim();
            if name.is_empty() {
                list.problems.push(QuestNpcProblem { line: line_number, message: format!("{vnum} için isim yok (npc name error)") });
                continue;
            }
            if leading_number(name) != 0 {
                list.problems.push(QuestNpcProblem {
                    line: line_number,
                    message: format!("isim '{name}' sayı olarak okunduğu için sunucu bu kaydı atlar"),
                });
                continue;
            }
            list.entries.push(QuestNpcEntry { line: line_number, vnum, name: name.to_string() });
        }
        list
    }
}

/// The value C's `strtol`-like `str_to_number` gives: the leading decimal digits, 0 when there are none.
fn leading_number(text: &str) -> u64 {
    text.bytes()
        .take_while(u8::is_ascii_digit)
        .fold(0u64, |value, digit| value.saturating_mul(10).saturating_add(u64::from(digit - b'0')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_records_and_trims_names() {
        let list = QuestNpcList::parse("8001 mystery_box1\r\n\n20011   eulduji  \n");
        assert_eq!(
            list.entries,
            [
                QuestNpcEntry { line: 1, vnum: 8001, name: "mystery_box1".into() },
                QuestNpcEntry { line: 3, vnum: 20011, name: "eulduji".into() },
            ]
        );
        assert!(list.problems.is_empty());
    }

    #[test]
    fn bad_vnum_stops_reading() {
        let list = QuestNpcList::parse("1 a\nx b\n2 c\n");
        assert_eq!(list.entries.len(), 1);
        assert_eq!(list.problems[0].line, 2);
    }

    #[test]
    fn empty_and_numeric_names_are_skipped() {
        let list = QuestNpcList::parse("1\n2 20011\n3 ok\n");
        assert_eq!(list.entries.len(), 1);
        assert_eq!(list.entries[0].name, "ok");
        assert_eq!(list.problems.iter().map(|problem| problem.line).collect::<Vec<_>>(), [1, 2]);
    }
}
