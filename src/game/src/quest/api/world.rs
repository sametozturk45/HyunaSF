//! The `npc`, `game`, `target`, `horse` and quest list functions of the quest API that only need simple answers
//! for now (original `questlua_npc.cpp`, `questlua_game.cpp`, `questlua_target.cpp`, `questlua_horse.cpp`,
//! `questlua_quest.cpp`). Functions that need systems not ported yet answer what a player without that system would
//! get (no horse, no event flags set); each of them is listed here so it is easy to find and replace.

use std::cell::RefCell;
use std::rc::Rc;

use hyunasf_lua::{Lua, Value};

use super::super::context::QuestContext;
use super::super::native_names::define;
use super::super::player_link::ConnectionRequest;
use super::{number_argument, with_player};
use crate::chat;
use crate::safebox::StorageKind;

pub fn register(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    // The NPC the player clicked.
    for name in ["npc.get_race", "npc.getrace"] {
        let npc_context = Rc::clone(context);
        define(lua, name, lua.native_values(name, move |_, _| Ok(vec![Value::Number(f64::from(npc_context.borrow().npc_vnum))])));
    }
    let empire_context = Rc::clone(context);
    define(lua, "npc.get_empire", lua.native_values("npc.get_empire", move |_, _| Ok(vec![Value::Number(f64::from(empire_context.borrow().npc_empire))])));

    // npc.open_shop([shop vnum]): the shop window of the NPC (or of the shop with that vnum) opens for the player.
    let shop_context = Rc::clone(context);
    define(
        lua,
        "npc.open_shop",
        lua.native_values("npc.open_shop", move |_, arguments| {
            let shop_vnum = arguments.first().and_then(Value::to_number).map(|vnum| vnum as u32).filter(|vnum| *vnum != 0);
            let (vid, npc_vnum, link) = {
                let context = shop_context.borrow();
                (context.npc_vid, context.npc_vnum, context.link.clone())
            };
            if let Some(link) = link {
                link.post(move |access| access.requests.push(ConnectionRequest::OpenShop { vid, npc_vnum, shop_vnum }));
            }
            Ok(Vec::new())
        }),
    );

    // npc.is_pc(): the character a script talks about is never a player (kills are of monsters; player kills wait for PvP).
    define(lua, "npc.is_pc", lua.native_values("npc.is_pc", |_, _| Ok(vec![Value::Bool(false)])));

    // Locking an NPC keeps others from talking to it meanwhile; the dialogue here is per player, so nothing to do.
    for name in ["npc.lock", "npc.unlock"] {
        define(lua, name, lua.native_values(name, |_, _| Ok(vec![Value::Bool(true)])));
    }

    // get_time / get_global_time: the server clock in unix seconds.
    for name in ["get_time", "get_global_time"] {
        define(
            lua,
            name,
            lua.native_values(name, |_, _| {
                let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs());
                Ok(vec![Value::Number(seconds as f64)])
            }),
        );
    }

    // char_log(...): an audit log line of the original; nothing reads it here.
    define(lua, "char_log", lua.native_values("char_log", |_, _| Ok(Vec::new())));
    // is_test_server(): always false. This server has no test server mode (user decision, 2026-12-20: no behaviour
    // may depend on one); the scripts use it to show developer shortcuts.
    define(lua, "is_test_server", lua.native_values("is_test_server", |_, _| Ok(vec![Value::Bool(false)])));
    // number(first, last): a random whole number between the two, both included.
    define(
        lua,
        "number",
        lua.native_values("number", |_, arguments| {
            let (Some(Value::Number(first)), Some(Value::Number(last))) = (arguments.first(), arguments.get(1)) else { return Ok(vec![Value::Number(0.0)]) };
            let (low, high) = ((*first as i32).min(*last as i32), (*first as i32).max(*last as i32));
            Ok(vec![Value::Number(f64::from(fastrand::i32(low..=high)))])
        }),
    );
    // game.open_safebox() / game.open_mall(): the client asks for the password and opens the storage with it.
    for (name, kind) in [("game.open_safebox", StorageKind::Safebox), ("game.open_mall", StorageKind::Mall)] {
        let storage_context = Rc::clone(context);
        define(
            lua,
            name,
            lua.native_values(name, move |_, _| {
                with_player(&storage_context, move |access| access.packets.push(chat::chat_packet(chat::CHAT_TYPE_COMMAND, 0, 0, kind.password_prompt())))?;
                Ok(Vec::new())
            }),
        );
    }
    // game.set_safebox_level(pages): the account owns a safebox from now on. The size is only kept in the database, what
    // the window shows depends on the player (see `crate::safebox`).
    let size_context = Rc::clone(context);
    define(
        lua,
        "game.set_safebox_level",
        lua.native_values("game.set_safebox_level", move |_, arguments| {
            let size = number_argument(&arguments, 0) as u8;
            with_player(&size_context, move |access| access.requests.push(ConnectionRequest::SetSafeboxSize { size }))?;
            Ok(Vec::new())
        }),
    );
    // Event flags live in the db service; none is set until they are ported.
    define(lua, "game.get_event_flag", lua.native_values("game.get_event_flag", |_, _| Ok(vec![Value::Number(0.0)])));

    // No horses yet: a character has none, so it can be neither mounted nor dead.
    define(lua, "horse.get_level", lua.native_values("horse.get_level", |_, _| Ok(vec![Value::Number(0.0)])));
    define(lua, "horse.get_grade", lua.native_values("horse.get_grade", |_, _| Ok(vec![Value::Number(0.0)])));
    define(lua, "horse.is_dead", lua.native_values("horse.is_dead", |_, _| Ok(vec![Value::Bool(false)])));
    define(lua, "horse.set_level", lua.native_values("horse.set_level", |_, _| Ok(Vec::new())));
    define(lua, "horse.unride", lua.native_values("horse.unride", |_, _| Ok(Vec::new())));

}
