//! Unit tests of `src/shared/lua/src/stdlib/coroutine.rs`; compiled into that module as its `tests` child.

use crate::{Lua, Value};

#[test]
fn coroutines_pass_values_both_ways() {
    let lua = Lua::new();
    lua.open_standard_library();
    let source = b"
            local co = coroutine.create(function(a, b)
                local c = coroutine.yield(a + b)
                local d = coroutine.yield(c * 2)
                return 'done', d
            end)
            local ok1, v1 = coroutine.resume(co, 1, 2)
            local ok2, v2 = coroutine.resume(co, 10)
            local ok3, v3, v4 = coroutine.resume(co, 'x')
            local ok4 = coroutine.resume(co)
            local gen = coroutine.wrap(function() for i = 1, 3 do coroutine.yield(i) end end)
            return v1, v2, v3, v4, coroutine.status(co), ok4, gen() + gen() + gen()";
    let function = lua.load(source, "test").unwrap();
    let result = lua.call(&function, vec![]).unwrap();
    assert_eq!([result[0].to_number(), result[1].to_number()], [Some(3.0), Some(20.0)]);
    assert_eq!(result[2].to_text().unwrap().as_ref(), b"done");
    assert_eq!(result[3].to_text().unwrap().as_ref(), b"x");
    assert_eq!(result[4].to_text().unwrap().as_ref(), b"dead");
    assert!(matches!(result[5], Value::Bool(false)));
    assert_eq!(result[6].to_number(), Some(6.0));
}

#[test]
fn errors_inside_coroutines_and_pcall_are_caught() {
    let lua = Lua::new();
    lua.open_standard_library();
    let source = b"
            local ok, err = pcall(function() error('boom') end)
            local co = coroutine.create(function() local x = nil; return x.field end)
            local ok2, err2 = coroutine.resume(co)
            return ok, err, ok2, err2";
    let function = lua.load(source, "test").unwrap();
    let result = lua.call(&function, vec![]).unwrap();
    assert!(matches!(result[0], Value::Bool(false)) && matches!(result[2], Value::Bool(false)));
    assert_eq!(result[1].to_text().unwrap().as_ref(), b"boom");
    assert!(String::from_utf8_lossy(&result[3].to_text().unwrap()).contains("attempt to index a nil value"));
}
