//! The `item` functions of the quest API (original `questlua_item.cpp`): what a script of an item event (use, take,
//! pick up) asks about the item it works on, and does to it.

use std::cell::RefCell;
use std::rc::Rc;

use hyunasf_lua::{Lua, LuaError, Value};

use super::super::context::{QuestContext, QuestItem};
use super::super::native_names::define;
use super::{number_argument, with_player};
use crate::inventory;

/// The item of the running event, or an error that stops the script.
fn current_item(context: &Rc<RefCell<QuestContext>>) -> Result<QuestItem, LuaError> {
    context.borrow().item.clone().ok_or_else(|| LuaError::runtime("this quest function needs an item"))
}

/// Defines `item.<name>()` functions that answer a number read from the item.
fn define_number(lua: &Lua, context: &Rc<RefCell<QuestContext>>, names: &[&'static str], read: fn(&QuestItem) -> f64) {
    for &name in names {
        let item_context = Rc::clone(context);
        define(lua, name, lua.native_values(name, move |_, _| Ok(vec![Value::Number(read(&current_item(&item_context)?))])));
    }
}


pub fn register(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    define_number(lua, context, &["item.get_vnum"], |item| f64::from(item.vnum));
    define_number(lua, context, &["item.get_count"], |item| f64::from(item.count));
    define_number(lua, context, &["item.get_type"], |item| f64::from(item.kind));
    define_number(lua, context, &["item.get_sub_type"], |item| f64::from(item.sub_type));
    define_number(lua, context, &["item.get_size"], |item| f64::from(item.size));
    define_number(lua, context, &["item.get_cell"], |item| item.cell.map_or(-1.0, f64::from));

    let name_context = Rc::clone(context);
    define(lua, "item.get_name", lua.native_values("item.get_name", move |_, _| Ok(vec![Value::string(current_item(&name_context)?.name)])));

    // item.get_socket(index) / item.get_value(index): the sockets of the item, the values of its table entry.
    let socket_context = Rc::clone(context);
    define(
        lua,
        "item.get_socket",
        lua.native_values("item.get_socket", move |_, arguments| {
            let index = number_argument(&arguments, 0) as usize;
            Ok(vec![Value::Number(current_item(&socket_context)?.sockets.get(index).map_or(0.0, |socket| f64::from(*socket)))])
        }),
    );
    let value_context = Rc::clone(context);
    define(
        lua,
        "item.get_value",
        lua.native_values("item.get_value", move |_, arguments| {
            let index = number_argument(&arguments, 0) as usize;
            Ok(vec![Value::Number(current_item(&value_context)?.values.get(index).map_or(0.0, |value| f64::from(*value)))])
        }),
    );

    // item.remove(): the item is used up (takes it out of the inventory for good).
    let remove_context = Rc::clone(context);
    define(
        lua,
        "item.remove",
        lua.native_values("item.remove", move |_, _| {
            let Some(cell) = current_item(&remove_context)?.cell else { return Ok(Vec::new()) };
            with_player(&remove_context, move |access| {
                let change = access.character.destroy_item(&inventory::client_cell((inventory::WINDOW_INVENTORY, cell)));
                access.merge_item_change(change);
            })?;
            Ok(Vec::new())
        }),
    );

    // item.set_count(count): changes the size of the stack (0 or less removes it).
    let count_context = Rc::clone(context);
    define(
        lua,
        "item.set_count",
        lua.native_values("item.set_count", move |_, arguments| {
            let count = number_argument(&arguments, 0).max(0.0) as u32;
            let Some(cell) = current_item(&count_context)?.cell else { return Ok(Vec::new()) };
            with_player(&count_context, move |access| {
                let tables = access.tables.clone();
                let change = access.character.set_item_count(cell, count, tables.as_deref());
                access.merge_item_change(change);
            })?;
            if let Some(item) = count_context.borrow_mut().item.as_mut() {
                item.count = count;
            }
            Ok(Vec::new())
        }),
    );
}
