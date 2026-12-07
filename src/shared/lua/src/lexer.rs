//! Turns Lua source text into tokens (Lua 5.0 / 5.1 lexical rules).

use crate::error::LuaError;

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    // Literals and names
    Name(String),
    Str(Vec<u8>),
    Number(f64),
    // Keywords
    And,
    Break,
    Do,
    Else,
    ElseIf,
    End,
    False,
    For,
    Function,
    If,
    In,
    Local,
    Nil,
    Not,
    Or,
    Repeat,
    Return,
    Then,
    True,
    Until,
    While,
    // Operators and punctuation
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    Hash,
    Equal,
    NotEqual,
    LessEqual,
    GreaterEqual,
    Less,
    Greater,
    Assign,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Semicolon,
    Colon,
    Comma,
    Dot,
    Concat,
    Ellipsis,
    Eof,
}

/// A token and the line it starts on.
#[derive(Debug, Clone)]
pub struct Spanned {
    pub token: Token,
    pub line: u32,
}

fn keyword(name: &str) -> Option<Token> {
    Some(match name {
        "and" => Token::And,
        "break" => Token::Break,
        // The original server's modified Lua also spells `do` as `begin`.
        "do" | "begin" => Token::Do,
        "else" => Token::Else,
        "elseif" => Token::ElseIf,
        "end" => Token::End,
        "false" => Token::False,
        "for" => Token::For,
        "function" => Token::Function,
        "if" => Token::If,
        "in" => Token::In,
        "local" => Token::Local,
        "nil" => Token::Nil,
        "not" => Token::Not,
        "or" => Token::Or,
        "repeat" => Token::Repeat,
        "return" => Token::Return,
        "then" => Token::Then,
        "true" => Token::True,
        "until" => Token::Until,
        "while" => Token::While,
        _ => return None,
    })
}

struct Lexer<'a> {
    source: &'a [u8],
    position: usize,
    line: u32,
    chunk_name: &'a str,
}

/// Splits a whole chunk into tokens; the last token is always `Eof`.
pub fn tokenize(source: &[u8], chunk_name: &str) -> Result<Vec<Spanned>, LuaError> {
    let mut lexer = Lexer { source, position: 0, line: 1, chunk_name };
    // A first line starting with `#` (shebang) is skipped like the reference implementation does.
    if source.first() == Some(&b'#') {
        while lexer.peek().is_some_and(|byte| byte != b'\n') {
            lexer.position += 1;
        }
    }
    let mut tokens = Vec::new();
    loop {
        let token = lexer.next_token()?;
        let done = token.token == Token::Eof;
        tokens.push(token);
        if done {
            return Ok(tokens);
        }
    }
}

impl Lexer<'_> {
    fn peek(&self) -> Option<u8> {
        self.source.get(self.position).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.source.get(self.position + offset).copied()
    }

    fn error(&self, message: &str) -> LuaError {
        LuaError::syntax(self.chunk_name, self.line, message)
    }

    fn next_token(&mut self) -> Result<Spanned, LuaError> {
        loop {
            // White space and comments.
            match self.peek() {
                Some(b'\n') => {
                    self.line += 1;
                    self.position += 1;
                }
                Some(b' ' | b'\t' | b'\r') => self.position += 1,
                Some(b'-') if self.peek_at(1) == Some(b'-') => {
                    self.position += 2;
                    if let Some(level) = self.long_bracket_level() {
                        self.read_long_string(level)?;
                    } else {
                        while self.peek().is_some_and(|byte| byte != b'\n') {
                            self.position += 1;
                        }
                    }
                }
                _ => break,
            }
        }
        let line = self.line;
        let Some(byte) = self.peek() else { return Ok(Spanned { token: Token::Eof, line }) };
        let token = match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = self.position;
                while self.peek().is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
                    self.position += 1;
                }
                let name = String::from_utf8_lossy(&self.source[start..self.position]).into_owned();
                keyword(&name).unwrap_or(Token::Name(name))
            }
            b'0'..=b'9' => self.read_number()?,
            b'"' | b'\'' => self.read_string(byte)?,
            b'[' => match self.long_bracket_level() {
                Some(level) => Token::Str(self.read_long_string(level)?),
                None => {
                    self.position += 1;
                    Token::LeftBracket
                }
            },
            b'.' => {
                if self.peek_at(1) == Some(b'.') {
                    if self.peek_at(2) == Some(b'.') {
                        self.position += 3;
                        Token::Ellipsis
                    } else {
                        self.position += 2;
                        Token::Concat
                    }
                } else if self.peek_at(1).is_some_and(|next| next.is_ascii_digit()) {
                    self.read_number()?
                } else {
                    self.position += 1;
                    Token::Dot
                }
            }
            // `!` is the original server's spelling of `not` (and `!=` of `~=`).
            b'!' => {
                if self.peek_at(1) == Some(b'=') {
                    self.position += 2;
                    Token::NotEqual
                } else {
                    self.position += 1;
                    Token::Not
                }
            }
            b'=' | b'~' | b'<' | b'>' => {
                let followed_by_equal = self.peek_at(1) == Some(b'=');
                self.position += if followed_by_equal { 2 } else { 1 };
                match (byte, followed_by_equal) {
                    (b'=', true) => Token::Equal,
                    (b'=', false) => Token::Assign,
                    (b'~', true) => Token::NotEqual,
                    (b'~', false) => return Err(self.error("unexpected symbol near '~'")),
                    (b'<', true) => Token::LessEqual,
                    (b'<', false) => Token::Less,
                    (b'>', true) => Token::GreaterEqual,
                    _ => Token::Greater,
                }
            }
            _ => {
                self.position += 1;
                match byte {
                    b'+' => Token::Plus,
                    b'-' => Token::Minus,
                    b'*' => Token::Star,
                    b'/' => Token::Slash,
                    b'%' => Token::Percent,
                    b'^' => Token::Caret,
                    b'#' => Token::Hash,
                    b'(' => Token::LeftParen,
                    b')' => Token::RightParen,
                    b'{' => Token::LeftBrace,
                    b'}' => Token::RightBrace,
                    b']' => Token::RightBracket,
                    b';' => Token::Semicolon,
                    b':' => Token::Colon,
                    b',' => Token::Comma,
                    other => return Err(self.error(&format!("unexpected symbol near '{}'", other as char))),
                }
            }
        };
        Ok(Spanned { token, line })
    }

    /// At `[`: the number of `=` of a long bracket (`[[` is level 0), if one starts here.
    fn long_bracket_level(&self) -> Option<usize> {
        if self.peek() != Some(b'[') {
            return None;
        }
        let mut level = 0;
        while self.peek_at(1 + level) == Some(b'=') {
            level += 1;
        }
        (self.peek_at(1 + level) == Some(b'[')).then_some(level)
    }

    fn read_long_string(&mut self, level: usize) -> Result<Vec<u8>, LuaError> {
        self.position += level + 2;
        // A line break right after the opening bracket is not part of the string.
        if self.peek() == Some(b'\r') {
            self.position += 1;
        }
        if self.peek() == Some(b'\n') {
            self.line += 1;
            self.position += 1;
        }
        let mut text = Vec::new();
        loop {
            match self.peek() {
                None => return Err(self.error("unfinished long string")),
                Some(b']') => {
                    let mut closing = 0;
                    while self.peek_at(1 + closing) == Some(b'=') {
                        closing += 1;
                    }
                    if closing == level && self.peek_at(1 + closing) == Some(b']') {
                        self.position += level + 2;
                        return Ok(text);
                    }
                    text.push(b']');
                    self.position += 1;
                }
                Some(byte) => {
                    if byte == b'\n' {
                        self.line += 1;
                    }
                    text.push(byte);
                    self.position += 1;
                }
            }
        }
    }

    fn read_string(&mut self, quote: u8) -> Result<Token, LuaError> {
        self.position += 1;
        let mut text = Vec::new();
        loop {
            let Some(byte) = self.peek() else { return Err(self.error("unfinished string")) };
            self.position += 1;
            match byte {
                _ if byte == quote => return Ok(Token::Str(text)),
                b'\n' => return Err(self.error("unfinished string")),
                b'\\' => {
                    let Some(escaped) = self.peek() else { return Err(self.error("unfinished string")) };
                    self.position += 1;
                    match escaped {
                        b'n' => text.push(b'\n'),
                        b't' => text.push(b'\t'),
                        b'r' => text.push(b'\r'),
                        b'a' => text.push(7),
                        b'b' => text.push(8),
                        b'f' => text.push(12),
                        b'v' => text.push(11),
                        b'\n' => {
                            self.line += 1;
                            text.push(b'\n');
                        }
                        b'0'..=b'9' => {
                            // Up to three decimal digits.
                            let mut value = u32::from(escaped - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(digit @ b'0'..=b'9') => {
                                        value = value * 10 + u32::from(digit - b'0');
                                        self.position += 1;
                                    }
                                    _ => break,
                                }
                            }
                            if value > 255 {
                                return Err(self.error("escape sequence too large"));
                            }
                            text.push(value as u8);
                        }
                        other => text.push(other),
                    }
                }
                other => text.push(other),
            }
        }
    }

    fn read_number(&mut self) -> Result<Token, LuaError> {
        let start = self.position;
        // Hexadecimal.
        if self.peek() == Some(b'0') && matches!(self.peek_at(1), Some(b'x' | b'X')) {
            self.position += 2;
            let digits_start = self.position;
            while self.peek().is_some_and(|byte| byte.is_ascii_hexdigit()) {
                self.position += 1;
            }
            let digits = std::str::from_utf8(&self.source[digits_start..self.position]).unwrap_or("");
            return u64::from_str_radix(digits, 16).map(|value| Token::Number(value as f64)).map_err(|_| self.error("malformed number"));
        }
        while self.peek().is_some_and(|byte| byte.is_ascii_digit() || byte == b'.') {
            self.position += 1;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.position += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.position += 1;
            }
            while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                self.position += 1;
            }
        }
        let text = std::str::from_utf8(&self.source[start..self.position]).unwrap_or("");
        text.parse::<f64>().map(Token::Number).map_err(|_| self.error(&format!("malformed number near '{text}'")))
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/lua/lexer.rs"]
mod tests;
