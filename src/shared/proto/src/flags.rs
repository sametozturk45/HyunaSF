//! Resolution of proto *names* to numbers, ported from the `get_*_Value` functions of `ProtoReader.cpp`.

use crate::csv::parse_c_integer;

/// `_IsNumericString`: digits and signs only. Such cells are taken literally (`ENABLE_NUMERIC_FIELD`).
pub fn is_numeric_text(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit() || byte == b'-' || byte == b'+')
}

/// Value of a numeric cell, or `None` when the cell is not numeric.
pub fn numeric_shortcut(text: &str) -> Option<i64> {
    is_numeric_text(text).then(|| parse_c_integer(text.as_bytes()))
}

/// Exact name lookup: the index in `names` is the value (`-1` when unknown). Callers trim the cell
/// first exactly where the original did (sub types, limit types, apply types, mob enums).
pub fn lookup_index(names: &[&str], text: &str) -> i64 {
    names.iter().position(|name| *name == text).map_or(-1, |index| index as i64)
}

/// Explicit "no flags" value used throughout the proto files.
const NO_FLAGS_TOKEN: &str = "NONE";

/// Outcome of a flag list: the bit mask and the tokens that matched no name (typos in the data).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlagParse {
    pub value: i64,
    pub unknown_tokens: Vec<String>,
}

/// Resolves a flag list such as `ANTI_GET | ANTI_DROP` (items split on `|`, mobs on `,`).
///
/// The original *adds* `2^index` per matching token instead of OR-ing, so a token repeated twice
/// shifts the result into the next bit. That is reproduced on purpose to keep output identical.
/// Unknown tokens were silently ignored there; here they are reported in [`FlagParse`].
pub fn parse_flag_list(names: &[&str], text: &str, separator: char) -> FlagParse {
    if let Some(number) = numeric_shortcut(text) {
        return FlagParse { value: number, unknown_tokens: Vec::new() };
    }
    let tokens: Vec<&str> = text.split(separator).map(str::trim).filter(|token| !token.is_empty()).collect();
    let mut value = 0i64;
    for (bit, name) in names.iter().enumerate() {
        let occurrences = tokens.iter().filter(|token| *token == name).count() as i64;
        value += occurrences << bit;
    }
    // `NONE` is the data files' explicit "no flags" marker, not a typo.
    let unknown_tokens = tokens.iter().filter(|token| **token != NO_FLAGS_TOKEN && !names.contains(token)).map(|token| (*token).to_string()).collect();
    FlagParse { value, unknown_tokens }
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/proto/flags.rs"]
mod tests;
