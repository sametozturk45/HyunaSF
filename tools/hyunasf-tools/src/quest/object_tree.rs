//! Model of the compiled quest tree `quest/object/`, built from already read files (no I/O here).
//!
//! Layout written by the original `qc` (`game/src/quest/qc.cc`) and read by `NPC::Set` / `NPC::LoadStateScript`
//! (`game/src/questnpc.cpp`):
//! ```text
//! state/<quest>                                   state table: quest={["start"]=0,["x"]=<crc>, helper=function ... end}
//! <npc>/<event>/<quest>.<state>                   script without arguments
//! <npc>/<event>/<quest>.<state>.<n>.<when|script|arg>   labelled script (chat menu entries and the like)
//! begin_condition/<quest>                         start condition (loaded by name, not through an NPC folder)
//! ```
//! `<npc>` is an NPC / item vnum or a name listed in `questnpc.txt` (`notarget` for events without a target).

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use hyunasf_lua::{Spanned, Token};

use super::lua_syntax::{name_of, token_is, tokenize_script};

/// Folder holding the state tables.
pub const STATE_DIRECTORY: &str = "state";
/// Folder holding start conditions.
pub const BEGIN_CONDITION_DIRECTORY: &str = "begin_condition";

/// One file of the tree, path relative to `object/` with `/` separators.
#[derive(Debug, Clone)]
pub struct SourceFile {
    pub relative_path: String,
    pub content: Vec<u8>,
}

/// Which piece of a labelled script a file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LabelledPartKind {
    /// Condition deciding whether the entry is offered.
    When,
    /// The code run when the entry is chosen.
    Script,
    /// The menu text (only the first line is read).
    Arg,
}

impl LabelledPartKind {
    fn from_name(name: &str) -> Option<Self> {
        match name {
            "when" => Some(Self::When),
            "script" => Some(Self::Script),
            "arg" => Some(Self::Arg),
            _ => None,
        }
    }
}

/// The file name part after `<quest>.<state>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ScriptPart {
    /// `<quest>.<state>`: the whole handler.
    Whole,
    /// `<quest>.<state>.<index>.<kind>`.
    Labelled { index: u32, kind: LabelledPartKind },
}

/// A script file `<npc>/<event>/<quest>.<state>...`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScriptFile {
    pub relative_path: String,
    pub npc: String,
    pub event: String,
    pub quest: String,
    pub state: String,
    pub part: ScriptPart,
}

/// A state table `state/<quest>`: state name -> number (`start` is 0, the others are crc32 values).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StateTable {
    pub relative_path: String,
    pub quest: String,
    pub states: BTreeMap<String, i64>,
    /// Names of the helper functions kept in the table (`get_rest_count = function ... end`).
    pub functions: Vec<String>,
}

/// A file the server would reject or misread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TreeProblem {
    pub relative_path: String,
    pub message: String,
}

/// The parsed tree.
#[derive(Debug, Clone, Default, Serialize)]
pub struct QuestTree {
    pub scripts: Vec<ScriptFile>,
    pub state_tables: BTreeMap<String, StateTable>,
    /// Quests with a start condition file.
    pub begin_conditions: BTreeSet<String>,
    pub problems: Vec<TreeProblem>,
}

impl QuestTree {
    /// Builds the model; files are sorted by path first so the result does not depend on directory order.
    pub fn build(files: &[SourceFile]) -> Self {
        let mut sorted: Vec<&SourceFile> = files.iter().collect();
        sorted.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
        let mut tree = Self::default();
        for file in sorted {
            tree.add_file(file);
        }
        tree
    }

    fn add_file(&mut self, file: &SourceFile) {
        let path = file.relative_path.as_str();
        let problem = |message: String| TreeProblem { relative_path: path.to_string(), message };
        let segments: Vec<&str> = path.split('/').collect();
        match segments.as_slice() {
            [STATE_DIRECTORY, quest] => match parse_state_table(quest, path, &file.content) {
                Ok(table) => {
                    self.state_tables.insert(table.quest.clone(), table);
                }
                Err(message) => self.problems.push(problem(message)),
            },
            [BEGIN_CONDITION_DIRECTORY, quest] => {
                self.begin_conditions.insert((*quest).to_string());
            }
            [npc, event, file_name] => match parse_script_file_name(file_name) {
                Ok((quest, state, part)) => self.scripts.push(ScriptFile {
                    relative_path: path.to_string(),
                    npc: (*npc).to_string(),
                    event: (*event).to_string(),
                    quest,
                    state,
                    part,
                }),
                Err(message) => self.problems.push(problem(message)),
            },
            _ => self.problems.push(problem("beklenmeyen konum (beklenen: <npc>/<olay>/<quest>.<state>... veya state/<quest>)".into())),
        }
    }

    /// Every quest named by a state table or a script.
    pub fn quest_names(&self) -> BTreeSet<&str> {
        self.state_tables.keys().map(String::as_str).chain(self.scripts.iter().map(|script| script.quest.as_str())).collect()
    }

    /// Every NPC folder holding scripts.
    pub fn npc_names(&self) -> BTreeSet<&str> {
        self.scripts.iter().map(|script| script.npc.as_str()).collect()
    }
}

/// Splits `<quest>.<state>[.<index>.<kind>]` the way `NPC::LoadStateScript` does.
pub fn parse_script_file_name(file_name: &str) -> Result<(String, String, ScriptPart), String> {
    let mut pieces = file_name.split('.');
    let quest = pieces.next().unwrap_or_default();
    let Some(state) = pieces.next() else {
        return Err(format!("'{file_name}': state adı yok (beklenen <quest>.<state>); sunucu bu dosyada çöker"));
    };
    if quest.is_empty() || state.is_empty() {
        return Err(format!("'{file_name}': quest veya state adı boş"));
    }
    let part = match (pieces.next(), pieces.next(), pieces.next()) {
        (None, _, _) => ScriptPart::Whole,
        (Some(_), None, _) => return Err(format!("'{file_name}': tür eksik (invalid QUEST STATE index)")),
        (Some(_), Some(_), Some(_)) => return Err(format!("'{file_name}': fazla nokta (invalid QUEST STATE name)")),
        (Some(index_text), Some(kind_name), None) => {
            let Ok(index) = index_text.parse::<u32>() else {
                return Err(format!("'{file_name}': sıra numarası '{index_text}' sayı değil"));
            };
            let Some(kind) = LabelledPartKind::from_name(kind_name) else {
                return Err(format!("'{file_name}': bilinmeyen tür '{kind_name}' (beklenen when, script, arg); sunucu yok sayar"));
            };
            ScriptPart::Labelled { index, kind }
        }
    };
    Ok((quest.to_string(), state.to_string(), part))
}

/// Reads `quest={["start"]=0,["name"]=-123, helper= function () ... end }`.
pub fn parse_state_table(quest: &str, relative_path: &str, content: &[u8]) -> Result<StateTable, String> {
    let tokens = tokenize_script(content, relative_path).map_err(|error| format!("state tablosu okunamadı: {error}"))?;
    let starts_correctly = tokens.len() >= 3 && token_is(&tokens, 1, &Token::Assign) && token_is(&tokens, 2, &Token::LeftBrace);
    let Some(table_name) = tokens.first().and_then(name_of).filter(|_| starts_correctly) else {
        return Err("state tablosu '<quest>={' ile başlamıyor".into());
    };
    if table_name != quest {
        return Err(format!("state tablosu '{table_name}' adını tanımlıyor, dosya adı '{quest}'"));
    }

    let mut table = StateTable { relative_path: relative_path.to_string(), quest: quest.to_string(), states: BTreeMap::new(), functions: Vec::new() };
    let mut depth = 0usize;
    let mut index = 2;
    while index < tokens.len() {
        match &tokens[index].token {
            // Block openers inside helper functions: `function`, `if`, `do` (also of `while` / `for`) close with `end`,
            // `repeat` closes with `until`. Table constructors nest with braces.
            Token::LeftBrace | Token::Function | Token::If | Token::Do | Token::Repeat => depth += 1,
            Token::RightBrace | Token::End | Token::Until => depth = depth.saturating_sub(1),
            _ if depth == 1 => {
                if let Some((name, value, consumed)) = read_state_entry(&tokens[index..]) {
                    table.states.insert(name, value);
                    index += consumed;
                    continue;
                }
                let is_helper = token_is(&tokens, index + 1, &Token::Assign) && token_is(&tokens, index + 2, &Token::Function);
                if let Some(name) = name_of(&tokens[index]).filter(|_| is_helper) {
                    table.functions.push(name.to_string());
                }
            }
            _ => {}
        }
        index += 1;
    }
    if !table.states.contains_key("start") {
        return Err("state tablosunda \"start\" yok".into());
    }
    Ok(table)
}

/// `["name"] = [-] number`; returns the entry and how many tokens it used.
fn read_state_entry(tokens: &[Spanned]) -> Option<(String, i64, usize)> {
    let [open, name, close, equals, rest @ ..] = tokens else { return None };
    let Token::Str(name) = &name.token else { return None };
    if !(open.token == Token::LeftBracket && close.token == Token::RightBracket && equals.token == Token::Assign) {
        return None;
    }
    let (sign, number, consumed) = match rest {
        [minus, number, ..] if minus.token == Token::Minus => (-1.0, &number.token, 6),
        [number, ..] => (1.0, &number.token, 5),
        [] => return None,
    };
    let Token::Number(magnitude) = number else { return None };
    let value = sign * magnitude;
    // State numbers are 32-bit crc values, so the conversion is exact.
    (value.fract() == 0.0).then(|| (String::from_utf8_lossy(name).into_owned(), value as i64, consumed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(path: &str, content: &str) -> SourceFile {
        SourceFile { relative_path: path.into(), content: content.as_bytes().to_vec() }
    }

    #[test]
    fn script_file_names() {
        assert_eq!(parse_script_file_name("christmas_tree.start").unwrap(), ("christmas_tree".into(), "start".into(), ScriptPart::Whole));
        assert_eq!(
            parse_script_file_name("guild_manage.start.0.when").unwrap(),
            ("guild_manage".into(), "start".into(), ScriptPart::Labelled { index: 0, kind: LabelledPartKind::When })
        );
        assert!(parse_script_file_name("noquest").is_err());
        assert!(parse_script_file_name("a.b.0").is_err());
        assert!(parse_script_file_name("a.b.x.when").is_err());
        assert!(parse_script_file_name("a.b.0.other").is_err());
        assert!(parse_script_file_name("a.b.0.when.extra").is_err());
    }

    #[test]
    fn state_table_with_helper_functions() {
        let content = r#"couple_ring={["start"]=0,["__COMPLETE__"]=668443392,["report"]=-1003522172,get_rest_count= function ()return 30 - pc . getqf ( "kill_count" )
end ,is_completed= function () if x then return { a = 1 } elseif y then for i = 1, 2 do end end return pc . getqf ( "kill_count" ) >= 30
end }"#;
        let table = parse_state_table("couple_ring", "state/couple_ring", content.as_bytes()).unwrap();
        assert_eq!(table.states.len(), 3);
        assert_eq!(table.states["report"], -1003522172);
        assert_eq!(table.functions, ["get_rest_count", "is_completed"]);
    }

    #[test]
    fn state_table_errors() {
        assert!(parse_state_table("a", "state/a", b"b={[\"start\"]=0}").is_err());
        assert!(parse_state_table("a", "state/a", b"a={[\"x\"]=1}").is_err());
        assert!(parse_state_table("a", "state/a", b"return 1").is_err());
    }

    #[test]
    fn tree_is_built_from_files() {
        let tree = QuestTree::build(&[
            source("state/oxevent_manager", r#"oxevent_manager={["start"]=0}"#),
            source("20011/chat/oxevent_manager.start.0.when", "return pc . is_gm ( )"),
            source("20011/chat/oxevent_manager.start.0.script", "say ( \"x\" )"),
            source("notarget/login/oxevent_manager.start", ""),
            source("stray_file", ""),
        ]);
        assert_eq!(tree.scripts.len(), 3);
        assert_eq!(tree.state_tables.len(), 1);
        assert_eq!(tree.problems.len(), 1);
        assert_eq!(tree.npc_names().into_iter().collect::<Vec<_>>(), ["20011", "notarget"]);
        assert_eq!(tree.quest_names().into_iter().collect::<Vec<_>>(), ["oxevent_manager"]);
    }
}
