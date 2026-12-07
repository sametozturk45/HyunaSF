//! Base functions: `print`, `type`, `pairs`, `pcall`, `setmetatable`, `loadstring`...

use std::rc::Rc;

use super::{Arguments, one};
use crate::error::LuaError;
use crate::interpreter::Lua;
use crate::value::*;

pub(super) fn open(lua: &Lua) {
    lua.set_global("_G", Value::Table(lua.globals()));
    lua.set_global("_VERSION", Value::string("Lua 5.0"));

    lua.set_global("print", lua.native_async("print", |lua, arguments| {
        Box::pin(async move {
            let mut line = Vec::new();
            for (position, value) in arguments.iter().enumerate() {
                if position > 0 {
                    line.push(b'\t');
                }
                line.extend_from_slice(&lua.to_display_text(value).await?);
            }
            println!("{}", String::from_utf8_lossy(&line));
            Ok(Vec::new())
        })
    }));
    lua.set_global("type", lua.native_values("type", |_, arguments| one(Value::string(Arguments::new("type", &arguments).any(0)?.type_name()))));
    lua.set_global("tostring", lua.native_async("tostring", |lua, arguments| {
        Box::pin(async move {
            let value = Arguments::new("tostring", &arguments).any(0)?.clone();
            one(Value::Str(lua.to_display_text(&value).await?))
        })
    }));
    lua.set_global("tonumber", lua.native_values("tonumber", |_, arguments| {
        let args = Arguments::new("tonumber", &arguments);
        let base = args.optional_integer(1, 10)?;
        if base == 10 {
            return one(args.any(0)?.to_number().map_or(Value::Nil, Value::Number));
        }
        if !(2..=36).contains(&base) {
            return Err(args.invalid(1, "base out of range"));
        }
        let text = args.string(0)?;
        let text = String::from_utf8_lossy(&text).trim().to_lowercase();
        one(i64::from_str_radix(&text, base as u32).map_or(Value::Nil, |value| Value::Number(value as f64)))
    }));

    // Iteration.
    let next = lua.native_values("next", |_, arguments| {
        let args = Arguments::new("next", &arguments);
        let table = args.table(0)?;
        let result = table.borrow().next(&args.value(1));
        match result {
            Ok(Some((key, value))) => Ok(vec![key, value]),
            Ok(None) => one(Value::Nil),
            Err(_) => Err(LuaError::runtime("invalid key to 'next'")),
        }
    });
    lua.set_global("next", next.clone());
    lua.set_global("pairs", lua.native_values("pairs", move |_, arguments| {
        let table = Arguments::new("pairs", &arguments).table(0)?;
        Ok(vec![next.clone(), Value::Table(table), Value::Nil])
    }));
    let ipairs_step = lua.native_values("ipairs_iterator", |_, arguments| {
        let args = Arguments::new("ipairs", &arguments);
        let table = args.table(0)?;
        let index = args.number(1)? + 1.0;
        let value = table.borrow().get(&Value::Number(index));
        if value.is_nil() { one(Value::Nil) } else { Ok(vec![Value::Number(index), value]) }
    });
    lua.set_global("ipairs", lua.native_values("ipairs", move |_, arguments| {
        let table = Arguments::new("ipairs", &arguments).table(0)?;
        Ok(vec![ipairs_step.clone(), Value::Table(table), Value::Number(0.0)])
    }));

    // Raw access and metatables.
    lua.set_global("rawget", lua.native_values("rawget", |_, arguments| {
        let args = Arguments::new("rawget", &arguments);
        one(args.table(0)?.borrow().get(&args.value(1)))
    }));
    lua.set_global("rawset", lua.native_values("rawset", |_, arguments| {
        let args = Arguments::new("rawset", &arguments);
        let table = args.table(0)?;
        let key = args.value(1);
        if key.is_nil() {
            return Err(LuaError::runtime("table index is nil"));
        }
        table.borrow_mut().set(key, args.value(2));
        one(Value::Table(table))
    }));
    lua.set_global("rawequal", lua.native_values("rawequal", |_, arguments| {
        let args = Arguments::new("rawequal", &arguments);
        one(Value::Bool(args.any(0)?.raw_equals(args.any(1)?)))
    }));
    lua.set_global("setmetatable", lua.native_values("setmetatable", |_, arguments| {
        let args = Arguments::new("setmetatable", &arguments);
        let table = args.table(0)?;
        match args.value(1) {
            Value::Nil => table.borrow_mut().metatable = None,
            Value::Table(metatable) => table.borrow_mut().metatable = Some(metatable),
            _ => return Err(args.invalid(1, "nil or table expected")),
        }
        one(Value::Table(table))
    }));
    lua.set_global("getmetatable", lua.native_values("getmetatable", |lua, arguments| {
        let value = Arguments::new("getmetatable", &arguments).any(0)?.clone();
        let metatable = match &value {
            Value::Table(table) => table.borrow().metatable.clone(),
            Value::Str(_) => lua.string_metatable(),
            _ => None,
        };
        one(metatable.map_or(Value::Nil, Value::Table))
    }));

    // Errors.
    lua.set_global("assert", lua.native_values("assert", |_, arguments| {
        let args = Arguments::new("assert", &arguments);
        if args.any(0)?.is_truthy() {
            return Ok(arguments);
        }
        let message = if args.is_none_or_nil(1) { Value::string("assertion failed!") } else { args.value(1) };
        Err(LuaError::from_value(message))
    }));
    lua.set_global("error", lua.native_values("error", |_, arguments| Err(LuaError::from_value(arguments.into_iter().next().unwrap_or(Value::Nil)))));
    lua.set_global("pcall", lua.native_async("pcall", |lua, mut arguments| {
        Box::pin(async move {
            if arguments.is_empty() {
                return Err(LuaError::runtime("bad argument #1 to 'pcall' (value expected)"));
            }
            let function = arguments.remove(0);
            Ok(match lua.call_value(&function, arguments).await {
                Ok(values) => std::iter::once(Value::Bool(true)).chain(values).collect(),
                Err(error) => vec![Value::Bool(false), error.value().clone()],
            })
        })
    }));
    lua.set_global("xpcall", lua.native_async("xpcall", |lua, arguments| {
        Box::pin(async move {
            let args = Arguments::new("xpcall", &arguments);
            let function = args.any(0)?.clone();
            let handler = args.any(1)?.clone();
            Ok(match lua.call_value(&function, Vec::new()).await {
                Ok(values) => std::iter::once(Value::Bool(true)).chain(values).collect(),
                Err(error) => {
                    let handled = lua.call_value(&handler, vec![error.value().clone()]).await?;
                    std::iter::once(Value::Bool(false)).chain(handled).collect()
                }
            })
        })
    }));

    // Varargs.
    lua.set_global("unpack", lua.native_values("unpack", |_, arguments| {
        let args = Arguments::new("unpack", &arguments);
        let table = args.table(0)?;
        let first = args.optional_integer(1, 1)?;
        let last = if args.is_none_or_nil(2) { table.borrow().length() as i64 } else { args.integer(2)? };
        if last - first >= 1_000_000 {
            return Err(LuaError::runtime("too many results to unpack"));
        }
        Ok((first..=last).map(|index| table.borrow().get(&Value::Number(index as f64))).collect())
    }));
    lua.set_global("select", lua.native_values("select", |_, arguments| {
        let args = Arguments::new("select", &arguments);
        if let Some(Value::Str(text)) = arguments.first()
            && text.as_ref() == b"#" {
                return one(Value::Number((arguments.len() - 1) as f64));
            }
        let index = args.integer(0)?;
        let count = arguments.len() as i64 - 1;
        let start = if index < 0 { count + index } else { index - 1 };
        if start < 0 {
            return Err(args.invalid(0, "index out of range"));
        }
        Ok(arguments.into_iter().skip(1 + start as usize).collect())
    }));

    // Loading code.
    lua.set_global("loadstring", lua.native_values("loadstring", |lua, arguments| {
        let args = Arguments::new("loadstring", &arguments);
        let source = args.string(0)?;
        let name = if args.is_none_or_nil(1) { String::from_utf8_lossy(&source).lines().next().unwrap_or("").chars().take(40).collect::<String>() } else { String::from_utf8_lossy(&args.string(1)?).into_owned() };
        match lua.load(&source, &name) {
            Ok(function) => one(function),
            Err(error) => Ok(vec![Value::Nil, error.value().clone()]),
        }
    }));
    lua.set_global("dofile", lua.native_async("dofile", |lua, arguments| {
        Box::pin(async move {
            let path = String::from_utf8_lossy(&Arguments::new("dofile", &arguments).string(0)?).into_owned();
            let source = std::fs::read(&path).map_err(|error| LuaError::runtime(format!("cannot open {path}: {error}")))?;
            let function = lua.load(&source, &path)?;
            lua.call_value(&function, Vec::new()).await
        })
    }));
    lua.set_global("setfenv", lua.native_values("setfenv", |_, arguments| {
        let args = Arguments::new("setfenv", &arguments);
        let environment = args.table(1)?;
        match args.any(0)? {
            Value::Function(closure) => {
                *closure.environment.borrow_mut() = environment;
                one(arguments[0].clone())
            }
            _ => Err(args.invalid(0, "function expected")),
        }
    }));
    lua.set_global("getfenv", lua.native_values("getfenv", |lua, arguments| match arguments.first() {
        Some(Value::Function(closure)) => one(Value::Table(Rc::clone(&closure.environment.borrow()))),
        _ => one(Value::Table(lua.globals())),
    }));
    lua.set_global("collectgarbage", lua.native_values("collectgarbage", |_, _| one(Value::Number(0.0))));
}

impl Lua {
    /// `tostring`: honours `__tostring`.
    pub(crate) async fn to_display_text(&self, value: &Value) -> Result<Rc<[u8]>, LuaError> {
        if let Some(handler) = self.metamethod(value, "__tostring") {
            let results = self.call_value(&handler, vec![value.clone()]).await?;
            return match results.into_iter().next() {
                Some(Value::Str(text)) => Ok(text),
                _ => Err(LuaError::runtime("'__tostring' must return a string")),
            };
        }
        Ok(match value {
            Value::Nil => Rc::from(&b"nil"[..]),
            Value::Bool(true) => Rc::from(&b"true"[..]),
            Value::Bool(false) => Rc::from(&b"false"[..]),
            Value::Number(number) => Rc::from(format_number(*number).as_bytes()),
            Value::Str(text) => Rc::clone(text),
            other => Rc::from(format!("{other:?}").as_bytes()),
        })
    }
}
