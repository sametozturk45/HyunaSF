//! Tests of the core language (no standard library: results come back as return values).

use crate::{Lua, ResumeOutcome, Value};

fn run(source: &str) -> Vec<Value> {
    let lua = Lua::new();
    let function = lua.load(source.as_bytes(), "test").unwrap_or_else(|error| panic!("{error}"));
    lua.call(&function, Vec::new()).unwrap_or_else(|error| panic!("{error}"))
}

fn run_error(source: &str) -> String {
    let lua = Lua::new();
    // Small limit: the tests run on a small thread stack.
    lua.set_call_depth_limit(20);
    let function = lua.load(source.as_bytes(), "test").unwrap();
    lua.call(&function, Vec::new()).unwrap_err().to_string()
}

fn numbers(values: &[Value]) -> Vec<f64> {
    values.iter().map(|value| value.to_number().expect("a number")).collect()
}

#[test]
fn arithmetic_and_precedence() {
    assert_eq!(numbers(&run("return 1 + 2 * 3, 2 ^ 3 ^ 2, 7 % 3, -2 ^ 2, 10 / 4, -7 % 3")), [7.0, 512.0, 1.0, -4.0, 2.5, 2.0]);
}

#[test]
fn strings_are_concatenated_and_coerced() {
    let result = run("return 'a' .. 1 .. 2, '10' + 5, 1 .. ''");
    assert_eq!(result[0].to_text().unwrap().as_ref(), b"a12");
    assert_eq!(result[1].to_number(), Some(15.0));
    assert_eq!(result[2].to_text().unwrap().as_ref(), b"1");
}

#[test]
fn locals_control_flow_and_loops() {
    let source = "
        local total = 0
        for i = 1, 10 do total = total + i end
        local n = 0
        while true do n = n + 1 if n >= 5 then break end end
        local r = 0
        repeat local k = r + 1  r = k until k >= 3
        if total > 100 then return 0 elseif total == 55 then return total, n, r else return -1 end";
    assert_eq!(numbers(&run(source)), [55.0, 5.0, 3.0]);
    assert_eq!(numbers(&run("local s = 0 for i = 10, 1, -3 do s = s + i end return s")), [22.0]);
}

#[test]
fn closures_keep_their_own_variables() {
    let source = "
        local function counter() local n = 0 return function() n = n + 1 return n end end
        local a, b = counter(), counter()
        a() a()
        local fs = {}
        for i = 1, 3 do fs[i] = function() return i end end
        return a(), b(), fs[1](), fs[3]()";
    assert_eq!(numbers(&run(source)), [3.0, 1.0, 1.0, 3.0]);
}

#[test]
fn tables_methods_and_varargs() {
    let source = "
        local t = {10, 20, 30, x = 1, ['y z'] = 2}
        local obj = {value = 5}
        function obj:add(n) return self.value + n end
        function sum(...) local s = 0 for i = 1, arg.n do s = s + arg[i] end return s, ... end
        return #t, t[2], t.x, t['y z'], obj:add(3), sum(1, 2, 3)";
    assert_eq!(numbers(&run(source)), [3.0, 20.0, 1.0, 2.0, 8.0, 6.0, 1.0, 2.0, 3.0]);
}

#[test]
fn multiple_assignment_and_multiple_results() {
    let source = "
        local function two() return 1, 2 end
        local a, b, c = two()
        local x, y = 1
        local t = {two(), two()}
        local p, q = (two())
        a, b = b, a
        return a, b, c == nil, y == nil, #t, q == nil";
    let result = run(source);
    assert_eq!(numbers(&result[..2]), [2.0, 1.0]);
    assert!(matches!(result[2], Value::Bool(true)) && matches!(result[3], Value::Bool(true)) && matches!(result[5], Value::Bool(true)));
    assert_eq!(result[4].to_number(), Some(3.0));
}

#[test]
fn metatables_index_newindex_call_and_operators() {
    let source = "
        local log = {}
        local proxy = setmeta and 0
        local base = {greeting = 7}
        local derived = {}
        derived.__index = base
        local obj = setmetatable({}, derived)
        local function add(a, b) return 100 end
        local v = setmetatable({}, {__add = add, __call = function(self, x) return x * 2 end,
                                    __index = function(t, k) return k .. '!' end})
        return obj.greeting, (v + 1), v(21), v.name";
    let lua = Lua::new();
    lua.set_global(
        "setmetatable",
        lua.native_values("setmetatable", |_, arguments| {
            if let (Some(Value::Table(table)), Some(Value::Table(metatable))) = (arguments.first(), arguments.get(1)) {
                table.borrow_mut().metatable = Some(metatable.clone());
            }
            Ok(vec![arguments[0].clone()])
        }),
    );
    let function = lua.load(source.as_bytes(), "test").unwrap();
    let result = lua.call(&function, Vec::new()).unwrap();
    assert_eq!(result[0].to_number(), Some(7.0));
    assert_eq!(result[1].to_number(), Some(100.0));
    assert_eq!(result[2].to_number(), Some(42.0));
    assert_eq!(result[3].to_text().unwrap().as_ref(), b"name!");
}

#[test]
fn errors_name_the_place_and_the_variable() {
    assert_eq!(run_error("local x = nil\nreturn x.y"), "test:2: attempt to index a nil value");
    assert_eq!(run_error("return missing.field"), "test:1: attempt to index a nil value (global 'missing')");
    assert_eq!(run_error("missing()"), "test:1: attempt to call a nil value (global 'missing')");
    assert_eq!(run_error("return 1 + {}"), "test:1: attempt to perform arithmetic on a table value");
    assert_eq!(run_error("return 1 < 'x'"), "test:1: attempt to compare number with string");
    assert_eq!(run_error("local function f() return f() end return f()"), "stack overflow");
}

#[test]
fn a_thread_can_yield_and_be_resumed() {
    let lua = Lua::new();
    lua.set_global("yield", lua.native("yield", |_, arguments| Ok(crate::NativeReturn::Yield(arguments))));
    let function = lua.load(b"local a = yield(1, 2) local b = yield(a + 1) return a + b", "test").unwrap();
    let thread = lua.spawn(&function);
    let ResumeOutcome::Yielded(first) = lua.resume(&thread, vec![]).unwrap() else { panic!("expected a yield") };
    assert_eq!(numbers(&first), [1.0, 2.0]);
    let ResumeOutcome::Yielded(second) = lua.resume(&thread, vec![Value::Number(10.0)]).unwrap() else { panic!("expected a yield") };
    assert_eq!(numbers(&second), [11.0]);
    let ResumeOutcome::Finished(done) = lua.resume(&thread, vec![Value::Number(5.0)]).unwrap() else { panic!("expected the end") };
    assert_eq!(numbers(&done), [15.0]);
    assert!(lua.resume(&thread, vec![]).is_err(), "a dead thread cannot be resumed");
}

#[test]
fn yields_work_deep_inside_calls_and_loops() {
    let lua = Lua::new();
    lua.set_global("yield", lua.native("yield", |_, arguments| Ok(crate::NativeReturn::Yield(arguments))));
    let source = "
        local function ask(n) return yield(n) end
        local total = 0
        for i = 1, 3 do total = total + ask(i) end
        return total";
    let function = lua.load(source.as_bytes(), "test").unwrap();
    let thread = lua.spawn(&function);
    let mut outcome = lua.resume(&thread, vec![]).unwrap();
    let mut answer = 100.0;
    while let ResumeOutcome::Yielded(_) = outcome {
        outcome = lua.resume(&thread, vec![Value::Number(answer)]).unwrap();
        answer += 100.0;
    }
    let ResumeOutcome::Finished(done) = outcome else { unreachable!() };
    assert_eq!(numbers(&done), [600.0]);
}
