//! `timer`, `loop_timer`, `cleartimer` (original `questlua_global.cpp`): the script only says what it wants; the
//! runtime owns the clock and applies the requests when the turn ends.

use std::cell::RefCell;
use std::rc::Rc;

use hyunasf_lua::{Lua, Value};

use super::super::context::QuestContext;
use super::super::native_names::define;
use super::super::timers::TimerRequest;
use super::text_argument;

pub fn register(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    // timer(seconds) or timer(name, seconds): one-time. loop_timer(name, seconds): repeats.
    for (function_name, looping) in [("timer", false), ("loop_timer", true)] {
        let timer_context = Rc::clone(context);
        define(
            lua,
            function_name,
            lua.native_values(function_name, move |_, arguments| {
                let (name, seconds) = match arguments.as_slice() {
                    [Value::Number(seconds)] if !looping => (String::new(), *seconds),
                    [_, Value::Number(seconds)] => (text_argument(&arguments, 0), *seconds),
                    _ => {
                        tracing::warn!(function = function_name, "QUEST set_timer argument count wrong");
                        return Ok(Vec::new());
                    }
                };
                timer_context.borrow_mut().timer_requests.push(TimerRequest::Set { name, seconds, looping });
                Ok(Vec::new())
            }),
        );
    }

    let clear_context = Rc::clone(context);
    define(
        lua,
        "cleartimer",
        lua.native_values("cleartimer", move |_, arguments| {
            clear_context.borrow_mut().timer_requests.push(TimerRequest::Clear { name: text_argument(&arguments, 0) });
            Ok(Vec::new())
        }),
    );
}
