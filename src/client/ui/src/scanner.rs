//! Reading theme files character by character: the cursor both file formats share, and their error type.

use thiserror::Error;

/// What is wrong with a theme file, and where.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("satır {line}: {message}")]
pub struct ThemeError {
    /// Line of the file, counted from 1.
    pub line: usize,
    pub message: String,
}

/// A position in the text of a theme file.
pub(crate) struct Scanner<'source> {
    remaining: &'source str,
    line: usize,
}

impl<'source> Scanner<'source> {
    pub(crate) fn new(source: &'source str) -> Self {
        Self { remaining: source, line: 1 }
    }

    pub(crate) fn error(&self, message: impl Into<String>) -> ThemeError {
        ThemeError { line: self.line, message: message.into() }
    }

    pub(crate) fn peek(&self) -> Option<char> {
        self.remaining.chars().next()
    }

    pub(crate) fn is_at_end(&self) -> bool {
        self.remaining.is_empty()
    }

    pub(crate) fn advance(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.remaining = &self.remaining[character.len_utf8()..];
        if character == '\n' {
            self.line += 1;
        }
        Some(character)
    }

    /// Consumes `expected` when it is next.
    pub(crate) fn accept(&mut self, expected: char) -> bool {
        let found = self.peek() == Some(expected);
        if found {
            self.advance();
        }
        found
    }

    pub(crate) fn expect(&mut self, expected: char) -> Result<(), ThemeError> {
        if self.accept(expected) {
            return Ok(());
        }
        Err(self.error(match self.peek() {
            Some(found) => format!("'{expected}' bekleniyordu, '{found}' geldi"),
            None => format!("'{expected}' bekleniyordu, dosya bitti"),
        }))
    }

    /// Skips spaces, line ends and comments (`// ...` and `/* ... */`). Returns whether anything was skipped.
    pub(crate) fn skip_blank(&mut self) -> bool {
        let before = self.remaining.len();
        loop {
            if self.remaining.starts_with("//") {
                while self.peek().is_some_and(|character| character != '\n') {
                    self.advance();
                }
            } else if self.remaining.starts_with("/*") {
                while !self.remaining.starts_with("*/") && self.advance().is_some() {}
                self.accept('*');
                self.accept('/');
            } else if self.peek().is_some_and(char::is_whitespace) {
                self.advance();
            } else {
                break;
            }
        }
        self.remaining.len() != before
    }

    /// Consumes the longest run of characters `belongs` accepts.
    pub(crate) fn take_while(&mut self, belongs: impl Fn(char) -> bool) -> &'source str {
        let start = self.remaining;
        while self.peek().is_some_and(&belongs) {
            self.advance();
        }
        &start[..start.len() - self.remaining.len()]
    }

    /// A name: a letter or `_`, then letters, digits, `_` and `-`. `what` names it in the error.
    pub(crate) fn name(&mut self, what: &str) -> Result<&'source str, ThemeError> {
        if !self.peek().is_some_and(|character| character.is_alphabetic() || character == '_') {
            return Err(self.error(format!("{what} bekleniyordu")));
        }
        Ok(self.take_while(|character| character.is_alphanumeric() || character == '_' || character == '-'))
    }

    /// A text between double quotes, on one line; `\"` and `\\` stand for the quote and the backslash.
    pub(crate) fn quoted_text(&mut self) -> Result<String, ThemeError> {
        self.expect('"')?;
        let mut text = String::new();
        loop {
            match self.advance() {
                Some('"') => return Ok(text),
                Some('\\') if matches!(self.peek(), Some('"' | '\\')) => text.extend(self.advance()),
                Some('\n') | None => return Err(self.error("tırnak kapatılmamış")),
                Some(character) => text.push(character),
            }
        }
    }
}
