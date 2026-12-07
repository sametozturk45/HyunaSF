//! Unit tests of `src/shared/lua/src/value.rs`; compiled into that module as its `tests` child.

use super::*;

fn number(value: f64) -> Value {
    Value::Number(value)
}

#[test]
fn array_and_hash_parts_work_together() {
    let mut table = Table::default();
    table.set(number(2.0), Value::string("b"));
    assert_eq!(table.length(), 0, "2 waits in the hash part");
    table.set(number(1.0), Value::string("a"));
    assert_eq!(table.length(), 2, "1 pulled 2 into the array");
    table.set(Value::string("name"), number(5.0));
    assert!(matches!(table.get(&Value::string("name")), Value::Number(5.0)));
    table.set(number(2.0), Value::Nil);
    assert_eq!(table.length(), 1);
}

#[test]
fn next_visits_everything_once_and_survives_clearing() {
    let mut table = Table::default();
    for index in 1..=3 {
        table.push(number(f64::from(index)));
    }
    table.set(Value::string("x"), number(10.0));
    table.set(Value::string("y"), number(20.0));
    let mut seen = 0;
    let mut key = Value::Nil;
    while let Some((next_key, _)) = table.next(&key).unwrap() {
        table.set(next_key.clone(), Value::Nil);
        key = next_key;
        seen += 1;
    }
    assert_eq!(seen, 5);
}

#[test]
fn numbers_print_like_lua() {
    assert_eq!(format_number(3.0), "3");
    assert_eq!(format_number(-0.5), "-0.5");
    assert_eq!(format_number(1.0 / 3.0), "0.33333333333333");
    assert_eq!(format_number(1e100), "1e+100");
    assert_eq!(parse_number(b" 0x10 "), Some(16.0));
    assert_eq!(parse_number(b"1e2"), Some(100.0));
    assert_eq!(parse_number(b"inf"), None);
    assert_eq!(parse_number(b"12abc"), None);
}
