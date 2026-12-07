//! Which functions quest scripts call, and whether the Rust server offers them yet (`quest-inspect natives`).
//!
//! Inputs (all already read):
//! * the scripts: compiled `object/**` files, `questlib.lua`, `libraries/*.lua`;
//! * `quest_functions`: every native the original server registers (`questlua_*.cpp`);
//! * the names the Rust server registers (`hyunasf_game_service::quest::api::written_function_names`).
//!
//! A call is a dotted name chain (`pc.getqf`, `say`) followed by `(`, a string or a table constructor; method calls
//! (`a:b()`) are ignored. Each called name gets a [`NativeCategory`]; natives are reported with their call count so the
//! server agent can write the most used missing ones first.
//!
//! Classification order: defined by a library script > provided by the Lua standard library (asked from the real
//! runtime, see [`super::lua_runtime`]) > listed in `quest_functions` > defined by a quest > unknown. Quest helpers
//! kept in state tables are called as `<quest>.<helper>`, so quest definitions count under both names.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use hyunasf_lua::{Spanned, Token};

use super::lua_syntax::{name_of, read_name_chain, token_is};

/// One call of a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallSite {
    pub name: String,
    pub line: u32,
}

/// What a script calls and what it defines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptSymbols {
    pub calls: Vec<CallSite>,
    /// Functions the script defines (`function a.b()`, `local function f`, `x = function`).
    pub definitions: Vec<String>,
    /// Plain renames `alias = target.name` (`setstate = q.setstate` in `questlib.lua`).
    pub aliases: Vec<(String, String)>,
}

/// Whether `token` continues an expression (so a name chain before it is not a complete value).
fn continues_expression(token: Option<&Spanned>) -> bool {
    token.is_some_and(|spanned| {
        matches!(
            spanned.token,
            Token::Str(_)
                | Token::LeftParen
                | Token::LeftBrace
                | Token::LeftBracket
                | Token::Colon
                | Token::Dot
                | Token::Concat
                | Token::Plus
                | Token::Minus
                | Token::Star
                | Token::Slash
                | Token::Percent
                | Token::Caret
                | Token::Equal
                | Token::NotEqual
                | Token::Less
                | Token::LessEqual
                | Token::Greater
                | Token::GreaterEqual
                | Token::And
                | Token::Or
        )
    })
}

/// Finds calls, function definitions and aliases in a token stream.
pub fn collect_symbols(tokens: &[Spanned]) -> ScriptSymbols {
    let mut symbols = ScriptSymbols::default();
    let mut index = 0;
    while index < tokens.len() {
        let previous = index.checked_sub(1).map(|previous_index| &tokens[previous_index].token);
        let continues_a_chain = matches!(previous, Some(Token::Dot | Token::Colon));
        let chain = if continues_a_chain { None } else { read_name_chain(tokens, index) };
        let Some((name, last)) = chain else {
            index += 1;
            continue;
        };
        let line = tokens[index].line;
        let next = tokens.get(last + 1).map(|spanned| &spanned.token);
        let is_assignment = next == Some(&Token::Assign);
        let is_definition_by_keyword = previous == Some(&Token::Function);
        let is_definition_by_assignment = is_assignment && token_is(tokens, last + 2, &Token::Function);
        let assigned_name = if is_assignment { tokens.get(last + 2).and_then(name_of) } else { None };

        if is_definition_by_keyword || is_definition_by_assignment {
            symbols.definitions.push(name);
        } else if assigned_name.is_some() {
            if let Some((target, target_last)) = read_name_chain(tokens, last + 2)
                && !continues_expression(tokens.get(target_last + 1))
            {
                symbols.aliases.push((name, target));
                index = target_last + 1;
                continue;
            }
        } else if matches!(next, Some(Token::LeftParen | Token::LeftBrace | Token::Str(_))) {
            symbols.calls.push(CallSite { name, line });
        }
        index = last + 1;
    }
    symbols
}

/// Where a script comes from; decides how its definitions count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptOrigin {
    /// A compiled quest file (`object/**`), belonging to the named quest.
    Quest(String),
    /// `questlib.lua` or `libraries/*.lua`: defines functions every quest can call.
    Library,
}

/// One analysed script.
#[derive(Debug, Clone)]
pub struct AnalysedScript {
    /// Path shown in reports (relative to the quest folder).
    pub display_path: String,
    pub origin: ScriptOrigin,
    pub symbols: ScriptSymbols,
}

/// How a called name is provided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeCategory {
    /// Listed in `quest_functions`: the server has to provide it.
    Native,
    /// Defined in `questlib.lua` / `libraries/` (plain Lua, comes with the data).
    Library,
    /// Defined by a quest itself (state table helper `<quest>.<helper>`, local function).
    QuestLocal,
    /// Provided by the Lua standard library of the Rust server.
    Standard,
    /// None of the above: missing from `quest_functions`, a typo, or provided some other way.
    Unknown,
}

impl NativeCategory {
    pub const NAMES: [&'static str; 5] = ["native", "library", "quest_local", "standard", "unknown"];

    pub fn name(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::Library => "library",
            Self::QuestLocal => "quest_local",
            Self::Standard => "standard",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Native, Self::Library, Self::QuestLocal, Self::Standard, Self::Unknown].into_iter().find(|category| category.name() == name)
    }
}

/// What the Rust server offers.
#[derive(Debug, Clone, Default)]
pub struct ServerFunctions {
    /// Names the server registers (`say`, `pc.getqf`).
    pub written: BTreeSet<String>,
}

/// One row of the report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NativeUsage {
    pub name: String,
    pub category: NativeCategory,
    /// Whether the Rust server registers the name (`None` for library / quest / standard names).
    pub written: Option<bool>,
    pub calls: usize,
    /// Distinct script files calling it.
    pub files: usize,
    /// Distinct quests calling it (library calls not counted).
    pub quests: usize,
    /// First call site (`path:line`), for a quick look.
    pub example: Option<String>,
}

/// Totals over the natives listed in `quest_functions`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NativeTotals {
    /// Names in `quest_functions`.
    pub quest_functions: usize,
    /// Of those, the ones the server has to provide (category native).
    pub listed: usize,
    pub used: usize,
    pub written: usize,
    pub used_and_missing: usize,
    pub missing_calls: usize,
}

/// Full usage of every name (filtering is done by the caller).
#[derive(Debug, Clone, Default, Serialize)]
pub struct NativeUsageTable {
    pub rows: Vec<NativeUsage>,
    pub totals: NativeTotals,
}

#[derive(Default)]
struct UsageAccumulator {
    calls: usize,
    files: BTreeSet<String>,
    quests: BTreeSet<String>,
    example: Option<String>,
}

/// Counts every call and classifies every name. Rows are sorted by call count (descending), then name. Natives of
/// `quest_functions` that are never called are included with zero calls. Calls through a library alias of a native
/// (`setstate` -> `q.setstate`) count for the native.
pub fn build_native_usage(
    scripts: &[AnalysedScript],
    listed_natives: &BTreeSet<String>,
    server: &ServerFunctions,
    is_standard_library: &dyn Fn(&str) -> bool,
) -> NativeUsageTable {
    let mut library_definitions = BTreeSet::new();
    let mut quest_definitions = BTreeSet::new();
    let mut native_aliases: BTreeMap<&str, &str> = BTreeMap::new();
    for script in scripts {
        match &script.origin {
            ScriptOrigin::Library => {
                library_definitions.extend(script.symbols.definitions.iter().cloned());
                for (alias, target) in &script.symbols.aliases {
                    // The library provides the alias either way; only aliases of natives are folded into the native.
                    library_definitions.insert(alias.clone());
                    if listed_natives.contains(target) {
                        native_aliases.insert(alias, target);
                    }
                }
            }
            ScriptOrigin::Quest(quest) => {
                for definition in &script.symbols.definitions {
                    quest_definitions.insert(definition.clone());
                    quest_definitions.insert(format!("{quest}.{definition}"));
                }
            }
        }
    }

    let mut usage: BTreeMap<String, UsageAccumulator> = BTreeMap::new();
    for script in scripts {
        for call in &script.symbols.calls {
            let resolved_name = native_aliases.get(call.name.as_str()).copied().unwrap_or(&call.name);
            let entry = usage.entry(resolved_name.to_string()).or_default();
            entry.calls += 1;
            entry.files.insert(script.display_path.clone());
            if let ScriptOrigin::Quest(quest) = &script.origin {
                entry.quests.insert(quest.clone());
            }
            entry.example.get_or_insert_with(|| format!("{}:{}", script.display_path, call.line));
        }
    }
    for native in listed_natives {
        if !native_aliases.contains_key(native.as_str()) {
            usage.entry(native.clone()).or_default();
        }
    }

    let classify = |name: &str| {
        if library_definitions.contains(name) {
            NativeCategory::Library
        } else if is_standard_library(name) {
            NativeCategory::Standard
        } else if listed_natives.contains(name) {
            NativeCategory::Native
        } else if quest_definitions.contains(name) {
            NativeCategory::QuestLocal
        } else {
            NativeCategory::Unknown
        }
    };

    let mut rows: Vec<NativeUsage> = usage
        .into_iter()
        .map(|(name, accumulator)| {
            let category = classify(&name);
            let written = match category {
                NativeCategory::Native | NativeCategory::Unknown => Some(server.written.contains(&name)),
                _ => None,
            };
            NativeUsage {
                category,
                written,
                calls: accumulator.calls,
                files: accumulator.files.len(),
                quests: accumulator.quests.len(),
                example: accumulator.example,
                name,
            }
        })
        .collect();
    rows.sort_by(|left, right| right.calls.cmp(&left.calls).then_with(|| left.name.cmp(&right.name)));

    let natives: Vec<&NativeUsage> = rows.iter().filter(|row| row.category == NativeCategory::Native).collect();
    let missing_used: Vec<&&NativeUsage> = natives.iter().filter(|row| row.calls > 0 && row.written == Some(false)).collect();
    let totals = NativeTotals {
        quest_functions: listed_natives.len(),
        listed: natives.len(),
        used: natives.iter().filter(|row| row.calls > 0).count(),
        written: natives.iter().filter(|row| row.written == Some(true)).count(),
        used_and_missing: missing_used.len(),
        missing_calls: missing_used.iter().map(|row| row.calls).sum(),
    };
    NativeUsageTable { rows, totals }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quest::lua_syntax::tokenize_script;

    fn symbols(source: &str) -> ScriptSymbols {
        collect_symbols(&tokenize_script(source.as_bytes(), "test").unwrap())
    }

    fn call_names(source: &str) -> Vec<String> {
        symbols(source).calls.into_iter().map(|call| call.name).collect()
    }

    #[test]
    fn finds_dotted_calls() {
        assert_eq!(
            call_names("say ( string . format ( gameforge . a . b , pc . getqf ( \"x\" ) ) )"),
            ["say", "string.format", "pc.getqf"]
        );
    }

    #[test]
    fn string_and_table_calls_count() {
        assert_eq!(call_names("say_title \"hello\" f { 1 }"), ["say_title", "f"]);
    }

    #[test]
    fn method_calls_and_values_are_ignored() {
        assert_eq!(call_names("obj:method() local x = pc.getqf y = a.b.c"), Vec::<String>::new());
    }

    #[test]
    fn definitions_are_collected() {
        let found = symbols("function a.b() end local function c() end d = function() end e.f = function() end helper= function () end");
        assert_eq!(found.definitions, ["a.b", "c", "d", "e.f", "helper"]);
        assert!(found.calls.is_empty());
    }

    #[test]
    fn aliases_are_collected() {
        let found = symbols("setstate = q.setstate\nx = a.b + 1 y = c.d(1) z = e .. f w = g");
        assert_eq!(found.aliases, [("setstate".to_string(), "q.setstate".to_string()), ("w".to_string(), "g".to_string())]);
        assert_eq!(found.calls.iter().map(|call| call.name.as_str()).collect::<Vec<_>>(), ["c.d"]);
    }

    #[test]
    fn call_lines_are_kept() {
        let found = symbols("\n\nnpc.lock()");
        assert_eq!(found.calls, [CallSite { name: "npc.lock".into(), line: 3 }]);
    }

    fn script(path: &str, origin: ScriptOrigin, source: &str) -> AnalysedScript {
        AnalysedScript { display_path: path.into(), origin, symbols: symbols(source) }
    }

    #[test]
    fn usage_is_classified_counted_and_sorted() {
        let scripts = [
            script("object/1/chat/q1.start.0.script", ScriptOrigin::Quest("q1".into()), "pc.getqf() pc.getqf() say() helper() strange.call() string.format()"),
            script("object/2/kill/q2.start", ScriptOrigin::Quest("q2".into()), "pc.getqf() libfn()"),
            script("object/state/q1", ScriptOrigin::Quest("q1".into()), "q1={[\"start\"]=0, helper = function() end}"),
            script("object/1/click/q1.start", ScriptOrigin::Quest("q1".into()), "q1.helper()"),
            script("questlib.lua", ScriptOrigin::Library, "function libfn() say() end setstate = q.setstate other = libfn"),
            script("object/3/click/q3.start", ScriptOrigin::Quest("q3".into()), "setstate(\"x\") other()"),
        ];
        let listed: BTreeSet<String> =
            ["pc.getqf", "say", "pc.unused", "string.format", "q.setstate", "setstate"].into_iter().map(String::from).collect();
        let server = ServerFunctions { written: ["say".to_string()].into_iter().collect() };
        let is_standard = |name: &str| name == "string.format";
        let table = build_native_usage(&scripts, &listed, &server, &is_standard);

        let row = |name: &str| table.rows.iter().find(|row| row.name == name).unwrap().clone();
        assert_eq!(table.rows[0].name, "pc.getqf");
        assert_eq!((row("pc.getqf").calls, row("pc.getqf").files, row("pc.getqf").quests), (3, 2, 2));
        assert_eq!(row("pc.getqf").written, Some(false));
        assert_eq!(row("say").written, Some(true));
        assert_eq!(row("say").quests, 1);
        assert_eq!(row("libfn").category, NativeCategory::Library);
        assert_eq!(row("helper").category, NativeCategory::QuestLocal);
        assert_eq!(row("q1.helper").category, NativeCategory::QuestLocal);
        assert_eq!(row("string.format").category, NativeCategory::Standard);
        assert_eq!(row("strange.call").category, NativeCategory::Unknown);
        assert_eq!(row("pc.unused").calls, 0);
        assert_eq!(row("q.setstate").calls, 1);
        assert!(table.rows.iter().all(|row| row.name != "setstate"));
        assert_eq!(row("other").category, NativeCategory::Library);
        assert_eq!(row("pc.getqf").example.as_deref(), Some("object/1/chat/q1.start.0.script:1"));
        assert_eq!(
            table.totals,
            NativeTotals { quest_functions: 6, listed: 4, used: 3, written: 1, used_and_missing: 2, missing_calls: 4 }
        );
    }

    #[test]
    fn category_names_round_trip() {
        for name in NativeCategory::NAMES {
            assert_eq!(NativeCategory::from_name(name).unwrap().name(), name);
        }
    }
}
