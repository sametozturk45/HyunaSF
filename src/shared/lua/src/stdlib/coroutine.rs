//! The `coroutine` library, on top of the interpreter's threads.

use std::rc::Rc;

use super::{Arguments, one};
use crate::error::LuaError;
use crate::interpreter::Lua;
use crate::thread::{LuaThread, ResumeOutcome};
use crate::value::*;

pub(super) fn open(lua: &Lua) {
    let library = lua.library_table("coroutine");
    let register = |name: &str, function: Value| library.borrow_mut().set(Value::string(name), function);

    register("create", lua.native_values("create", |lua, arguments| {
        let function = Arguments::new("create", &arguments).function(0)?;
        one(Value::Thread(lua.spawn(function)))
    }));
    register("resume", lua.native_values("resume", |lua, mut arguments| {
        let thread = thread_argument("resume", &arguments)?;
        let values = arguments.split_off(1);
        Ok(match lua.resume(&thread, values) {
            Ok(ResumeOutcome::Yielded(values) | ResumeOutcome::Finished(values)) => std::iter::once(Value::Bool(true)).chain(values).collect(),
            Err(error) => vec![Value::Bool(false), error.value().clone()],
        })
    }));
    register("yield", lua.native("yield", |_, arguments| Ok(NativeReturn::Yield(arguments))));
    register("status", lua.native_values("status", |_, arguments| one(Value::string(thread_argument("status", &arguments)?.status().name()))));
    register("running", lua.native_values("running", |lua, _| one(lua.current_thread().map_or(Value::Nil, Value::Thread))));
    register("wrap", lua.native_values("wrap", |lua, arguments| {
        let function = Arguments::new("wrap", &arguments).function(0)?;
        let thread = lua.spawn(function);
        // Like `resume`, but results come back directly and errors are raised.
        one(lua.native_values("wrapped coroutine", move |lua, arguments| match lua.resume(&thread, arguments) {
            Ok(ResumeOutcome::Yielded(values) | ResumeOutcome::Finished(values)) => Ok(values),
            Err(error) => Err(error),
        }))
    }));
}

fn thread_argument(name: &str, arguments: &[Value]) -> Result<Rc<LuaThread>, LuaError> {
    match arguments.first() {
        Some(Value::Thread(thread)) => Ok(Rc::clone(thread)),
        other => Err(LuaError::runtime(format!("bad argument #1 to '{name}' (coroutine expected, got {})", other.map_or("no value", Value::type_name)))),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/unit/shared/lua/stdlib/coroutine.rs"]
mod tests;
