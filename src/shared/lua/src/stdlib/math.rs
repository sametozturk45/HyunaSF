//! The `math` library.

use super::{Arguments, one};
use crate::interpreter::Lua;
use crate::value::*;

type UnaryFunction = fn(f64) -> f64;
type BinaryFunction = fn(f64, f64) -> f64;

pub(super) fn open(lua: &Lua) {
    let library = lua.library_table("math");
    let register = |name: &str, function: Value| library.borrow_mut().set(Value::string(name), function);

    // Functions of one number.
    let unary: [(&str, UnaryFunction); 16] = [
        ("abs", f64::abs),
        ("ceil", f64::ceil),
        ("floor", f64::floor),
        ("sqrt", f64::sqrt),
        ("sin", f64::sin),
        ("cos", f64::cos),
        ("tan", f64::tan),
        ("asin", f64::asin),
        ("acos", f64::acos),
        ("atan", f64::atan),
        ("exp", f64::exp),
        ("log", f64::ln),
        ("log10", f64::log10),
        ("deg", f64::to_degrees),
        ("rad", f64::to_radians),
        ("sinh", f64::sinh),
    ];
    for (name, function) in unary {
        register(name, lua.native_values(name, move |_, arguments| one(Value::Number(function(Arguments::new(name, &arguments).number(0)?)))));
    }
    let binary: [(&str, BinaryFunction); 5] = [("atan2", f64::atan2), ("pow", f64::powf), ("fmod", |a, b| a % b), ("mod", |a, b| a % b), ("ldexp", |a, b| a * 2f64.powf(b))];
    for (name, function) in binary {
        register(name, lua.native_values(name, move |_, arguments| {
            let args = Arguments::new(name, &arguments);
            one(Value::Number(function(args.number(0)?, args.number(1)?)))
        }));
    }
    register("modf", lua.native_values("modf", |_, arguments| {
        let number = Arguments::new("modf", &arguments).number(0)?;
        Ok(vec![Value::Number(number.trunc()), Value::Number(number.fract())])
    }));
    register("max", lua.native_values("max", |_, arguments| fold_numbers("max", &arguments, f64::max)));
    register("min", lua.native_values("min", |_, arguments| fold_numbers("min", &arguments, f64::min)));
    register("random", lua.native_values("random", |_, arguments| {
        let args = Arguments::new("random", &arguments);
        Ok(vec![Value::Number(match arguments.len() {
            0 => fastrand::f64(),
            1 => {
                let upper = args.integer(0)?;
                if upper < 1 {
                    return Err(args.invalid(0, "interval is empty"));
                }
                fastrand::i64(1..=upper) as f64
            }
            _ => {
                let (lower, upper) = (args.integer(0)?, args.integer(1)?);
                if lower > upper {
                    return Err(args.invalid(1, "interval is empty"));
                }
                fastrand::i64(lower..=upper) as f64
            }
        })])
    }));
    register("randomseed", lua.native_values("randomseed", |_, arguments| {
        fastrand::seed(Arguments::new("randomseed", &arguments).number(0)? as u64);
        Ok(Vec::new())
    }));
    register("pi", Value::Number(std::f64::consts::PI));
    register("huge", Value::Number(f64::INFINITY));
}

fn fold_numbers(name: &str, arguments: &[Value], combine: fn(f64, f64) -> f64) -> Result<Vec<Value>, crate::error::LuaError> {
    let args = Arguments::new(name, arguments);
    let mut result = args.number(0)?;
    for index in 1..arguments.len() {
        result = combine(result, args.number(index)?);
    }
    one(Value::Number(result))
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/lua/stdlib/math.rs"]
mod tests;
