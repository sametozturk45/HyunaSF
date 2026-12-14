//! Script bytes -> parsed module: encoding detection and the Python 2 source fixes.
//!
//! Counterpart of `decode_source`, the `fix_*` functions and `parse_python2_source` of
//! `tools/client-ui/dump-uiscript.py`.
//!
//! * The files carry no encoding mark. UTF-8 is tried first; then Korean (cp949, left over from the original
//!   developer) but only when the result is purely Hangul; otherwise the Turkish client code page (cp1254), and
//!   Latin-1 as the last resort (cp1254 leaves a few bytes undefined).
//! * The scripts were written for Python 2.7. `except X, e:` is always rewritten (newer Python 3 would read it as
//!   "catch either"); the other fixes (mixed tabs, `print` statement, `raise X, message`, `<>`, `10L`) are applied
//!   one by one, in that order, only while the file still does not parse. The fixes used are listed in the report.

use std::sync::LazyLock;

use regex::Regex;

use super::python::parser::parse_module;
use super::python::syntax::{Statement, SyntaxProblem};

/// Name of the always applied fix.
pub const EXCEPT_COMMA_FIX: &str = "except-comma";

/// A source rewrite.
pub type SourceFix = fn(&str) -> String;

/// The conditional fixes, in the order they are tried.
pub const PYTHON2_SOURCE_FIXES: [(&str, SourceFix); 5] = [
    ("mixed-tabs", expand_leading_tabs),
    ("print-statement", fix_print_statement),
    ("raise-comma", fix_raise_statement),
    ("not-equal-operator", fix_not_equal_operator),
    ("long-integer-suffix", fix_long_integer_suffix),
];

/// Bytes the Python `cp1254` codec leaves undefined (decoding them fails, so the original fell back to Latin-1).
const UNDEFINED_CP1254_BYTES: [u8; 7] = [0x81, 0x8d, 0x8e, 0x8f, 0x90, 0x9d, 0x9e];

/// Decodes a script; returns the text (newlines normalised to `\n`) and the encoding's Python name.
pub fn decode_source(bytes: &[u8]) -> (String, &'static str) {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if let Ok(text) = std::str::from_utf8(bytes) {
        return (normalize_newlines(text), "utf-8");
    }
    if let Some(korean) = encoding_rs::EUC_KR.decode_without_bom_handling_and_without_replacement(bytes)
        && is_korean_text(&korean)
    {
        return (normalize_newlines(&korean), "cp949");
    }
    if !bytes.iter().any(|byte| UNDEFINED_CP1254_BYTES.contains(byte))
        && let Some(turkish) = encoding_rs::WINDOWS_1254.decode_without_bom_handling_and_without_replacement(bytes)
    {
        return (normalize_newlines(&turkish), "cp1254");
    }
    (normalize_newlines(&bytes.iter().map(|byte| char::from(*byte)).collect::<String>()), "latin-1")
}

/// True when every non-ASCII character is Hangul or Korean punctuation.
fn is_korean_text(text: &str) -> bool {
    text.chars().all(|character| character.is_ascii() || ('\u{ac00}'..='\u{d7a3}').contains(&character) || ('\u{3000}'..='\u{318f}').contains(&character))
}

pub fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// `utils.py` starts with the `Sandbox` class (Python 2 `exec` statements); only the helpers after it are kept.
pub fn strip_classes_before_first_function(source: &str) -> String {
    static FIRST_FUNCTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^def ").expect("valid pattern"));
    FIRST_FUNCTION.find(source).map_or_else(String::new, |found| source[found.start()..].to_string())
}

/// Python 2 treats a tab as "advance to the next multiple of 8"; Python 3 rejects the mix.
pub fn expand_leading_tabs(source: &str) -> String {
    source
        .split('\n')
        .map(|line| {
            let stripped = line.trim_start_matches([' ', '\t']);
            let indentation = &line[..line.len() - stripped.len()];
            let mut expanded = String::new();
            for character in indentation.chars() {
                if character == '\t' {
                    expanded.push_str(&" ".repeat(8 - expanded.len() % 8));
                } else {
                    expanded.push(character);
                }
            }
            expanded + stripped
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `print x, y` -> `print(x, y)`; a bare `print` -> `print()`.
///
/// Same result as the original's `^([ \t]*)print[ \t]+(?![(=])(.+)$` (with its backtracking: `print  (x)` keeps one
/// space in front of the argument) followed by `^([ \t]*)print[ \t]*$`.
pub fn fix_print_statement(source: &str) -> String {
    source
        .split('\n')
        .map(|line| {
            let stripped = line.trim_start_matches([' ', '\t']);
            let indentation = &line[..line.len() - stripped.len()];
            let Some(after) = stripped.strip_prefix("print") else { return line.to_string() };
            let arguments = after.trim_start_matches([' ', '\t']);
            let gap = after.len() - arguments.len();
            if gap == 0 {
                // Only the second regex can match: a bare `print`.
                return if after.is_empty() { format!("{indentation}print()") } else { line.to_string() };
            }
            // The first regex: at least one blank, then (after backtracking) a character that is not `(` / `=`.
            let arguments_start = match arguments.chars().next() {
                Some('(' | '=') | None if gap >= 2 => Some(gap - 1),
                Some('(' | '=') | None => None,
                Some(_) => Some(gap),
            };
            match arguments_start {
                Some(start) => {
                    let arguments = after[start..].trim_end();
                    let arguments = arguments.strip_suffix(',').unwrap_or(arguments);
                    format!("{indentation}print({arguments})")
                }
                // The second regex: `print` followed only by blanks.
                None if arguments.is_empty() => format!("{indentation}print()"),
                None => line.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `except KeyError, error:` -> `except KeyError as error:`.
pub fn fix_except_clause(source: &str) -> String {
    static EXCEPT_COMMA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bexcept[ \t]+([\w.]+|\([^)\n]*\))[ \t]*,[ \t]*(\w+)[ \t]*:").expect("valid pattern"));
    EXCEPT_COMMA.replace_all(source, "except $1 as $2:").into_owned()
}

/// `raise ValueError, "text"` -> `raise ValueError("text")`.
pub fn fix_raise_statement(source: &str) -> String {
    static RAISE_COMMA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^([ \t]*)raise[ \t]+([\w.]+)[ \t]*,[ \t]*(.+)$").expect("valid pattern"));
    RAISE_COMMA.replace_all(source, "${1}raise $2($3)").into_owned()
}

pub fn fix_not_equal_operator(source: &str) -> String {
    source.replace("<>", "!=")
}

pub fn fix_long_integer_suffix(source: &str) -> String {
    static LONG_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d+)[lL]\b").expect("valid pattern"));
    LONG_SUFFIX.replace_all(source, "$1").into_owned()
}

/// A parsed script: its syntax tree, the (fixed) source the tree's spans point into and the fixes applied.
pub struct ParsedSource {
    pub statements: Vec<Statement>,
    pub source: String,
    pub fixes: Vec<&'static str>,
}

/// A script that does not parse even after the fixes: the last error and the fixes tried.
#[derive(Debug)]
pub struct ParseFailure {
    pub problem: SyntaxProblem,
    pub fixes: Vec<&'static str>,
}

fn is_python_syntax_problem(problem: &SyntaxProblem) -> bool {
    matches!(problem.type_name, "SyntaxError" | "IndentationError" | "TabError")
}

/// Parses a script, applying the Python 2 fixes where needed.
pub fn parse_python2_source(source: &str) -> Result<ParsedSource, ParseFailure> {
    let mut source = source.to_string();
    let mut fixes = Vec::new();
    let fixed = fix_except_clause(&source);
    if fixed != source {
        source = fixed;
        fixes.push(EXCEPT_COMMA_FIX);
    }
    let mut last_problem = match parse_module(&source) {
        Ok(statements) => return Ok(ParsedSource { statements, source, fixes }),
        Err(problem) if !is_python_syntax_problem(&problem) => return Err(ParseFailure { problem, fixes }),
        Err(problem) => problem,
    };
    for (name, fix) in PYTHON2_SOURCE_FIXES {
        let fixed = fix(&source);
        if fixed == source {
            continue;
        }
        source = fixed;
        fixes.push(name);
        match parse_module(&source) {
            Ok(statements) => return Ok(ParsedSource { statements, source, fixes }),
            Err(problem) if !is_python_syntax_problem(&problem) => return Err(ParseFailure { problem, fixes }),
            Err(problem) => last_problem = problem,
        }
    }
    Err(ParseFailure { problem: last_problem, fixes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings_are_detected() {
        let (korean, _, _) = encoding_rs::EUC_KR.encode("x = '이름'");
        assert_eq!(decode_source(&korean), ("x = '이름'".to_string(), "cp949"));
        let (turkish, _, _) = encoding_rs::WINDOWS_1254.encode("x = 'Dükkân şey'");
        assert_eq!(decode_source(&turkish), ("x = 'Dükkân şey'".to_string(), "cp1254"));
        assert_eq!(decode_source(b"x = 1\r\ny = 2\r\n"), ("x = 1\ny = 2\n".to_string(), "utf-8"));
        assert_eq!(decode_source(b"\xef\xbb\xbfx = 1"), ("x = 1".to_string(), "utf-8"));
        assert_eq!(decode_source(b"x = '\x81'").1, "latin-1");
    }

    #[test]
    fn print_statement_fix_matches_the_regular_expressions() {
        assert_eq!(fix_print_statement("print \"loading\", 1"), "print(\"loading\", 1)");
        assert_eq!(fix_print_statement("\tprint x,"), "\tprint(x)");
        assert_eq!(fix_print_statement("print"), "print()");
        assert_eq!(fix_print_statement("print (x)"), "print (x)");
        assert_eq!(fix_print_statement("print  (x)"), "print( (x))");
        assert_eq!(fix_print_statement("printer = 1"), "printer = 1");
        assert_eq!(fix_print_statement("print = 1"), "print = 1");
    }

    #[test]
    fn other_fixes() {
        assert_eq!(fix_except_clause("except KeyError, error:"), "except KeyError as error:");
        assert_eq!(fix_except_clause("except (A, B), error :"), "except (A, B) as error:");
        assert_eq!(fix_raise_statement("  raise ValueError, 'x'"), "  raise ValueError('x')");
        assert_eq!(fix_long_integer_suffix("x = 10L + 2l"), "x = 10 + 2");
        assert_eq!(expand_leading_tabs("\t  \tx = 1"), "                x = 1");
        assert_eq!(strip_classes_before_first_function("class A:\n\tpass\ndef f():\n\treturn 1\n"), "def f():\n\treturn 1\n");
    }

    #[test]
    fn fixes_are_applied_only_when_needed() {
        let parsed = parse_python2_source("print \"loading\", 1\nwindow = {}\n").expect("fixed");
        assert_eq!(parsed.fixes, vec!["print-statement"]);
        let parsed = parse_python2_source("if True:\n\twindow = {}\n        window['x'] = 1\n").expect("fixed");
        assert_eq!(parsed.fixes, vec!["mixed-tabs"]);
        let parsed = parse_python2_source("window = {}\n").expect("plain");
        assert!(parsed.fixes.is_empty());
        let failure = parse_python2_source("window = {\n").err().expect("broken");
        assert_eq!((failure.problem.type_name, failure.problem.line), ("SyntaxError", 1));
    }
}
