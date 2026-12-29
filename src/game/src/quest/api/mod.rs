//! The functions quest scripts call (original `questlua_*.cpp`), grouped by namespace.
//!
//! Every group registers its functions under their dotted names (`pc.getqf`). The original lists all the names it
//! offers in `quest/quest_functions`; names that are not written yet get a stub that stops the script with a
//! clear message, so a missing function never fails silently.

use std::cell::RefCell;
use std::rc::Rc;

use hyunasf_lua::{format_number, Lua, Value};

use super::engine::QuestPaths;
use super::native_names;
use super::context::QuestContext;
use super::world_settings::WorldSettings;

mod affect;
mod dialogue;
mod dragon_soul;
mod messages;
mod globals;
mod item;
mod party;
mod player;
mod target;
mod timers;
mod world;

/// Puts every host function into the state: the written ones, then a stub for every name of the list the original
/// offers that is still missing.
pub fn register(lua: &Lua, paths: &QuestPaths, settings: &Rc<RefCell<WorldSettings>>, context: &Rc<RefCell<QuestContext>>) {
    register_written_functions(lua, paths, settings, context);
    register_stubs_for_unwritten_functions(lua, paths);
}

/// The functions that really do something. Every group of functions is listed here and nowhere else.
fn register_written_functions(lua: &Lua, paths: &QuestPaths, settings: &Rc<RefCell<WorldSettings>>, context: &Rc<RefCell<QuestContext>>) {
    globals::register(lua, paths, settings);
    affect::register(lua, context);
    dialogue::register(lua, context);
    dragon_soul::register(lua, context);
    item::register(lua, context);
    messages::register(lua, context);
    party::register(lua, context);
    player::register(lua, context);
    target::register(lua, context);
    timers::register(lua, context);
    world::register(lua, context);
}

/// The names of all written quest functions (`say`, `pc.getqf`, ...), sorted. Meant for tools that compare the
/// written functions with what the quest scripts call; it builds a throwaway state, so it does not need the quest files.
pub fn written_function_names() -> Vec<String> {
    let lua = Lua::new();
    let paths = QuestPaths { locale_directory: std::path::PathBuf::new() };
    register_written_functions(&lua, &paths, &Rc::default(), &Rc::new(RefCell::new(QuestContext::new())));
    let mut names = Vec::new();
    let globals = lua.globals();
    let mut key = Value::Nil;
    loop {
        let next = globals.borrow().next(&key);
        let Ok(Some((name, value))) = next else { break };
        let name_text = name.to_text().map(|text| String::from_utf8_lossy(&text).into_owned()).unwrap_or_default();
        match &value {
            Value::Native(_) => names.push(name_text.clone()),
            Value::Table(members) => {
                let mut member_key = Value::Nil;
                loop {
                    let next_member = members.borrow().next(&member_key);
                    let Ok(Some((member_name, member_value))) = next_member else { break };
                    if let (Some(member_text), Value::Native(_)) = (member_name.to_text(), &member_value) {
                        names.push(format!("{name_text}.{}", String::from_utf8_lossy(&member_text)));
                    }
                    member_key = member_name;
                }
            }
            _ => {}
        }
        key = name;
    }
    names.sort();
    names
}

/// For every name of `quest_functions` that has no implementation yet.
fn register_stubs_for_unwritten_functions(lua: &Lua, paths: &QuestPaths) {
    let Ok(list) = std::fs::read_to_string(paths.quest_directory().join("quest_functions")) else { return };
    for name in list.lines().map(str::trim).filter(|name| !name.is_empty()) {
        if !native_names::is_defined(lua, name) {
            native_names::define(lua, name, native_names::not_implemented(lua, name));
        }
    }
}

/// The text of a string argument, or empty.
pub(crate) fn text_argument(arguments: &[Value], position: usize) -> String {
    arguments.get(position).and_then(Value::to_text).map(|text| String::from_utf8_lossy(&text).into_owned()).unwrap_or_default()
}

/// The number of a numeric argument, or 0 (the original reads a missing number as 0).
pub(crate) fn number_argument(arguments: &[Value], position: usize) -> f64 {
    arguments.get(position).and_then(Value::to_number).unwrap_or(0.0)
}

/// The text of `say`-like arguments: strings as they are, numbers like `%.14g` followed by a newline (a quirk
/// of the original), everything else skipped.
pub(crate) fn combine_text(arguments: &[Value]) -> Vec<u8> {
    let mut text = Vec::new();
    for argument in arguments {
        match argument {
            Value::Str(bytes) => text.extend_from_slice(bytes),
            Value::Number(number) => {
                text.extend_from_slice(format_number(*number).as_bytes());
                text.push(b'\n');
            }
            _ => {}
        }
    }
    text
}


/// Runs `task` on the player of the running script (the connection of the player does the work; see `PlayerLink`).
pub(crate) fn with_player<R: Send + 'static>(context: &Rc<RefCell<QuestContext>>, task: impl FnOnce(&mut super::player_link::PlayerAccess<'_>) -> R + Send + 'static) -> Result<R, hyunasf_lua::LuaError> {
    // The borrow must end before waiting for the connection.
    let (link, quest) = (context.borrow().link.clone(), context.borrow().current_quest.clone());
    let link = link.ok_or_else(|| hyunasf_lua::LuaError::runtime("this quest function needs a player"))?;
    link.run(move |access| {
        access.quest = Some(quest);
        task(access)
    }).ok_or_else(|| hyunasf_lua::LuaError::runtime("the player left the game"))
}

#[cfg(test)]
#[path = "../../../../../tests/unit/game/quest/api/mod.rs"]
mod tests;
