//! Small helpers over the server's own Lua lexer (`hyunasf_lua::tokenize`), shared by the quest analyses.
//!
//! The tools use the same lexer as the server, so the dialect (`begin`, `!`, `!=`) never parses differently here and
//! there. These helpers only add what static analysis needs: reading names and dotted name chains.

use hyunasf_lua::{Spanned, Token};

use crate::formats::latin1::decode_latin1;

/// Splits `source` into tokens with the server's lexer. The error text names `chunk_name` and the line.
pub fn tokenize_script(source: &[u8], chunk_name: &str) -> Result<Vec<Spanned>, String> {
    hyunasf_lua::tokenize(source, chunk_name).map_err(|error| error.to_string())
}

/// The identifier of a name token.
pub fn name_of(spanned: &Spanned) -> Option<&str> {
    match &spanned.token {
        Token::Name(name) => Some(name),
        _ => None,
    }
}

/// Whether the token at `index` is `token`.
pub fn token_is(tokens: &[Spanned], index: usize, token: &Token) -> bool {
    tokens.get(index).is_some_and(|spanned| &spanned.token == token)
}

/// Reads the dotted chain `a.b.c` starting at the name token `start`; returns it and the index of its last token.
pub fn read_name_chain(tokens: &[Spanned], start: usize) -> Option<(String, usize)> {
    let mut name = name_of(&tokens[start])?.to_string();
    let mut last = start;
    while token_is(tokens, last + 1, &Token::Dot) {
        let Some(member) = tokens.get(last + 2).and_then(name_of) else { break };
        name.push('.');
        name.push_str(member);
        last += 2;
    }
    Some((name, last))
}

/// The spelling of a token.
fn spelling(token: &Token) -> String {
    let word = match token {
        Token::Name(name) => return name.clone(),
        Token::Str(text) => return format!("\"{}\"", decode_latin1(text)),
        Token::Number(number) => return hyunasf_lua::Value::Number(*number).to_text().map(|text| decode_latin1(&text)).unwrap_or_default(),
        Token::And => "and",
        Token::Break => "break",
        Token::Do => "do",
        Token::Else => "else",
        Token::ElseIf => "elseif",
        Token::End => "end",
        Token::False => "false",
        Token::For => "for",
        Token::Function => "function",
        Token::If => "if",
        Token::In => "in",
        Token::Local => "local",
        Token::Nil => "nil",
        Token::Not => "not",
        Token::Or => "or",
        Token::Repeat => "repeat",
        Token::Return => "return",
        Token::Then => "then",
        Token::True => "true",
        Token::Until => "until",
        Token::While => "while",
        Token::Plus => "+",
        Token::Minus => "-",
        Token::Star => "*",
        Token::Slash => "/",
        Token::Percent => "%",
        Token::Caret => "^",
        Token::Hash => "#",
        Token::Equal => "==",
        Token::NotEqual => "~=",
        Token::LessEqual => "<=",
        Token::GreaterEqual => ">=",
        Token::Less => "<",
        Token::Greater => ">",
        Token::Assign => "=",
        Token::LeftParen => "(",
        Token::RightParen => ")",
        Token::LeftBrace => "{",
        Token::RightBrace => "}",
        Token::LeftBracket => "[",
        Token::RightBracket => "]",
        Token::Semicolon => ";",
        Token::Colon => ":",
        Token::Comma => ",",
        Token::Dot => ".",
        Token::Concat => "..",
        Token::Ellipsis => "...",
        Token::Eof => "",
    };
    word.to_string()
}

/// Writes tokens as one line of code the way a person spaces it: `pc.count_item(30032) == 0`.
pub fn write_code<'tokens>(tokens: impl IntoIterator<Item = &'tokens Token>) -> String {
    let mut code = String::new();
    let mut previous: Option<&Token> = None;
    for token in tokens.into_iter().filter(|token| **token != Token::Eof) {
        let is_call_or_index = matches!(token, Token::LeftParen | Token::LeftBracket) && matches!(previous, Some(Token::Name(_) | Token::RightParen | Token::RightBracket));
        let joins_left = is_call_or_index || matches!(token, Token::Dot | Token::Colon | Token::Comma | Token::Semicolon | Token::RightParen | Token::RightBracket);
        let joins_right = matches!(previous, None | Some(Token::Dot | Token::Colon | Token::LeftParen | Token::LeftBracket | Token::Hash));
        if !joins_left && !joins_right {
            code.push(' ');
        }
        code.push_str(&spelling(token));
        previous = Some(token);
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chains_are_read() {
        let tokens = tokenize_script(b"pc . getqf ( 1 ) a.b.", "test").unwrap();
        assert_eq!(read_name_chain(&tokens, 0), Some(("pc.getqf".to_string(), 2)));
        assert_eq!(read_name_chain(&tokens, 6), Some(("a.b".to_string(), 8)));
        assert_eq!(read_name_chain(&tokens, 3), None);
    }

    #[test]
    fn code_is_written_readably() {
        let tokens = tokenize_script(b"pc . count_item ( 30032 ) >= 1 and not ( a [ 1 ] == \"x\" ) or f ( ) , - 2", "test").unwrap();
        assert_eq!(write_code(tokens.iter().map(|spanned| &spanned.token)), "pc.count_item(30032) >= 1 and not (a[1] == \"x\") or f(), - 2");
    }

    #[test]
    fn server_dialect_is_accepted() {
        assert!(tokenize_script(b"if ! a != b then begin end end", "test").is_ok());
        assert!(tokenize_script(b"x = \"open", "test").is_err());
    }
}
