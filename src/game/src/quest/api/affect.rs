//! The `affect` functions of the quest API (original `questlua_affect.cpp`): timed bonuses a quest gives as a reward.

use std::cell::RefCell;
use std::rc::Rc;

use hyunasf_lua::{Lua, LuaError, Value};

use crate::affects::{Affect, AFFECT_QUEST};
use crate::equipment::point_of_item_apply;

use super::super::context::QuestContext;
use super::super::native_names::define;
use super::super::player_link::ConnectionRequest;
use super::with_player;

pub fn register(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    // affect.add(apply, value, seconds): a bonus for a while. While one on the same point runs, nothing happens.
    // The original looked for the running one by the apply number although it stores the point number, so it never
    // found it (or found another one); what it meant is done here.
    let add_context = Rc::clone(context);
    define(
        lua,
        "affect.add",
        lua.native_values("affect.add", move |_, arguments| {
            let (Some(Value::Number(apply)), Some(Value::Number(value)), Some(Value::Number(seconds))) = (arguments.first(), arguments.get(1), arguments.get(2)) else {
                tracing::warn!("QUEST affect.add: invalid argument");
                return Ok(Vec::new());
            };
            // A bonus the game does not know yet stops the script instead of rewarding nothing.
            let point = point_of_item_apply(*apply as u8).ok_or_else(|| LuaError::runtime(format!("affect.add: apply {apply} is not supported yet")))?;
            // No time at all counts as one second (original `AddAffect`).
            let seconds = if *seconds as i32 == 0 { 1 } else { *seconds as i32 };
            let affect = Affect::plain(AFFECT_QUEST, point as u8, *value as i32, seconds);
            with_player(&add_context, move |access| {
                if let Some(packets) = access.character.add_affect(affect) {
                    access.packets.extend(packets);
                    access.requests.push(ConnectionRequest::AffectsChanged);
                }
            })?;
            Ok(Vec::new())
        }),
    );
}
