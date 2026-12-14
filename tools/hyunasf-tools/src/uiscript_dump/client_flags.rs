//! Values of the `app.*` integer constants, read from the client's C++ source (counterpart of `ClientFlagTable` in
//! `tools/client-ui/dump-uiscript.py`).
//!
//! `PythonApplicationModule.cpp` registers them with
//! ```text
//! #ifdef ENABLE_X
//!     PyModule_AddIntConstant(poModule, "ENABLE_X", 1);
//! #else
//!     PyModule_AddIntConstant(poModule, "ENABLE_X", 0);
//! #endif
//! ```
//! and the macros come from `Locale_inc.h`. A small preprocessor pass over both files tells which registration is
//! compiled in. Constants seen only in a disabled block are *undefined* (the attribute would not exist in that build);
//! the tool never invents a value for them. Constants whose block cannot be decided are *unknown*.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::python::symbolic::KnownValues;
use super::python::value::Value;
use super::recorder::BASIS_CLIENT_SOURCE;

pub const HEADER_NAME: &str = "Locale_inc.h";
pub const MODULE_NAME: &str = "PythonApplicationModule.cpp";

/// State of a source line: compiled (`Some(true)`), skipped (`Some(false)`) or undecidable (`None`).
type LineState = Option<bool>;

#[derive(Debug, Default)]
pub struct ClientFlagTable {
    pub defined_macros: HashSet<String>,
    pub values: BTreeMap<String, i64>,
    pub undefined: BTreeSet<String>,
    pub unknown: BTreeSet<String>,
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

impl ClientFlagTable {
    /// Reads both files from the client's `UserInterface` folder; `None` when either is missing.
    pub fn from_source_folder(folder: &Path) -> Option<Self> {
        let header = std::fs::read(folder.join(HEADER_NAME)).ok()?;
        let module = std::fs::read(folder.join(MODULE_NAME)).ok()?;
        let mut table = Self::default();
        table.read_header(&latin1(&header));
        table.read_module(&latin1(&module));
        Some(table)
    }

    pub fn read_header(&mut self, text: &str) {
        static DEFINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*#\s*(define|undef)\s+(\w+)").expect("valid pattern"));
        // Lines are handled while the preprocessor walks the file: a later `#ifdef` sees the macros defined above it.
        self.preprocess(text, &mut |table, state, line| {
            if state == Some(true)
                && let Some(captures) = DEFINE.captures(line)
            {
                if &captures[1] == "define" {
                    table.defined_macros.insert(captures[2].to_string());
                } else {
                    table.defined_macros.remove(&captures[2]);
                }
            }
        });
    }

    pub fn read_module(&mut self, text: &str) {
        static CONSTANT: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#"PyModule_AddIntConstant\s*\(\s*\w+\s*,\s*"(\w+)"\s*,\s*([^;]+?)\s*\)\s*;"#).expect("valid pattern"));
        let mut seen_inactive = BTreeSet::new();
        self.preprocess(text, &mut |table, state, line| {
            for captures in CONSTANT.captures_iter(line) {
                let (name, value_text) = (captures[1].to_string(), &captures[2]);
                match state {
                    Some(true) => {
                        let value = match value_text {
                            "true" | "TRUE" => Some(1),
                            "false" | "FALSE" => Some(0),
                            other => parse_python_integer(other),
                        };
                        match value {
                            Some(value) => {
                                table.values.insert(name, value);
                            }
                            None => {
                                table.unknown.insert(name);
                            }
                        }
                    }
                    None => {
                        table.unknown.insert(name);
                    }
                    Some(false) => {
                        seen_inactive.insert(name);
                    }
                }
            }
        });
        self.unknown.retain(|name| !self.values.contains_key(name));
        self.undefined = seen_inactive.into_iter().filter(|name| !self.values.contains_key(name) && !self.unknown.contains(name)).collect();
    }

    /// Calls `handle(table, state, line)` for every non-directive line after removing comments and following
    /// `#if` / `#ifdef` / `#else` / `#endif`.
    fn preprocess(&mut self, text: &str, handle: &mut dyn FnMut(&mut Self, LineState, &str)) {
        static BLOCK_COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").expect("valid pattern"));
        static LINE_COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"//.*").expect("valid pattern"));
        static DIRECTIVE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*#\s*(ifdef|ifndef|if|elif|else|endif)\b(.*)").expect("valid pattern"));
        let text = BLOCK_COMMENT.replace_all(text, |captures: &regex::Captures| "\n".repeat(captures[0].matches('\n').count()));
        // Each entry: [state of the enclosing block, state of this branch, a branch was taken].
        let mut stack: Vec<[LineState; 3]> = Vec::new();
        for raw_line in text.split('\n') {
            let line = LINE_COMMENT.replace(raw_line, "").into_owned();
            let enclosing = stack.last().map_or(Some(true), |entry| entry[1]);
            let Some(captures) = DIRECTIVE.captures(&line) else {
                handle(self, enclosing, &line);
                continue;
            };
            let keyword = captures[1].to_string();
            let rest = captures[2].trim().to_string();
            match keyword.as_str() {
                "ifdef" | "ifndef" | "if" => {
                    let condition = self.condition(&keyword, &rest);
                    stack.push([enclosing, combine(enclosing, condition), condition]);
                }
                "elif" | "else" if !stack.is_empty() => {
                    let [outer, _, taken] = *stack.last().expect("not empty");
                    let condition = if keyword == "else" { Some(true) } else { self.condition("if", &rest) };
                    let branch = match taken {
                        Some(true) => Some(false),
                        None => {
                            if condition == Some(false) {
                                Some(false)
                            } else {
                                None
                            }
                        }
                        Some(false) => condition,
                    };
                    let entry = stack.last_mut().expect("not empty");
                    entry[1] = combine(outer, branch);
                    if taken == Some(false) {
                        entry[2] = condition;
                    }
                }
                "endif" => {
                    stack.pop();
                }
                _ => {}
            }
        }
    }

    fn condition(&self, keyword: &str, rest: &str) -> LineState {
        static DEFINED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"defined\s*\(\s*(\w+)\s*\)|defined\s+(\w+)").expect("valid pattern"));
        match keyword {
            "ifdef" => return rest.split_whitespace().next().map(|name| self.defined_macros.contains(name)),
            "ifndef" => return rest.split_whitespace().next().map(|name| !self.defined_macros.contains(name)),
            _ => {}
        }
        let expression = DEFINED.replace_all(rest, |captures: &regex::Captures| {
            let name = captures.get(1).or(captures.get(2)).map_or("", |name| name.as_str());
            if self.defined_macros.contains(name) { "True" } else { "False" }
        });
        let expression = expression.replace("&&", " and ").replace("||", " or ");
        let expression = replace_negation(&expression);
        evaluate_boolean_expression(&expression)
    }

    /// `app.NAME` -> (value, basis) for every compiled-in constant.
    pub fn known_values(&self) -> KnownValues {
        self.values.iter().map(|(name, value)| (format!("app.{name}"), (Value::Integer(*value), BASIS_CLIENT_SOURCE))).collect()
    }

    /// Every constant the module registers in some configuration.
    pub fn registered_names(&self) -> HashSet<String> {
        self.values.keys().chain(self.undefined.iter()).chain(self.unknown.iter()).map(|name| format!("app.{name}")).collect()
    }

    pub fn undefined_names(&self) -> HashSet<String> {
        self.undefined.iter().map(|name| format!("app.{name}")).collect()
    }
}

fn combine(enclosing: LineState, condition: LineState) -> LineState {
    if enclosing == Some(false) || condition == Some(false) {
        return Some(false);
    }
    if enclosing.is_none() || condition.is_none() {
        return None;
    }
    Some(true)
}

/// `!` not followed by `=` -> ` not ` (the original's `re.sub(r"!(?!=)", " not ", ...)`).
fn replace_negation(expression: &str) -> String {
    let characters: Vec<char> = expression.chars().collect();
    let mut result = String::new();
    for (index, character) in characters.iter().enumerate() {
        if *character == '!' && characters.get(index + 1) != Some(&'=') {
            result.push_str(" not ");
        } else {
            result.push(*character);
        }
    }
    result
}

/// Python's `int(text, 0)`: decimal (no leading zeros), `0x` / `0o` / `0b`, optional sign and underscores.
fn parse_python_integer(text: &str) -> Option<i64> {
    let text = text.trim();
    let (negative, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let lower = body.to_ascii_lowercase();
    let (radix, digits) = if let Some(digits) = lower.strip_prefix("0x") {
        (16, digits)
    } else if let Some(digits) = lower.strip_prefix("0o") {
        (8, digits)
    } else if let Some(digits) = lower.strip_prefix("0b") {
        (2, digits)
    } else {
        if lower.len() > 1 && lower.starts_with('0') && lower.chars().any(|character| character != '0' && character != '_') {
            return None;
        }
        (10, lower.as_str())
    };
    let digits = digits.strip_prefix('_').unwrap_or(digits);
    if digits.is_empty() || digits.ends_with('_') || digits.contains("__") {
        return None;
    }
    let value = i64::from_str_radix(&digits.replace('_', ""), radix).ok()?;
    Some(if negative { -value } else { value })
}

/// Evaluates an expression made only of `True` / `False` / `0` / `1` / `and` / `or` / `not` / parentheses (what is
/// left of a preprocessor condition after `defined(...)` was replaced); `None` for anything else.
fn evaluate_boolean_expression(expression: &str) -> LineState {
    let tokens = tokenize_boolean_expression(expression)?;
    let mut parser = BooleanParser { tokens: &tokens, position: 0 };
    let value = parser.disjunction()?;
    (parser.position == tokens.len()).then_some(value)
}

fn tokenize_boolean_expression(expression: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    let characters: Vec<char> = expression.chars().collect();
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        if character.is_whitespace() {
            index += 1;
        } else if character == '(' || character == ')' {
            tokens.push(character.to_string());
            index += 1;
        } else if character.is_ascii_alphanumeric() || character == '_' {
            let start = index;
            while index < characters.len() && (characters[index].is_ascii_alphanumeric() || characters[index] == '_') {
                index += 1;
            }
            let word: String = characters[start..index].iter().collect();
            let is_binary_digits = word.chars().all(|character| character == '0' || character == '1');
            if !is_binary_digits && !matches!(word.as_str(), "True" | "False" | "and" | "or" | "not") {
                return None;
            }
            tokens.push(word);
        } else {
            return None;
        }
    }
    Some(tokens)
}

struct BooleanParser<'a> {
    tokens: &'a [String],
    position: usize,
}

impl BooleanParser<'_> {
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.position).map(String::as_str)
    }

    fn disjunction(&mut self) -> Option<bool> {
        let mut value = self.conjunction()?;
        while self.peek() == Some("or") {
            self.position += 1;
            let right = self.conjunction()?;
            value = value || right;
        }
        Some(value)
    }

    fn conjunction(&mut self) -> Option<bool> {
        let mut value = self.negation()?;
        while self.peek() == Some("and") {
            self.position += 1;
            let right = self.negation()?;
            value = value && right;
        }
        Some(value)
    }

    fn negation(&mut self) -> Option<bool> {
        if self.peek() == Some("not") {
            self.position += 1;
            return self.negation().map(|value| !value);
        }
        self.atom()
    }

    fn atom(&mut self) -> Option<bool> {
        let token = self.peek()?.to_string();
        self.position += 1;
        match token.as_str() {
            "True" => Some(true),
            "False" => Some(false),
            // A Python integer literal made of 0 / 1 digits (`00` is zero; `01` is a syntax error).
            digits if digits.chars().all(|character| character == '0') => Some(false),
            digits if digits.starts_with('1') && digits.chars().all(|character| character == '0' || character == '1') => Some(true),
            "(" => {
                let value = self.disjunction()?;
                (self.peek() == Some(")")).then(|| self.position += 1)?;
                Some(value)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "#define ENABLE_ON\n//#define ENABLE_COMMENTED\n/* #define ENABLE_BLOCK */\n#ifdef ENABLE_ON\n#define ENABLE_NESTED\n#endif\n#ifndef ENABLE_ON\n#define ENABLE_NEVER\n#endif\n";
    const MODULE: &str = concat!(
        "#ifdef ENABLE_ON\n\tPyModule_AddIntConstant(poModule, \"ENABLE_ON\", 1);\n#else\n",
        "\tPyModule_AddIntConstant(poModule, \"ENABLE_ON\", 0);\n#endif\n",
        "#ifdef ENABLE_COMMENTED\n\tPyModule_AddIntConstant(poModule, \"ENABLE_COMMENTED\", 1);\n#else\n",
        "\tPyModule_AddIntConstant(poModule, \"ENABLE_COMMENTED\", 0);\n#endif\n",
        "#if defined(ENABLE_NESTED) && !defined(ENABLE_NEVER)\n",
        "\tPyModule_AddIntConstant(poModule, \"ENABLE_NESTED\", true);\n#else\n",
        "\tPyModule_AddIntConstant(poModule, \"ENABLE_NESTED\", false);\n#endif\n",
        "#ifdef ENABLE_BLOCK\n\tPyModule_AddIntConstant(poModule, \"ENABLE_BLOCK\", 1);\n#endif\n",
        "#if SOME_VERSION > 3\n\tPyModule_AddIntConstant(poModule, \"ENABLE_UNSURE\", 1);\n#endif\n",
        "\tPyModule_AddIntConstant(poModule, \"CAMERA_MAX\", CCamera::MAX);\n",
    );

    #[test]
    fn values_follow_the_preprocessor() {
        let mut table = ClientFlagTable::default();
        table.read_header(HEADER);
        table.read_module(MODULE);
        assert_eq!(table.values, BTreeMap::from([("ENABLE_COMMENTED".to_string(), 0), ("ENABLE_NESTED".to_string(), 1), ("ENABLE_ON".to_string(), 1)]));
        assert_eq!(table.undefined, BTreeSet::from(["ENABLE_BLOCK".to_string()]));
        assert_eq!(table.unknown, BTreeSet::from(["CAMERA_MAX".to_string(), "ENABLE_UNSURE".to_string()]));
        assert!(matches!(table.known_values()["app.ENABLE_ON"], (Value::Integer(1), BASIS_CLIENT_SOURCE)));
        assert!(table.registered_names().contains("app.ENABLE_BLOCK"));
    }

    #[test]
    fn helpers() {
        assert_eq!(parse_python_integer("0x10"), Some(16));
        assert_eq!(parse_python_integer("010"), None);
        assert_eq!(parse_python_integer("-5"), Some(-5));
        assert_eq!(evaluate_boolean_expression("True and not (False or 0)"), Some(true));
        assert_eq!(evaluate_boolean_expression("SOME > 3"), None);
        assert_eq!(replace_negation("!a != b"), " not a != b");
    }
}
