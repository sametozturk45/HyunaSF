//! Messages a script sends to the chat window of the player (original `questlua_global.cpp`: `chat`, `syschat`,
//! `notice`, `big_notice`, `cmdchat`).

use std::cell::RefCell;
use std::rc::Rc;

use hyunasf_lua::Lua;
use hyunasf_lua::Value;

use super::super::context::QuestContext;
use super::super::native_names::define;
use super::combine_text;
use crate::chat;

pub fn register(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    // (function name, chat kind): every one joins its arguments into one line.
    let functions: [(&'static str, u8); 5] = [
        ("chat", chat::CHAT_TYPE_TALKING),
        ("syschat", chat::CHAT_TYPE_INFO),
        ("notice", chat::CHAT_TYPE_NOTICE),
        ("big_notice", chat::CHAT_TYPE_BIG_NOTICE),
        // A command for the client itself (opens windows, sets markers); the client parses the text.
        ("cmdchat", chat::CHAT_TYPE_COMMAND),
    ];
    for (name, kind) in functions {
        let message_context = Rc::clone(context);
        define(
            lua,
            name,
            lua.native_values(name, move |_, arguments| {
                let text = String::from_utf8_lossy(&combine_text(&arguments)).into_owned();
                if let Some(link) = message_context.borrow().link.clone() {
                    link.send_packet(chat::chat_packet(kind, 0, 0, &text));
                }
                Ok(Vec::<Value>::new())
            }),
        );
    }
}
