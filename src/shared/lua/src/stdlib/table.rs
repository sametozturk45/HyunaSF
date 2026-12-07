//! The `table` library.

use super::{Arguments, one};
use crate::error::LuaError;
use crate::interpreter::Lua;
use crate::value::*;

pub(super) fn open(lua: &Lua) {
    let library = lua.library_table("table");
    let register = |name: &str, function: Value| library.borrow_mut().set(Value::string(name), function);

    register("getn", lua.native_values("getn", |_, arguments| one(Value::Number(Arguments::new("getn", &arguments).table(0)?.borrow().length() as f64))));
    register("setn", lua.native_values("setn", |_, _| Ok(Vec::new())));
    register("maxn", lua.native_values("maxn", |_, arguments| {
        let table = Arguments::new("maxn", &arguments).table(0)?;
        let mut largest = 0.0f64;
        let mut key = Value::Nil;
        while let Ok(Some((next_key, _))) = table.borrow().next(&key) {
            if let Value::Number(number) = next_key {
                largest = largest.max(number);
            }
            key = next_key;
        }
        one(Value::Number(largest))
    }));
    register("insert", lua.native_values("insert", |_, arguments| {
        let args = Arguments::new("insert", &arguments);
        let table = args.table(0)?;
        let length = table.borrow().length() as i64;
        match arguments.len() {
            2 => table.borrow_mut().push(arguments[1].clone()),
            3 => {
                let position = args.integer(1)?;
                // Shift the tail up by one.
                let mut table = table.borrow_mut();
                let mut index = length + 1;
                while index > position {
                    let moved = table.get(&Value::Number((index - 1) as f64));
                    table.set(Value::Number(index as f64), moved);
                    index -= 1;
                }
                table.set(Value::Number(position as f64), arguments[2].clone());
            }
            _ => return Err(LuaError::runtime("wrong number of arguments to 'insert'")),
        }
        Ok(Vec::new())
    }));
    register("remove", lua.native_values("remove", |_, arguments| {
        let args = Arguments::new("remove", &arguments);
        let table = args.table(0)?;
        let length = table.borrow().length() as i64;
        let position = args.optional_integer(1, length)?;
        if length == 0 || position < 1 || position > length {
            return one(Value::Nil);
        }
        let mut table = table.borrow_mut();
        let removed = table.get(&Value::Number(position as f64));
        for index in position..length {
            let moved = table.get(&Value::Number((index + 1) as f64));
            table.set(Value::Number(index as f64), moved);
        }
        table.set(Value::Number(length as f64), Value::Nil);
        one(removed)
    }));
    register("concat", lua.native_values("concat", |_, arguments| {
        let args = Arguments::new("concat", &arguments);
        let table = args.table(0)?;
        let separator = if args.is_none_or_nil(1) { Default::default() } else { args.string(1)? };
        let first = args.optional_integer(2, 1)?;
        let last = if args.is_none_or_nil(3) { table.borrow().length() as i64 } else { args.integer(3)? };
        let mut output = Vec::new();
        for index in first..=last {
            let value = table.borrow().get(&Value::Number(index as f64));
            let text = value.to_text().ok_or_else(|| LuaError::runtime(format!("invalid value (at index {index}) in table for 'concat'")))?;
            output.extend_from_slice(&text);
            if index < last {
                output.extend_from_slice(&separator);
            }
        }
        one(Value::string(output))
    }));
    register("sort", lua.native_async("sort", |lua, arguments| {
        Box::pin(async move {
            let args = Arguments::new("sort", &arguments);
            let table = args.table(0)?;
            let comparator = if args.is_none_or_nil(1) { None } else { Some(args.function(1)?.clone()) };
            let length = table.borrow().length();
            let mut values: Vec<Value> = (1..=length).map(|index| table.borrow().get(&Value::Number(index as f64))).collect();
            merge_sort(lua, &mut values, comparator.as_ref()).await?;
            let mut table = table.borrow_mut();
            for (index, value) in values.into_iter().enumerate() {
                table.set(Value::Number((index + 1) as f64), value);
            }
            Ok(Vec::new())
        })
    }));
    register("foreach", lua.native_async("foreach", |lua, arguments| {
        Box::pin(async move {
            let args = Arguments::new("foreach", &arguments);
            let table = args.table(0)?;
            let function = args.function(1)?.clone();
            let mut key = Value::Nil;
            loop {
                let next = table.borrow().next(&key);
                let Ok(Some((next_key, value))) = next else { return Ok(Vec::new()) };
                let result = lua.call_value(&function, vec![next_key.clone(), value]).await?;
                if let Some(first) = result.into_iter().next().filter(|value| !value.is_nil()) {
                    return one(first);
                }
                key = next_key;
            }
        })
    }));
    register("foreachi", lua.native_async("foreachi", |lua, arguments| {
        Box::pin(async move {
            let args = Arguments::new("foreachi", &arguments);
            let table = args.table(0)?;
            let function = args.function(1)?.clone();
            let length = table.borrow().length();
            for index in 1..=length {
                let value = table.borrow().get(&Value::Number(index as f64));
                let result = lua.call_value(&function, vec![Value::Number(index as f64), value]).await?;
                if let Some(first) = result.into_iter().next().filter(|value| !value.is_nil()) {
                    return one(first);
                }
            }
            Ok(Vec::new())
        })
    }));
}

/// `comparator(a, b)` or `a < b`.
async fn is_less(lua: &Lua, comparator: Option<&Value>, left: &Value, right: &Value) -> Result<bool, LuaError> {
    match comparator {
        Some(function) => Ok(lua.call_value(function, vec![left.clone(), right.clone()]).await?.first().is_some_and(Value::is_truthy)),
        None => lua.less_than(left, right).await,
    }
}

/// A stable merge sort whose comparisons can run scripts (so it cannot use the standard library sort).
async fn merge_sort(lua: &Lua, values: &mut Vec<Value>, comparator: Option<&Value>) -> Result<(), LuaError> {
    let length = values.len();
    let mut buffer = values.clone();
    let mut width = 1;
    while width < length {
        let mut start = 0;
        while start < length {
            let middle = (start + width).min(length);
            let end = (start + 2 * width).min(length);
            let (mut left, mut right, mut out) = (start, middle, start);
            while left < middle && right < end {
                // Take from the right only when it is strictly smaller, so equal elements keep their order.
                if is_less(lua, comparator, &values[right], &values[left]).await? {
                    buffer[out] = values[right].clone();
                    right += 1;
                } else {
                    buffer[out] = values[left].clone();
                    left += 1;
                }
                out += 1;
            }
            while left < middle {
                buffer[out] = values[left].clone();
                left += 1;
                out += 1;
            }
            while right < end {
                buffer[out] = values[right].clone();
                right += 1;
                out += 1;
            }
            start += 2 * width;
        }
        std::mem::swap(values, &mut buffer);
        width *= 2;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/lua/stdlib/table.rs"]
mod tests;
