//! Unit tests of `src/shared/lua/src/stdlib/string.rs`; compiled into that module as its `tests` child.

use crate::{Lua, Value};

fn eval(source: &str) -> Vec<Value> {
    let lua = Lua::new();
    lua.open_standard_library();
    let function = lua.load(source.as_bytes(), "test").unwrap_or_else(|error| panic!("{error}"));
    lua.call(&function, Vec::new()).unwrap_or_else(|error| panic!("{error}"))
}

fn text(value: &Value) -> String {
    String::from_utf8_lossy(&value.to_text().expect("text")).into_owned()
}

#[test]
fn basic_functions_and_methods() {
    let result = eval("return string.len('abc'), ('Hello'):upper(), string.sub('hello', 2, -2), ('x'):rep(3), string.byte('A'), string.char(72, 105), ('abc'):reverse()");
    assert_eq!(result[0].to_number(), Some(3.0));
    assert_eq!([text(&result[1]), text(&result[2]), text(&result[3])], ["HELLO", "ell", "xxx"]);
    assert_eq!(result[4].to_number(), Some(65.0));
    assert_eq!([text(&result[5]), text(&result[6])], ["Hi", "cba"]);
}

#[test]
fn find_match_gmatch_and_gsub() {
    let result = eval(
        "local a, b = string.find('hello world', 'o w')
             local k, v = string.match('key = value', '(%w+)%s*=%s*(%w+)')
             local words = {} for w in string.gmatch('one two  three', '%a+') do words[#words + 1] = w end
             local s, n = string.gsub('hello world', 'o', '0')
             local t = string.gsub('$name is $age', '%$(%w+)', {name = 'Bob', age = 42})
             local u = string.gsub('abc', '%w', function(c) return c:upper() .. '.' end)
             local trimmed = string.gsub('  hi  ', '^%s*(.-)%s*$', '%1')
             return a, b, k, v, #words, words[3], s, n, t, u, trimmed, string.find('a.b', '.', 1, true)",
    );
    assert_eq!([result[0].to_number(), result[1].to_number()], [Some(5.0), Some(7.0)]);
    assert_eq!([text(&result[2]), text(&result[3])], ["key", "value"]);
    assert_eq!(result[4].to_number(), Some(3.0));
    assert_eq!([text(&result[5]), text(&result[6])], ["three", "hell0 w0rld"]);
    assert_eq!(result[7].to_number(), Some(2.0));
    assert_eq!([text(&result[8]), text(&result[9]), text(&result[10])], ["Bob is 42", "A.B.C.", "hi"]);
    assert_eq!(result[11].to_number(), Some(2.0), "plain find of '.'");
}

#[test]
fn format_follows_printf() {
    let result = eval(
        "return string.format('%d|%5d|%-5d|%05d|%+d', 42, 42, 42, 42, 42),
                    string.format('%s|%10s|%-10s|%.2s', 'ab', 'ab', 'ab', 'abc'),
                    string.format('%x %X %o %c %%', 255, 255, 8, 65),
                    string.format('%f %.2f %e %g %g', 1.5, 2.345, 1500, 0.5, 1e20),
                    string.format('%q', 'a\"b'), string.format('[%s]', 12), string.format('%s %s', true, nil)",
    );
    assert_eq!(text(&result[0]), "42|   42|42   |00042|+42");
    assert_eq!(text(&result[1]), "ab|        ab|ab        |ab");
    assert_eq!(text(&result[2]), "ff FF 10 A %");
    assert_eq!(text(&result[3]), "1.500000 2.35 1.500000e+03 0.5 1e+20");
    assert_eq!(text(&result[4]), "\"a\\\"b\"");
    assert_eq!(text(&result[5]), "[12]");
    assert_eq!(text(&result[6]), "true nil");
}
