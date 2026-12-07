//! Unit tests of `src/shared/lua/src/stdlib/table.rs`; compiled into that module as its `tests` child.

use crate::{Lua, Value};

fn eval(source: &str) -> Vec<Value> {
    let lua = Lua::new();
    lua.open_standard_library();
    let function = lua.load(source.as_bytes(), "test").unwrap_or_else(|error| panic!("{error}"));
    lua.call(&function, Vec::new()).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn insert_remove_concat_and_getn() {
    let result = eval("local t = {} table.insert(t, 'a') table.insert(t, 'c') table.insert(t, 2, 'b') local r = table.remove(t, 1) return table.concat(t, ','), r, table.getn(t), #t");
    assert_eq!(result[0].to_text().unwrap().as_ref(), b"b,c");
    assert_eq!(result[1].to_text().unwrap().as_ref(), b"a");
    assert_eq!((result[2].to_number(), result[3].to_number()), (Some(2.0), Some(2.0)));
}

#[test]
fn sort_orders_with_and_without_a_script_comparator() {
    let result = eval("local t = {5, 2, 9, 1, 7, 3} table.sort(t) local u = {'b', 'c', 'a'} table.sort(u, function(x, y) return x > y end) return table.concat(t, ' '), table.concat(u, '')");
    assert_eq!(result[0].to_text().unwrap().as_ref(), b"1 2 3 5 7 9");
    assert_eq!(result[1].to_text().unwrap().as_ref(), b"cba");
}

#[test]
fn pairs_ipairs_foreach_and_unpack() {
    let result = eval(
        "local t = {10, 20, x = 5}
             local sum = 0 for k, v in pairs(t) do sum = sum + v end
             local isum = 0 for i, v in ipairs(t) do isum = isum + i * v end
             local seen = 0 table.foreach(t, function(k, v) seen = seen + 1 end)
             return sum, isum, seen, select('#', unpack({1, 2, 3})), (select(2, 'a', 'b', 'c'))",
    );
    let numbers: Vec<_> = result.iter().take(4).map(|value| value.to_number().unwrap()).collect();
    assert_eq!(numbers, [35.0, 50.0, 3.0, 3.0]);
    assert_eq!(result[4].to_text().unwrap().as_ref(), b"b");
}
