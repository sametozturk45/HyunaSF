//! Unit tests of `src/game/src/json_text.rs`; compiled into that module as its `tests` child.

use super::*;

fn failure(text: &str) -> (&'static str, usize) {
    let error = JsonValue::parse(text).expect_err("this is no JSON");
    (error.what, error.position)
}

#[test]
fn every_kind_of_value_is_read() {
    let value = JsonValue::parse(" {\"a\": [1, -2.5, 3e2], \"b\" : {\"c\": true, \"d\": null}, \"e\": \"x\"} \n").unwrap();
    assert_eq!(value.member("a"), Some(&JsonValue::List(vec![JsonValue::Number(1.0), JsonValue::Number(-2.5), JsonValue::Number(300.0)])));
    let inner = value.member("b").unwrap();
    assert_eq!((inner.member("c").and_then(JsonValue::as_boolean), inner.member("d"), inner.member("x")), (Some(true), Some(&JsonValue::Null), None));
    assert_eq!(value.member("e").and_then(JsonValue::as_text), Some("x"));
    assert_eq!((JsonValue::parse("[]"), JsonValue::parse("{ }")), (Ok(JsonValue::List(vec![])), Ok(JsonValue::Object(vec![]))));
}

#[test]
fn escapes_become_characters() {
    assert_eq!(JsonValue::parse(r#""a\"\\\/\n\tğ\u011f\ud83d\ude00""#).unwrap().as_text(), Some("a\"\\/\n\tğğ😀"));
    assert_eq!(failure(r#""\ud83d""#).0, "an unknown escape");
    assert_eq!(failure(r#""\q""#), ("an unknown escape", 2));
    assert_eq!(failure(r#""\u12""#).0, "four hexadecimal digits are missing");
}

#[test]
fn of_two_members_with_one_name_the_last_counts() {
    assert_eq!(JsonValue::parse(r#"{"a": 1, "a": 2}"#).unwrap().member("a").and_then(JsonValue::as_whole_number), Some(2));
}

#[test]
fn only_whole_numbers_that_fit_are_whole_numbers() {
    let whole = |text: &str| JsonValue::parse(text).unwrap().as_whole_number();
    assert_eq!((whole("250000"), whole("-7"), whole("1.5"), whole("3000000000"), whole("\"1\"")), (Some(250_000), Some(-7), None, None, None));
}

#[test]
fn a_mistake_is_reported_with_its_place() {
    assert_eq!(failure("[1 2]"), ("a comma is missing", 3));
    assert_eq!(failure("{\"a\" 1}"), ("a colon is missing", 5));
    assert_eq!(failure("{a: 1}"), ("the name of a member is missing", 1));
    assert_eq!(failure("[1,]"), ("a value is missing", 3));
    assert_eq!(failure("[1] x"), ("something follows the value", 4));
    assert_eq!(failure("\"abc"), ("a text does not end", 4));
    assert_eq!(failure("[yes]"), ("an unknown word", 1));
    assert_eq!(failure("[1-2]"), ("a number that cannot be read", 1));
    assert_eq!(failure(""), ("a value is missing", 0));
}

#[test]
fn values_nested_without_end_are_refused() {
    assert_eq!(failure(&"[".repeat(100_000)).0, "the values are nested too deep");
}
