//! The dialogue functions of the quest API: `say`, `raw_script`, `set_skin`, `q.yield`, `q.setstate`...
//! (original `questlua_global.cpp` and `questlua_quest.cpp`).
//!
//! A dialogue page is text with `[TAG ...]` markup that is collected in the quest context while the script
//! runs. When the script suspends (`select`, `wait`, `input`...) or ends, the runtime sends the page.

use std::cell::RefCell;
use std::rc::Rc;

use hyunasf_lua::{Lua, LuaError, NativeReturn, Value};

use super::super::context::QuestContext;
use super::super::registry::START_STATE_INDEX;
use super::super::native_names::define;
use super::combine_text;

pub fn register(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    // say(...): a line of the page.
    let page = Rc::clone(context);
    define(
        lua,
        "say",
        lua.native_values("say", move |_, arguments| {
            let mut context = page.borrow_mut();
            context.script.extend(combine_text(&arguments));
            context.script.extend_from_slice(b"[ENTER]");
            Ok(Vec::new())
        }),
    );

    // raw_script(...): markup for the page, without a line break.
    let page = Rc::clone(context);
    define(
        lua,
        "raw_script",
        lua.native_values("raw_script", move |_, arguments| {
            page.borrow_mut().script.extend(combine_text(&arguments));
            Ok(Vec::new())
        }),
    );

    // set_skin(skin) / setskin(skin): how the client draws the window.
    for name in ["set_skin", "setskin"] {
        let skin_context = Rc::clone(context);
        define(
            lua,
            name,
            lua.native_values(name, move |_, arguments| {
                match arguments.last() {
                    Some(Value::Number(skin)) => skin_context.borrow_mut().skin = skin.round() as i32,
                    _ => tracing::warn!("QUEST wrong skin index"),
                }
                Ok(Vec::new())
            }),
        );
    }

    // q.yield(kind, ...): suspends the script; the runtime reads `kind` ("select", "wait", "input", ...) and answers later.
    define(lua, "q.yield", lua.native("q.yield", |_, arguments| Ok(NativeReturn::Yield(arguments))));

    // q.setstate(name): the quest moves to another state when the script is over (`q.set_state` and the global
    // `set_state` are the same function).
    for name in ["q.setstate", "q.set_state", "set_state"] {
    let state_context = Rc::clone(context);
    define(
        lua,
        name,
        lua.native_values(name, move |_, arguments| {
            let Some(name) = arguments.last().and_then(Value::to_text) else {
                tracing::warn!("QUEST state name is empty");
                return Ok(Vec::new());
            };
            let name = String::from_utf8_lossy(&name).into_owned();
            let mut context = state_context.borrow_mut();
            let state = context.registry.quest_index(&context.current_quest).and_then(|quest| context.registry.state_index(quest, &name));
            match state {
                Some(state) => context.current_state = state,
                None => return Err(LuaError::runtime(format!("quest {} has no state {name}", context.current_quest))),
            }
            Ok(Vec::new())
        }),
    );
    }

    // set_quest_state(quest, state): moves any quest to a state (original `_set_quest_state`). For the running quest it
    // is `set_state`; another quest changes when the running script ends, with its `leave`, `enter` and letter
    // scripts (original `PC::SetQuestState` -> `DoQuestStateChange`). As in the original a quest that does not exist
    // is only logged (the patrol starter quest names a `levelup` quest the tree does not have), and a state the quest
    // does not have counts as its start state (`GetQuestStateIndex` reads nil as 0).
    let quest_state_context = Rc::clone(context);
    define(
        lua,
        "set_quest_state",
        lua.native_values("set_quest_state", move |_, arguments| {
            let (Some(quest), Some(state)) = (arguments.first().and_then(Value::to_text), arguments.get(1).and_then(Value::to_text)) else { return Ok(Vec::new()) };
            let (quest, state) = (String::from_utf8_lossy(&quest).into_owned(), String::from_utf8_lossy(&state).into_owned());
            let mut context = quest_state_context.borrow_mut();
            let Some(quest_index) = context.registry.quest_index(&quest) else {
                tracing::warn!(quest, state, "QUEST wrong quest state file: set_quest_state names a quest that does not exist");
                return Ok(Vec::new());
            };
            let state_index = context.registry.state_index(quest_index, &state).unwrap_or_else(|| {
                tracing::warn!(quest, state, "QUEST set_quest_state names a state the quest does not have: its start state counts");
                START_STATE_INDEX
            });
            if quest == context.current_quest {
                context.current_state = state_index;
            } else {
                context.state_changes.push((quest, state_index));
            }
            Ok(Vec::new())
        }),
    );

    // get_quest_state(quest): the state number the player is in for a quest, 0 for the start (original
    // `_get_quest_state`: the `<quest>.__status` flag).
    let get_state_context = Rc::clone(context);
    define(
        lua,
        "get_quest_state",
        lua.native_values("get_quest_state", move |_, arguments| {
            let Some(quest) = arguments.first().and_then(Value::to_text) else { return Ok(Vec::new()) };
            let flag = format!("{}.__status", String::from_utf8_lossy(&quest));
            let state = super::with_player(&get_state_context, move |access| access.character.quests.flag(&flag))?;
            Ok(vec![Value::Number(f64::from(state))])
        }),
    );

    // q.no_send(): the page built so far is dropped instead of sent.
    let no_send_context = Rc::clone(context);
    define(
        lua,
        "q.no_send",
        lua.native_values("q.no_send", move |_, _| {
            no_send_context.borrow_mut().no_send = true;
            Ok(Vec::new())
        }),
    );

    let name_context = Rc::clone(context);
    define(lua, "q.getcurrentquestname", lua.native_values("q.getcurrentquestname", move |_, _| Ok(vec![Value::string(&name_context.borrow().current_quest)])));

    let index_context = Rc::clone(context);
    define(
        lua,
        "q.getcurrentquestindex",
        lua.native_values("q.getcurrentquestindex", move |_, _| {
            let context = index_context.borrow();
            Ok(vec![Value::Number(f64::from(context.registry.quest_index(&context.current_quest).unwrap_or(0)))])
        }),
    );

    register_quest_list(lua, context);
}

/// `q.start`, `q.done`, `q.set_title`, clock, counter, icon: what the quest shows in the quest list of the client.
fn register_quest_list(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    let begin_context = Rc::clone(context);
    define(lua, "q.start", lua.native_values("q.start", move |_, _| {
        begin_context.borrow_mut().presentation.begin();
        Ok(Vec::new())
    }));
    let finish_context = Rc::clone(context);
    define(lua, "q.done", lua.native_values("q.done", move |_, _| {
        finish_context.borrow_mut().presentation.finish();
        Ok(Vec::new())
    }));

    // Functions taking the last argument as text.
    type TextSetter = fn(&mut super::super::quest_info::QuestPresentation, &str);
    let text_setters: [(&'static str, TextSetter); 4] = [
        ("q.set_title", |quest, text| quest.set_title(text)),
        ("q.set_clock_name", |quest, text| quest.set_clock_name(text)),
        ("q.set_counter_name", |quest, text| quest.set_counter_name(text)),
        ("q.set_icon", |quest, text| quest.set_icon_file(text)),
    ];
    for (name, setter) in text_setters {
        let text_context = Rc::clone(context);
        define(lua, name, lua.native_values(name, move |_, arguments| {
            if let Some(text) = arguments.last().and_then(Value::to_text) {
                setter(&mut text_context.borrow_mut().presentation, &String::from_utf8_lossy(&text));
            }
            Ok(Vec::new())
        }));
    }

    // Functions taking the last argument as a number (rounded).
    type NumberSetter = fn(&mut super::super::quest_info::QuestPresentation, i32);
    let number_setters: [(&'static str, NumberSetter); 2] = [
        ("q.set_clock_value", |quest, value| quest.set_clock_value(value)),
        ("q.set_counter_value", |quest, value| quest.set_counter_value(value)),
    ];
    for (name, setter) in number_setters {
        let number_context = Rc::clone(context);
        define(lua, name, lua.native_values(name, move |_, arguments| {
            if let Some(Value::Number(value)) = arguments.last() {
                setter(&mut number_context.borrow_mut().presentation, value.round() as i32);
            }
            Ok(Vec::new())
        }));
    }
}
