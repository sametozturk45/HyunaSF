//! Python 3 tokenizer for the layout scripts (counterpart of CPython's `Parser/tokenizer.c`, the parts the scripts
//! need).
//!
//! Produces `NAME`, `NUMBER`, `STRING`, `OP`, `NEWLINE`, `INDENT`, `DEDENT` and `ENDMARKER` tokens. Indentation is
//! checked exactly like CPython: every line's indentation is measured twice (tab = next multiple of 8, and tab = 1
//! column); the two measures must order the lines the same way, otherwise it is a `TabError`. A dedent to a column
//! that no enclosing block has is an `IndentationError` ("unindent does not match any outer indentation level").
//! The dump reports these errors with CPython's wording, and the Python 2 "mixed tabs" fix is applied only when the
//! file does not tokenize.

use super::syntax::{Location, SyntaxProblem};

/// Tab stop of the primary indentation measure (CPython `TABSIZE`).
const TAB_SIZE: usize = 8;
/// CPython's indentation stack limit (`MAXINDENT`).
const MAXIMUM_INDENTATION_LEVELS: usize = 100;

/// Python keywords (they never become `NAME` operands in the parser).
pub const KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except",
    "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try",
    "while", "with", "yield",
];

/// Operators and delimiters, longest first so the scanner takes the longest match.
const OPERATORS: &[&str] = &[
    "**=", "//=", ">>=", "<<=", "...", "!=", "%=", "&=", "**", "*=", "+=", "-=", "->", "//", "/=", ":=", "<<", "<=", "==", ">=", ">>",
    "@=", "^=", "|=", "(", ")", "[", "]", "{", "}", ",", ":", ".", ";", "@", "=", "+", "-", "*", "/", "%", "&", "|", "^", "~", "<", ">",
];

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Name(String),
    Integer(i64),
    Float(f64),
    /// A string literal's value (escapes already decoded). Adjacent literals are joined by the parser.
    Text(String),
    Operator(&'static str),
    Newline,
    Indent,
    Dedent,
    EndOfFile,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub location: Location,
}

impl Token {
    /// True for the operator / delimiter `symbol`.
    pub fn is_operator(&self, symbol: &str) -> bool {
        matches!(&self.kind, TokenKind::Operator(operator) if *operator == symbol)
    }

    /// True for the keyword (or name) `word`.
    pub fn is_name(&self, word: &str) -> bool {
        matches!(&self.kind, TokenKind::Name(name) if name == word)
    }
}

/// Splits `source` into tokens.
pub fn tokenize(source: &str) -> Result<Vec<Token>, SyntaxProblem> {
    Tokenizer::new(source).run()
}

struct Tokenizer<'a> {
    source: &'a str,
    position: usize,
    line: u32,
    tokens: Vec<Token>,
    /// Indentation columns of the open blocks (tab = 8) and the same with tab = 1.
    indentation_stack: Vec<usize>,
    alternative_indentation_stack: Vec<usize>,
    /// Open brackets: inside them newlines and indentation do not count.
    bracket_depth: usize,
    /// Byte position and line of each open bracket (for "'(' was never closed").
    open_brackets: Vec<(char, u32)>,
}

impl<'a> Tokenizer<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            position: 0,
            line: 1,
            tokens: Vec::new(),
            indentation_stack: vec![0],
            alternative_indentation_stack: vec![0],
            bracket_depth: 0,
            open_brackets: Vec::new(),
        }
    }

    fn peek(&self) -> Option<char> {
        self.source[self.position..].chars().next()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.source[self.position..].chars().nth(offset)
    }

    fn advance(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.position += character.len_utf8();
        if character == '\n' {
            self.line += 1;
        }
        Some(character)
    }

    fn push(&mut self, kind: TokenKind, start: usize, line: u32) {
        self.tokens.push(Token { kind, location: Location { line, start, end: self.position } });
    }

    fn last_is_line_content(&self) -> bool {
        !matches!(self.tokens.last().map(|token| &token.kind), None | Some(TokenKind::Newline | TokenKind::Indent | TokenKind::Dedent))
    }

    fn run(mut self) -> Result<Vec<Token>, SyntaxProblem> {
        let mut at_line_start = true;
        loop {
            if at_line_start && self.bracket_depth == 0 {
                at_line_start = false;
                if self.handle_indentation()? {
                    // Blank or comment-only line: skipped entirely.
                    self.skip_to_line_end();
                    if self.peek().is_none() {
                        break;
                    }
                    self.advance();
                    at_line_start = true;
                    continue;
                }
            }
            let Some(character) = self.peek() else { break };
            match character {
                ' ' | '\t' | '\x0c' => {
                    self.advance();
                }
                '#' => self.skip_to_line_end(),
                '\n' => {
                    let start = self.position;
                    let line = self.line;
                    self.advance();
                    if self.bracket_depth == 0 {
                        if self.last_is_line_content() {
                            self.tokens.push(Token { kind: TokenKind::Newline, location: Location { line, start, end: start + 1 } });
                        }
                        at_line_start = true;
                    }
                }
                '\\' => {
                    let line = self.line;
                    self.advance();
                    match self.peek() {
                        Some('\n') => {
                            self.advance();
                        }
                        None => return Err(SyntaxProblem::syntax("unexpected EOF while parsing", line)),
                        Some(_) => return Err(SyntaxProblem::syntax("unexpected character after line continuation character", line)),
                    }
                }
                _ if character.is_ascii_digit() || (character == '.' && self.peek_at(1).is_some_and(|next| next.is_ascii_digit())) => self.number()?,
                _ if is_identifier_start(character) => {
                    let start = self.position;
                    let line = self.line;
                    while self.peek().is_some_and(is_identifier_continue) {
                        self.advance();
                    }
                    let word = &self.source[start..self.position];
                    if is_string_prefix(word) && matches!(self.peek(), Some('\'' | '"')) {
                        self.string(start, line, word.to_ascii_lowercase().contains('r'))?;
                    } else {
                        self.push(TokenKind::Name(word.to_string()), start, line);
                    }
                }
                '\'' | '"' => {
                    let start = self.position;
                    let line = self.line;
                    self.string(start, line, false)?;
                }
                _ => self.operator(character)?,
            }
        }
        if let Some((bracket, line)) = self.open_brackets.first() {
            return Err(SyntaxProblem::syntax(format!("'{bracket}' was never closed"), *line));
        }
        let end = self.source.len();
        if self.last_is_line_content() {
            self.tokens.push(Token { kind: TokenKind::Newline, location: Location { line: self.line, start: end, end } });
        }
        while self.indentation_stack.len() > 1 {
            self.indentation_stack.pop();
            self.tokens.push(Token { kind: TokenKind::Dedent, location: Location { line: self.line, start: end, end } });
        }
        self.tokens.push(Token { kind: TokenKind::EndOfFile, location: Location { line: self.line, start: end, end } });
        Ok(self.tokens)
    }

    fn skip_to_line_end(&mut self) {
        while self.peek().is_some_and(|character| character != '\n') {
            self.advance();
        }
    }

    /// Measures the indentation of a new logical line and emits INDENT / DEDENT tokens. Returns true when the line
    /// is blank (only whitespace and maybe a comment), which CPython ignores for indentation.
    fn handle_indentation(&mut self) -> Result<bool, SyntaxProblem> {
        let mut column = 0;
        let mut alternative_column = 0;
        let start = self.position;
        loop {
            match self.peek() {
                Some(' ') => {
                    column += 1;
                    alternative_column += 1;
                }
                Some('\t') => {
                    column = (column / TAB_SIZE + 1) * TAB_SIZE;
                    alternative_column += 1;
                }
                Some('\x0c') => {
                    column = 0;
                    alternative_column = 0;
                }
                _ => break,
            }
            self.advance();
        }
        if matches!(self.peek(), None | Some('#' | '\n')) {
            return Ok(true);
        }
        let line = self.line;
        let top = *self.indentation_stack.last().expect("the stack always holds the first column");
        let alternative_top = *self.alternative_indentation_stack.last().expect("same size as the main stack");
        if column == top {
            if alternative_column != alternative_top {
                return Err(SyntaxProblem::tab(line));
            }
        } else if column > top {
            if self.indentation_stack.len() >= MAXIMUM_INDENTATION_LEVELS {
                return Err(SyntaxProblem::indentation("too many levels of indentation", line));
            }
            if alternative_column <= alternative_top {
                return Err(SyntaxProblem::tab(line));
            }
            self.indentation_stack.push(column);
            self.alternative_indentation_stack.push(alternative_column);
            self.tokens.push(Token { kind: TokenKind::Indent, location: Location { line, start, end: self.position } });
        } else {
            while self.indentation_stack.len() > 1 && column < *self.indentation_stack.last().expect("not empty") {
                self.indentation_stack.pop();
                self.alternative_indentation_stack.pop();
                self.tokens.push(Token { kind: TokenKind::Dedent, location: Location { line, start: self.position, end: self.position } });
            }
            if column != *self.indentation_stack.last().expect("not empty") {
                return Err(SyntaxProblem::indentation("unindent does not match any outer indentation level", line));
            }
            if alternative_column != *self.alternative_indentation_stack.last().expect("not empty") {
                return Err(SyntaxProblem::tab(line));
            }
        }
        Ok(false)
    }

    fn operator(&mut self, character: char) -> Result<(), SyntaxProblem> {
        let start = self.position;
        let line = self.line;
        let rest = &self.source[self.position..];
        let Some(operator) = OPERATORS.iter().find(|operator| rest.starts_with(**operator)) else {
            return Err(SyntaxProblem::syntax(format!("invalid character '{character}' (U+{:04X})", character as u32), line));
        };
        self.position += operator.len();
        match *operator {
            "(" | "[" | "{" => {
                self.bracket_depth += 1;
                self.open_brackets.push((character, line));
            }
            ")" | "]" | "}" => {
                let Some((opening, opening_line)) = self.open_brackets.pop() else {
                    return Err(SyntaxProblem::syntax(format!("unmatched '{character}'"), line));
                };
                let expected = match opening {
                    '(' => ')',
                    '[' => ']',
                    _ => '}',
                };
                if expected != character {
                    let message = if opening_line == line {
                        format!("closing parenthesis '{character}' does not match opening parenthesis '{opening}'")
                    } else {
                        format!("closing parenthesis '{character}' does not match opening parenthesis '{opening}' on line {opening_line}")
                    };
                    return Err(SyntaxProblem::syntax(message, line));
                }
                self.bracket_depth -= 1;
            }
            _ => {}
        }
        self.push(TokenKind::Operator(operator), start, line);
        Ok(())
    }

    fn number(&mut self) -> Result<(), SyntaxProblem> {
        let start = self.position;
        let line = self.line;
        let rest = &self.source[start..];
        let radix_prefix = rest.get(..2).map(str::to_ascii_lowercase);
        if let Some(radix) = match radix_prefix.as_deref() {
            Some("0x") => Some(16),
            Some("0o") => Some(8),
            Some("0b") => Some(2),
            _ => None,
        } {
            self.advance();
            self.advance();
            let digits_start = self.position;
            while self.peek().is_some_and(|character| character.is_digit(radix) || character == '_') {
                self.advance();
            }
            let digits = self.source[digits_start..self.position].replace('_', "");
            self.reject_trailing_identifier(line)?;
            let value = i64::from_str_radix(&digits, radix).map_err(|_| SyntaxProblem::syntax("invalid integer literal", line))?;
            self.push(TokenKind::Integer(value), start, line);
            return Ok(());
        }
        let mut is_float = false;
        while self.peek().is_some_and(|character| character.is_ascii_digit() || character == '_') {
            self.advance();
        }
        if self.peek() == Some('.') {
            is_float = true;
            self.advance();
            while self.peek().is_some_and(|character| character.is_ascii_digit() || character == '_') {
                self.advance();
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            let sign_offset = usize::from(matches!(self.peek_at(1), Some('+' | '-')));
            if self.peek_at(1 + sign_offset).is_some_and(|character| character.is_ascii_digit()) {
                is_float = true;
                for _ in 0..=sign_offset {
                    self.advance();
                }
                while self.peek().is_some_and(|character| character.is_ascii_digit() || character == '_') {
                    self.advance();
                }
            }
        }
        if matches!(self.peek(), Some('j' | 'J')) {
            return Err(SyntaxProblem { type_name: "NotImplementedError", message: "karmaşık sayılar desteklenmiyor".to_string(), line });
        }
        self.reject_trailing_identifier(line)?;
        let text = self.source[start..self.position].replace('_', "");
        if is_float {
            let value: f64 = text.parse().map_err(|_| SyntaxProblem::syntax("invalid decimal literal", line))?;
            self.push(TokenKind::Float(value), start, line);
        } else {
            if text.len() > 1 && text.starts_with('0') && text.chars().any(|character| character != '0') {
                return Err(SyntaxProblem::syntax(
                    "leading zeros in decimal integer literals are not permitted; use an 0o prefix for octal integers",
                    line,
                ));
            }
            let value: i64 = text.parse().map_err(|_| SyntaxProblem { type_name: "NotImplementedError", message: format!("tamsayı çok büyük: {text}"), line })?;
            self.push(TokenKind::Integer(value), start, line);
        }
        Ok(())
    }

    /// `10L`, `1abc`: CPython says "invalid decimal literal".
    fn reject_trailing_identifier(&self, line: u32) -> Result<(), SyntaxProblem> {
        if self.peek().is_some_and(is_identifier_continue) {
            return Err(SyntaxProblem::syntax("invalid decimal literal", line));
        }
        Ok(())
    }

    fn string(&mut self, start: usize, line: u32, is_raw: bool) -> Result<(), SyntaxProblem> {
        let quote = self.advance().expect("called on a quote");
        let is_triple = self.peek() == Some(quote) && self.peek_at(1) == Some(quote);
        if is_triple {
            self.advance();
            self.advance();
        }
        let mut value = String::new();
        loop {
            let Some(character) = self.peek() else {
                let message = if is_triple { format!("unterminated triple-quoted string literal (detected at line {})", self.line) } else { format!("unterminated string literal (detected at line {line})") };
                return Err(SyntaxProblem::syntax(message, line));
            };
            if character == quote {
                if !is_triple {
                    self.advance();
                    break;
                }
                if self.peek_at(1) == Some(quote) && self.peek_at(2) == Some(quote) {
                    self.advance();
                    self.advance();
                    self.advance();
                    break;
                }
            }
            if character == '\n' && !is_triple {
                return Err(SyntaxProblem::syntax(format!("unterminated string literal (detected at line {line})"), line));
            }
            self.advance();
            if character != '\\' {
                value.push(character);
                continue;
            }
            let Some(escaped) = self.peek() else { continue };
            if is_raw {
                // A raw string keeps the backslash; it still stops the quote from ending the literal.
                value.push('\\');
                value.push(escaped);
                self.advance();
                continue;
            }
            self.advance();
            match escaped {
                '\n' => {}
                '\\' => value.push('\\'),
                '\'' => value.push('\''),
                '"' => value.push('"'),
                'a' => value.push('\x07'),
                'b' => value.push('\x08'),
                'f' => value.push('\x0c'),
                'n' => value.push('\n'),
                'r' => value.push('\r'),
                't' => value.push('\t'),
                'v' => value.push('\x0b'),
                '0'..='7' => {
                    let mut code = escaped.to_digit(8).expect("octal digit");
                    for _ in 0..2 {
                        match self.peek().and_then(|next| next.to_digit(8)) {
                            Some(digit) => {
                                code = code * 8 + digit;
                                self.advance();
                            }
                            None => break,
                        }
                    }
                    value.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                }
                'x' | 'u' | 'U' => {
                    let length = match escaped {
                        'x' => 2,
                        'u' => 4,
                        _ => 8,
                    };
                    let mut code = 0;
                    for _ in 0..length {
                        let digit = self.peek().and_then(|next| next.to_digit(16)).ok_or_else(|| {
                            SyntaxProblem::syntax(format!("(unicode error) 'unicodeescape' codec can't decode bytes: truncated \\{escaped}XX escape"), line)
                        })?;
                        code = code * 16 + digit;
                        self.advance();
                    }
                    value.push(char::from_u32(code).ok_or_else(|| SyntaxProblem::syntax("(unicode error) illegal Unicode character", line))?);
                }
                other => {
                    // Unknown escapes stay as written (CPython only warns).
                    value.push('\\');
                    value.push(other);
                }
            }
        }
        self.push(TokenKind::Text(value), start, line);
        Ok(())
    }
}

fn is_identifier_start(character: char) -> bool {
    character == '_' || character.is_alphabetic()
}

fn is_identifier_continue(character: char) -> bool {
    character == '_' || character.is_alphanumeric()
}

/// String prefixes Python 3 accepts (bytes are read as text; f-strings are not supported).
fn is_string_prefix(word: &str) -> bool {
    matches!(word.to_ascii_lowercase().as_str(), "r" | "u" | "b" | "br" | "rb")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<TokenKind> {
        tokenize(source).expect("tokenizes").into_iter().map(|token| token.kind).collect()
    }

    #[test]
    fn indentation_produces_indent_and_dedent() {
        let kinds = kinds("if x:\n    y = 1\nz = 2\n");
        assert!(kinds.contains(&TokenKind::Indent));
        assert!(kinds.contains(&TokenKind::Dedent));
        assert_eq!(kinds.last(), Some(&TokenKind::EndOfFile));
    }

    #[test]
    fn brackets_join_lines_and_comments_are_skipped() {
        let kinds = kinds("x = (1,\n     2)  # note\n\n   # indented comment\ny = 3\n");
        assert_eq!(kinds.iter().filter(|kind| **kind == TokenKind::Newline).count(), 2);
        assert!(!kinds.contains(&TokenKind::Indent));
    }

    #[test]
    fn numbers_and_strings() {
        assert_eq!(kinds("0x1F")[0], TokenKind::Integer(31));
        assert_eq!(kinds("1.5e3")[0], TokenKind::Float(1500.0));
        assert_eq!(kinds(".5")[0], TokenKind::Float(0.5));
        assert_eq!(kinds("'a\\tb'")[0], TokenKind::Text("a\tb".to_string()));
        assert_eq!(kinds("r'a\\tb'")[0], TokenKind::Text("a\\tb".to_string()));
        assert_eq!(kinds("u'\\xfc'")[0], TokenKind::Text("ü".to_string()));
        assert_eq!(kinds("'''a\nb'''")[0], TokenKind::Text("a\nb".to_string()));
    }

    #[test]
    fn python2_literals_are_rejected_like_cpython() {
        assert_eq!(tokenize("x = 10L\n").unwrap_err().message, "invalid decimal literal");
        assert!(tokenize("x = 0755\n").unwrap_err().message.starts_with("leading zeros"));
    }

    #[test]
    fn unindent_and_tab_errors_match_cpython() {
        let unindent = tokenize("if x:\n        a = 1\n    b = 2\n").unwrap_err();
        assert_eq!((unindent.type_name, unindent.line), ("IndentationError", 3));
        assert_eq!(unindent.message, "unindent does not match any outer indentation level");
        // Tab = 8 columns and 8 spaces agree on the column but not on the alternative measure.
        let tab = tokenize("if x:\n\ta = 1\n        b = 2\n").unwrap_err();
        assert_eq!((tab.type_name, tab.line), ("TabError", 3));
    }
}
