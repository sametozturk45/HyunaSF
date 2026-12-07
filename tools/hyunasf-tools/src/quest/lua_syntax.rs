//! Small helpers over the server's own Lua lexer (`hyunasf_lua::tokenize`), shared by the quest analyses.
//!
//! The tools use the same lexer as the server, so the dialect (`begin`, `!`, `!=`) never parses differently here and
//! there. These helpers only add what static analysis needs: reading names and dotted name chains.

use hyunasf_lua::{Spanned, Token};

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
    fn server_dialect_is_accepted() {
        assert!(tokenize_script(b"if ! a != b then begin end end", "test").is_ok());
        assert!(tokenize_script(b"x = \"open", "test").is_err());
    }
}
