//! Unit tests of `src/shared/lua/src/lexer.rs`; compiled into that module as its `tests` child.

use super::*;

fn kinds(source: &str) -> Vec<Token> {
    tokenize(source.as_bytes(), "test").unwrap().into_iter().map(|spanned| spanned.token).collect()
}

#[test]
fn names_numbers_strings_and_operators() {
    assert_eq!(
        kinds("x = 1.5e2 .. 'a\\n\\65' ~= .5"),
        [Token::Name("x".into()), Token::Assign, Token::Number(150.0), Token::Concat, Token::Str(b"a\nA".to_vec()), Token::NotEqual, Token::Number(0.5), Token::Eof]
    );
    assert_eq!(kinds("0x1F ... a.b")[0], Token::Number(31.0));
}

#[test]
fn comments_and_long_strings() {
    let tokens = kinds("-- line\n--[[ block\n over lines ]] a [==[x]]y]==] --[=[ z ]=]");
    assert_eq!(tokens, [Token::Name("a".into()), Token::Str(b"x]]y".to_vec()), Token::Eof]);
}

#[test]
fn the_original_servers_spellings_are_accepted() {
    assert_eq!(kinds("for begin !a != b"), [Token::For, Token::Do, Token::Not, Token::Name("a".into()), Token::NotEqual, Token::Name("b".into()), Token::Eof]);
}

#[test]
fn lines_are_counted() {
    let tokens = tokenize(b"a\n\nb", "test").unwrap();
    assert_eq!((tokens[0].line, tokens[1].line), (1, 3));
}

#[test]
fn broken_input_is_an_error() {
    assert!(tokenize(b"'open", "test").is_err());
    assert!(tokenize(b"a ~ b", "test").is_err());
}
