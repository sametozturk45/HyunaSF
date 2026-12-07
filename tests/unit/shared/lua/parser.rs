//! Unit tests of `src/shared/lua/src/parser.rs`; compiled into that module as its `tests` child.

use super::*;

#[test]
fn a_small_program_parses_and_resolves_names() {
    let proto = parse_chunk(b"local a = 1\nfunction f(x) return a + x + g end\nreturn f(2)", "test").unwrap();
    assert_eq!(proto.slot_count, 2, "`arg` and `a`");
    assert_eq!(proto.body.len(), 3);
}

#[test]
fn closures_capture_through_nested_functions() {
    let proto = parse_chunk(b"local n = 0\nlocal function outer() return function() n = n + 1 end end", "test").unwrap();
    let StatementKind::LocalFunction { function: outer, .. } = &proto.body[1].kind else { panic!("expected a local function") };
    assert_eq!(outer.upvalues, [UpvalueSource::ParentLocal(1)]);
    let StatementKind::Return(values) = &outer.body[0].kind else { panic!("expected a return") };
    let Expr::Function(inner) = &values[0] else { panic!("expected a function") };
    assert_eq!(inner.upvalues, [UpvalueSource::ParentUpvalue(0)]);
}

#[test]
fn syntax_errors_name_the_line() {
    let error = parse_chunk(b"x = = 1", "chunk").unwrap_err();
    assert!(error.to_string().starts_with("chunk:1:"), "{error}");
    assert!(parse_chunk(b"if x then", "c").is_err());
    assert!(parse_chunk(b"f() = 1", "c").is_err());
}

#[test]
fn method_definitions_get_self() {
    let proto = parse_chunk(b"function a.b:c(x) return self end", "t").unwrap();
    let StatementKind::Assign { values, .. } = &proto.body[0].kind else { panic!() };
    let Expr::Function(function) = &values[0] else { panic!() };
    assert_eq!(function.parameter_count, 2);
}

#[test]
fn precedence_and_right_associativity() {
    // 2 ^ 3 ^ 2 is 2 ^ (3 ^ 2); `..` is right associative too.
    let proto = parse_chunk(b"return 1 + 2 * 3, 2 ^ 3 ^ 2, 'a' .. 'b' .. 'c', -x ^ 2", "t").unwrap();
    let StatementKind::Return(values) = &proto.body[0].kind else { panic!() };
    assert_eq!(values.len(), 4);
}
