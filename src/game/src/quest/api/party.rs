//! The `party` functions of the quest API (original `questlua_party.cpp`): what a script asks of the party of the player.
//!
//! Not written yet, because no script of the tree calls them: `setqf` and `is_map_member_flag_lt` (they reach into the
//! quests of the other members), `give_buff`, `clear_ready`, the cinematics, `leave_party` and `delete_party`;
//! `is_in_dungeon` comes with the dungeons.

use std::cell::RefCell;
use std::rc::Rc;

use hyunasf_lua::{Lua, LuaError, Value};

use super::super::context::QuestContext;
use super::super::native_names::define;
use super::super::player_link::PlayerAccess;
use super::player::Reading;
use super::{combine_text, number_argument, text_argument, with_player};
use crate::chat;
use crate::party::PartyRegistry;

/// What the original answers for the leader of a player without a party.
const NO_LEADER: f64 = -1.0;
/// What the original answers for the levels of a party that is not there.
const LEVEL_WITHOUT_PARTY: u8 = 1;

/// Runs `task` on the parties, with the character id of the player.
fn with_parties<R: Send + 'static>(context: &Rc<RefCell<QuestContext>>, task: impl FnOnce(&mut PartyRegistry, u32) -> R + Send + 'static) -> Result<R, LuaError> {
    let answer = with_player(context, move |access| {
        let parties = access.parties.as_ref()?;
        Some(task(&mut parties.lock().expect("parties poisoned"), access.character.player_id()))
    })?;
    answer.ok_or_else(|| LuaError::runtime("this quest function needs the parties"))
}

/// Defines a function that answers with one value.
fn define_getter(lua: &Lua, context: &Rc<RefCell<QuestContext>>, name: &'static str, read: fn(&PartyRegistry, u32) -> Reading) {
    let context = Rc::clone(context);
    define(lua, name, lua.native_values(name, move |_, _| Ok(vec![with_parties(&context, move |parties, player_id| read(parties, player_id))?.into_value()])));
}

/// The members on this core read a line that nobody says.
fn tell_members(access: &PlayerAccess<'_>, kind: u8, text: &[u8]) {
    let (Some(parties), Some(world)) = (&access.parties, &access.world) else { return };
    let line = parties.lock().expect("parties poisoned").say(access.character.player_id(), &chat::chat_packet_bytes(kind, 0, 0, text));
    if let Some((_, outcome)) = line {
        world.deliver(outcome.deliveries);
    }
}

pub fn register(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    define_getter(lua, context, "party.is_party", |parties, player_id| Reading::Flag(parties.is_member(player_id)));
    define_getter(lua, context, "party.is_leader", |parties, player_id| Reading::Flag(parties.leader_of(player_id) == Some(player_id)));
    define_getter(lua, context, "party.get_leader_pid", |parties, player_id| Reading::Number(parties.leader_of(player_id).map_or(NO_LEADER, f64::from)));
    define_getter(lua, context, "party.get_near_count", |parties, player_id| Reading::Number(parties.near_count_of(player_id) as f64));
    define_getter(lua, context, "party.get_min_level", |parties, player_id| Reading::Number(f64::from(parties.level_range_of(player_id).map_or(LEVEL_WITHOUT_PARTY, |(lowest, _)| lowest))));
    define_getter(lua, context, "party.get_max_level", |parties, player_id| Reading::Number(f64::from(parties.level_range_of(player_id).map_or(LEVEL_WITHOUT_PARTY, |(_, highest)| highest))));

    // party.get_member_pids(): the members on the map of the player, as many values as there are; none without a party.
    let members_context = Rc::clone(context);
    define(
        lua,
        "party.get_member_pids",
        lua.native_values("party.get_member_pids", move |_, _| {
            let members = with_player(&members_context, |access| {
                let (x, y, _) = access.character.position();
                let map_index = access.regions.map_index_at(x, y);
                let parties = access.parties.as_ref()?;
                Some(parties.lock().expect("parties poisoned").members_on_map(access.character.player_id(), map_index))
            })?;
            Ok(members.unwrap_or_default().into_iter().map(|player_id| Value::Number(f64::from(player_id))).collect())
        }),
    );

    // party.chat(...), party.syschat(...): a line for every member on this core.
    for (name, kind) in [("party.chat", chat::CHAT_TYPE_TALKING), ("party.syschat", chat::CHAT_TYPE_INFO)] {
        let chat_context = Rc::clone(context);
        define(
            lua,
            name,
            lua.native_values(name, move |_, arguments| {
                let text = combine_text(&arguments);
                with_player(&chat_context, move |access| tell_members(access, kind, &text))?;
                Ok(Vec::new())
            }),
        );
    }

    // party.setf(name, value), party.getf(name): a number the party keeps while it lasts.
    let set_context = Rc::clone(context);
    define(
        lua,
        "party.setf",
        lua.native_values("party.setf", move |_, arguments| {
            let (name, value) = (text_argument(&arguments, 0), number_argument(&arguments, 1) as i32);
            with_parties(&set_context, move |parties, player_id| parties.set_quest_flag(player_id, name, value))?;
            Ok(Vec::new())
        }),
    );
    let get_context = Rc::clone(context);
    define(
        lua,
        "party.getf",
        lua.native_values("party.getf", move |_, arguments| {
            let name = text_argument(&arguments, 0);
            Ok(vec![Value::Number(f64::from(with_parties(&get_context, move |parties, player_id| parties.quest_flag(player_id, &name))?))])
        }),
    );
}
