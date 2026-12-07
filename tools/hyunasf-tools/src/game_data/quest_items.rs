//! Which quests give or ask for which items, found by reading the quest scripts with the server's own Lua lexer
//! (`hyunasf_lua::tokenize`). Only calls whose first argument is a literal are understood: a number, or a quoted
//! number (`pc.give_item2("00053", 1)`); calls with a variable argument are counted but not attributed.
//!
//! Also the folders that bind a quest to an item or a mob: `object/<vnum>/<event>/<quest>.<state>` (the quest tree
//! layout, see [`crate::quest::object_tree`]).

use std::collections::{BTreeMap, BTreeSet};

use hyunasf_lua::{Spanned, Token, tokenize};
use serde::Serialize;

use crate::quest::object_tree::SourceFile;

/// Functions that hand an item to the player (as called in the quest data).
const GIVING_FUNCTIONS: [&str; 2] = ["give_item", "give_item2"];
/// Functions that count or take an item of the player.
const ASKING_FUNCTIONS: [&str; 4] = ["count_item", "countitem", "remove_item", "removeitem"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestItemRole {
    /// The quest gives the item.
    Reward,
    /// The quest counts or takes the item.
    Required,
}

/// One quest that names an item.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct QuestItemReference {
    pub quest: String,
    pub role: QuestItemRole,
    /// The literal count of a reward (`None`: not given or not a literal).
    pub count: Option<u32>,
    /// The script the call is in, relative to `quest/object/`.
    pub script_path: String,
}

/// A quest bound to a vnum folder of the tree.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct QuestTrigger {
    pub quest: String,
    /// `kill`, `click`, `chat`, `use`, ...
    pub event: String,
}

#[derive(Debug, Clone, Default)]
pub struct QuestItemIndex {
    by_item: BTreeMap<u32, BTreeSet<QuestItemReference>>,
    /// Vnum folder -> the quests under it.
    triggers: BTreeMap<u32, BTreeSet<QuestTrigger>>,
    /// Calls whose item is not a literal.
    pub unattributed_calls: usize,
}

/// A literal vnum: a number token, or a string of digits.
fn literal_number(token: &Token) -> Option<u32> {
    match token {
        Token::Number(number) if *number >= 0.0 && number.fract() == 0.0 => Some(*number as u32),
        Token::Str(bytes) => std::str::from_utf8(bytes).ok()?.trim().parse().ok(),
        _ => None,
    }
}

/// The quest name of a script path (`20016/chat/upgrade.start.1.script` -> `upgrade`).
fn quest_of(relative_path: &str) -> Option<(&str, &str, &str)> {
    let mut parts = relative_path.split('/');
    let (folder, event, file) = (parts.next()?, parts.next()?, parts.next()?);
    Some((folder, event, file.split('.').next()?))
}

impl QuestItemIndex {
    pub fn build(object_files: &[SourceFile]) -> Self {
        let mut index = Self::default();
        for file in object_files {
            let Some((folder, event, quest)) = quest_of(&file.relative_path) else { continue };
            if let Ok(vnum) = folder.parse::<u32>() {
                index.triggers.entry(vnum).or_default().insert(QuestTrigger { quest: quest.to_string(), event: event.to_string() });
            }
            if file.relative_path.ends_with(".arg") {
                continue;
            }
            let Ok(tokens) = tokenize(&file.content, &file.relative_path) else { continue };
            index.scan(&tokens, quest, &file.relative_path);
        }
        index
    }

    fn scan(&mut self, tokens: &[Spanned], quest: &str, script_path: &str) {
        for (position, spanned) in tokens.iter().enumerate() {
            let Token::Name(name) = &spanned.token else { continue };
            let role = if GIVING_FUNCTIONS.contains(&name.as_str()) {
                QuestItemRole::Reward
            } else if ASKING_FUNCTIONS.contains(&name.as_str()) {
                QuestItemRole::Required
            } else {
                continue;
            };
            if !matches!(tokens.get(position + 1).map(|next| &next.token), Some(Token::LeftParen)) {
                continue;
            }
            let Some(vnum) = tokens.get(position + 2).and_then(|argument| literal_number(&argument.token)) else {
                self.unattributed_calls += 1;
                continue;
            };
            let count = match (tokens.get(position + 3).map(|token| &token.token), tokens.get(position + 4)) {
                (Some(Token::Comma), Some(argument)) if role == QuestItemRole::Reward => literal_number(&argument.token),
                _ => None,
            };
            self.by_item.entry(vnum).or_default().insert(QuestItemReference { quest: quest.to_string(), role, count, script_path: script_path.to_string() });
        }
    }

    /// The quests that give or ask for `item_vnum`, one entry per quest and role.
    pub fn of_item(&self, item_vnum: u32) -> Vec<&QuestItemReference> {
        let mut seen = BTreeSet::new();
        self.by_item.get(&item_vnum).into_iter().flatten().filter(|reference| seen.insert((reference.quest.as_str(), reference.role))).collect()
    }

    /// The quests bound to the folder of `vnum` (an item's `use` / `take`, a mob's `kill` / `click` / `chat`).
    pub fn triggers_of(&self, vnum: u32) -> Vec<&QuestTrigger> {
        self.triggers.get(&vnum).into_iter().flatten().collect()
    }

    pub fn item_vnums(&self) -> impl Iterator<Item = u32> + '_ {
        self.by_item.keys().copied()
    }

    pub fn trigger_vnums(&self) -> impl Iterator<Item = u32> + '_ {
        self.triggers.keys().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, content: &str) -> SourceFile {
        SourceFile { relative_path: path.to_string(), content: content.as_bytes().to_vec() }
    }

    #[test]
    fn literal_calls_are_attributed_to_their_quest() {
        let index = QuestItemIndex::build(&[
            file("20016/chat/upgrade.start.1.script", "pc . give_item2 ( \"00053\" , 2 ) pc . give_item2 ( 92 ) pc . give_item2 ( elem [ 1 ] , 1 )"),
            file("20016/chat/upgrade.start.1.when", "pc . count_item ( 30001 ) >= 5"),
            file("27001/use/potion.start", "pc . removeitem ( 27001 , 1 ) pc . give_item2 ( 92 )"),
            file("state/upgrade", "upgrade={[\"start\"]=0}"),
        ]);
        let reward = index.of_item(53);
        assert_eq!((reward.len(), reward[0].quest.as_str(), reward[0].role, reward[0].count), (1, "upgrade", QuestItemRole::Reward, Some(2)));
        assert_eq!(index.of_item(92).len(), 2);
        assert_eq!(index.of_item(30001)[0].role, QuestItemRole::Required);
        assert_eq!(index.of_item(27001)[0].role, QuestItemRole::Required);
        assert_eq!(index.unattributed_calls, 1);
        assert_eq!(index.triggers_of(27001)[0], &QuestTrigger { quest: "potion".to_string(), event: "use".to_string() });
        assert_eq!(index.triggers_of(20016).len(), 1);
    }
}
