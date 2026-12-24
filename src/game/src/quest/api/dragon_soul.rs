//! `ds.*`: the alchemist (original `questlua_dragonsoul.cpp`).

use std::cell::RefCell;
use std::rc::Rc;

use hyunasf_lua::{Lua, Value};

use super::super::context::QuestContext;
use super::super::native_names::define;
use super::super::player_link::ConnectionRequest;
use super::with_player;

pub(super) fn register(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    // ds.open_refine_window(): the refine window opens on the client.
    let window_context = Rc::clone(context);
    define(
        lua,
        "ds.open_refine_window",
        lua.native_values("ds.open_refine_window", move |_, _| {
            with_player(&window_context, |access| access.requests.push(ConnectionRequest::OpenDragonSoulRefine))?;
            Ok(Vec::new())
        }),
    );

    // ds.give_qualification(): the mark that the player finished the quest of the alchemist.
    let qualification_context = Rc::clone(context);
    define(
        lua,
        "ds.give_qualification",
        lua.native_values("ds.give_qualification", move |_, _| {
            with_player(&qualification_context, |access| {
                let packets = access.character.qualify_for_alchemy();
                access.packets.extend(packets);
            })?;
            Ok(Vec::new())
        }),
    );

    // ds.is_qualified(): 1 for everybody. This build needs no qualification (original `ENABLE_NO_DSS_QUALIFICATION`).
    define(lua, "ds.is_qualified", lua.native_values("ds.is_qualified", |_, _| Ok(vec![Value::Number(1.0)])));
}
