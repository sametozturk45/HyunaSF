//! The `pc` functions of the quest API (original `questlua_pc.cpp`): what a script asks of, or does to, the player.
//! Each one runs on the connection of the player through the `PlayerLink` of the quest context.

use std::cell::RefCell;
use std::rc::Rc;

use hyunasf_lua::{Lua, Value};

use super::super::context::QuestContext;
use super::super::native_names::define;
use std::sync::Arc;

use hyunasf_protocol::wire::WireCodec;

use crate::equipment;
use crate::inventory::ItemChange;

use super::super::player_link::{ConnectionRequest, PlayerAccess};
use super::{number_argument, text_argument, with_player};

/// Quests whose `pc.set_level` is ignored. The original starter quest lifts every new character to level 5; this
/// server keeps them at level 1 (decision of the project owner, 2026-11-29).
const LEVEL_JUMP_IGNORED_BY_QUESTS: [&str; 1] = ["give_basic_weapon"];


/// What a read of the character gives back (a Lua value cannot cross threads, this can).
pub(super) enum Reading {
    Number(f64),
    Flag(bool),
    Text(String),
}

impl Reading {
    pub(super) fn into_value(self) -> Value {
        match self {
            Reading::Number(number) => Value::Number(number),
            Reading::Flag(flag) => Value::Bool(flag),
            Reading::Text(text) => Value::string(text),
        }
    }
}

/// Defines `pc` functions (all `names` do the same) that answer with one value read from the character.
fn define_getter(lua: &Lua, context: &Rc<RefCell<QuestContext>>, names: &[&'static str], read: fn(&PlayerAccess<'_>) -> Reading) {
    for &name in names {
        let context = Rc::clone(context);
        define(lua, name, lua.native_values(name, move |_, _| Ok(vec![with_player(&context, move |access| read(access))?.into_value()])));
    }
}

pub fn register(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    define_getter(lua, context, &["pc.get_level"], |access| Reading::Number(f64::from(access.character.level_value())));
    define_getter(lua, context, &["pc.getmoney", "pc.get_money", "pc.get_gold"], |access| Reading::Number(f64::from(access.character.gold())));
    define_getter(lua, context, &["pc.get_job"], |access| Reading::Number(f64::from(access.character.job_number())));
    define_getter(lua, context, &["pc.getempire", "pc.get_empire"], |access| Reading::Number(f64::from(access.character.empire())));
    define_getter(lua, context, &["pc.getname"], |access| Reading::Text(access.character.name()));
    define_getter(lua, context, &["pc.get_vid"], |access| Reading::Number(f64::from(access.character.vid())));
    define_getter(lua, context, &["pc.is_gm"], |access| Reading::Flag(access.character.gm_level().is_game_master()));
    define_getter(lua, context, &["pc.get_gm_level"], |access| Reading::Number(f64::from(access.character.gm_level().0)));
    define_getter(lua, context, &["pc.get_skill_group"], |access| Reading::Number(f64::from(access.character.skill_group_index())));
    define_getter(lua, context, &["pc.get_map_index"], |access| Reading::Number(f64::from(access.character.map_index())));
    define_getter(lua, context, &["pc.getx", "pc.get_x"], |access| Reading::Number(f64::from(access.character.position().0)));
    define_getter(lua, context, &["pc.gety", "pc.get_y"], |access| Reading::Number(f64::from(access.character.position().1)));
    define_getter(lua, context, &["pc.is_dead"], |access| Reading::Flag(access.character.vitals.is_dead()));
    // 0 is a man, 1 a woman (original `SEX_MALE`, `SEX_FEMALE`).
    define_getter(lua, context, &["pc.get_sex"], |access| Reading::Number(if equipment::is_male(access.character.job_index()) { 0.0 } else { 1.0 }));
    // Not ported yet: polymorphing.
    define_getter(lua, context, &["pc.is_polymorphed"], |_| Reading::Flag(false));
    // Not ported yet: guilds, marriage, mounts (a character has none of them for now).
    define_getter(lua, context, &["pc.hasguild", "pc.has_guild", "pc.isguildmaster", "pc.is_guild_master", "pc.is_married", "pc.is_engaged", "pc.is_mount"], |_| Reading::Flag(false));
    define_getter(lua, context, &["pc.get_guild"], |_| Reading::Number(0.0));

    let name_context = Rc::clone(context);
    define(lua, "pc.getname", lua.native_values("pc.getname", move |_, _| Ok(vec![Value::string(with_player(&name_context, |access| access.character.name())?)])));

    // pc.change_sex(): the same class in the other sex. Beyond the original the wardrobe is emptied: its looks are for the
    // sex the character had (decision of the project owner, 2026-12-31).
    let sex_context = Rc::clone(context);
    define(
        lua,
        "pc.change_sex",
        lua.native_values("pc.change_sex", move |_, _| {
            with_player(&sex_context, |access| {
                if access.character.change_sex() {
                    access.requests.push(ConnectionRequest::SexChanged);
                }
            })?;
            Ok(vec![Value::Bool(true)])
        }),
    );

    // pc.changemoney(amount): gold in or out of the purse.
    for name in ["pc.changemoney", "pc.change_money", "pc.changegold", "pc.change_gold"] {
        let money_context = Rc::clone(context);
        define(
            lua,
            name,
            lua.native_values(name, move |_, arguments| {
                let amount = number_argument(&arguments, 0) as i64;
                with_player(&money_context, move |access| {
                    access.character.add_gold(amount);
                    let points = access.character.points_packet().to_wire_bytes();
                    access.packets.push(points);
                })?;
                Ok(Vec::new())
            }),
        );
    }

    // pc.countitem(vnum): how many of the item the player carries. The vnum may be given as text.
    for name in ["pc.countitem", "pc.count_item"] {
        let count_context = Rc::clone(context);
        define(
            lua,
            name,
            lua.native_values(name, move |_, arguments| {
                let vnum = number_argument(&arguments, 0) as u32;
                let count = with_player(&count_context, move |access| access.character.inventory.count_of(vnum))?;
                Ok(vec![Value::Number(f64::from(count))])
            }),
        );
    }

    // pc.set_level(level): the character jumps to a level.
    let level_context = Rc::clone(context);
    define(
        lua,
        "pc.set_level",
        lua.native_values("pc.set_level", move |_, arguments| {
            let level = number_argument(&arguments, 0).clamp(1.0, 255.0) as u8;
            // Deliberate change of the original: this server wants new characters to stay at level 1.
            if LEVEL_JUMP_IGNORED_BY_QUESTS.contains(&level_context.borrow().current_quest.as_str()) {
                return Ok(Vec::new());
            }
            with_player(&level_context, move |access| {
                let packet = access.character.jump_to_level(level, &mut fastrand::Rng::new());
                access.packets.push(packet);
            })?;
            Ok(Vec::new())
        }),
    );

    register_skills(lua, context);
    register_items(lua, context);
    register_names_and_rewards(lua, context);
    register_flags(lua, context);
}

/// Quest flags: `pc.getqf(name)` / `pc.setqf(name, value)` of the running quest, `pc.getf(quest, name)` /
/// `pc.setf(quest, name, value)` of any quest.
fn register_flags(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    let get_context = Rc::clone(context);
    define(
        lua,
        "pc.getqf",
        lua.native_values("pc.getqf", move |_, arguments| {
            let flag = format!("{}.{}", get_context.borrow().current_quest, text_argument(&arguments, 0));
            Ok(vec![Value::Number(f64::from(with_player(&get_context, move |access| access.character.quests.flag(&flag))?))])
        }),
    );

    let set_context = Rc::clone(context);
    define(
        lua,
        "pc.setqf",
        lua.native_values("pc.setqf", move |_, arguments| {
            let flag = format!("{}.{}", set_context.borrow().current_quest, text_argument(&arguments, 0));
            let value = number_argument(&arguments, 1) as i32;
            with_player(&set_context, move |access| access.character.quests.set_flag(&flag, value))?;
            Ok(Vec::new())
        }),
    );

    let get_any_context = Rc::clone(context);
    define(
        lua,
        "pc.getf",
        lua.native_values("pc.getf", move |_, arguments| {
            let flag = format!("{}.{}", text_argument(&arguments, 0), text_argument(&arguments, 1));
            Ok(vec![Value::Number(f64::from(with_player(&get_any_context, move |access| access.character.quests.flag(&flag))?))])
        }),
    );

    let set_any_context = Rc::clone(context);
    define(
        lua,
        "pc.setf",
        lua.native_values("pc.setf", move |_, arguments| {
            let flag = format!("{}.{}", text_argument(&arguments, 0), text_argument(&arguments, 1));
            let value = number_argument(&arguments, 2) as i32;
            with_player(&set_any_context, move |access| access.character.quests.set_flag(&flag, value))?;
            Ok(Vec::new())
        }),
    );
}

/// `pc.give_item2(vnum, count)` and `pc.remove_item(vnum, count)`.
fn register_items(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    let give_context = Rc::clone(context);
    define(
        lua,
        "pc.give_item2",
        lua.native_values("pc.give_item2", move |_, arguments| {
            let vnum = number_argument(&arguments, 0) as u32;
            let count = arguments.get(1).and_then(Value::to_number).map_or(1, |count| count.max(1.0) as u32);
            let given = with_player(&give_context, move |access| {
                let tables = access.tables.clone();
                // A quest's item is new, without the magic chance (original `pc.give_item2` -> `AutoGiveItem`). The
                // quest thread has no generator of its own.
                let item_ids = Arc::clone(&access.item_ids);
                match access.character.give_new_item(vnum, count, crate::item_attributes::NewItemBonuses::Addon, &item_ids, tables.as_deref(), &mut fastrand::Rng::new()) {
                    Ok((packets, saves)) => {
                        access.merge_item_change(ItemChange { packets, saves, ..ItemChange::default() });
                        true
                    }
                    Err(reason) => {
                        tracing::warn!(vnum, reason, "a quest could not give an item");
                        false
                    }
                }
            })?;
            Ok(vec![Value::Bool(given)])
        }),
    );

    for name in ["pc.remove_item", "pc.removeitem"] {
        let remove_context = Rc::clone(context);
        define(
            lua,
            name,
            lua.native_values(name, move |_, arguments| {
                let vnum = number_argument(&arguments, 0) as u32;
                let count = arguments.get(1).and_then(Value::to_number).map_or(1, |count| count.max(1.0) as u32);
                let taken = with_player(&remove_context, move |access| {
                    let tables = access.tables.clone();
                    let (change, taken) = access.character.remove_items(vnum, count, tables.as_deref());
                    access.merge_item_change(change);
                    taken
                })?;
                Ok(vec![Value::Number(f64::from(taken))])
            }),
        );
    }
}

/// Names from the item and monster tables, warps and experience rewards.
fn register_names_and_rewards(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    // item_name(vnum) / mob_name(vnum): the name in the language of the server.
    let item_context = Rc::clone(context);
    define(
        lua,
        "item_name",
        lua.native_values("item_name", move |_, arguments| {
            let vnum = number_argument(&arguments, 0) as u32;
            let name = with_player(&item_context, move |access| access.tables.as_deref().and_then(|tables| tables.item(vnum)).map(|proto| proto.locale_name.to_text_lossy()).unwrap_or_default())?;
            Ok(vec![Value::string(name)])
        }),
    );
    let mob_context = Rc::clone(context);
    define(
        lua,
        "mob_name",
        lua.native_values("mob_name", move |_, arguments| {
            let vnum = number_argument(&arguments, 0) as u32;
            let name = with_player(&mob_context, move |access| access.tables.as_deref().and_then(|tables| tables.mobs.get(&vnum)).map(|mob| mob.locale_name.to_text_lossy()).unwrap_or_default())?;
            Ok(vec![Value::string(name)])
        }),
    );

    // pc.warp(x, y): to a place given in world coordinates.
    let warp_context = Rc::clone(context);
    define(
        lua,
        "pc.warp",
        lua.native_values("pc.warp", move |_, arguments| {
            if !matches!((arguments.first(), arguments.get(1)), (Some(Value::Number(_)), Some(Value::Number(_)))) {
                return Ok(vec![Value::Bool(false)]);
            }
            let (x, y) = (number_argument(&arguments, 0) as i32, number_argument(&arguments, 1) as i32);
            with_player(&warp_context, move |access| access.requests.push(super::super::player_link::ConnectionRequest::Warp { x, y }))?;
            Ok(vec![Value::Bool(true)])
        }),
    );

    // pc.warp_local(map index, x, y): to a place counted from the corner of a map.
    let local_context = Rc::clone(context);
    define(
        lua,
        "pc.warp_local",
        lua.native_values("pc.warp_local", move |_, arguments| {
            let (map_index, local_x, local_y) = (number_argument(&arguments, 0) as i32, number_argument(&arguments, 1) as i32, number_argument(&arguments, 2) as i32);
            with_player(&local_context, move |access| match access.regions.region(map_index) {
                Some(region) if local_x <= region.end_x - region.start_x && local_y <= region.end_y - region.start_y => {
                    let request = super::super::player_link::ConnectionRequest::Warp { x: region.start_x + local_x, y: region.start_y + local_y };
                    access.requests.push(request);
                }
                _ => tracing::warn!(map_index, local_x, local_y, "a quest warps to a place that does not exist"),
            })?;
            Ok(Vec::new())
        }),
    );

    // pc.give_exp2(points): experience points as a reward.
    let experience_context = Rc::clone(context);
    define(
        lua,
        "pc.give_exp2",
        lua.native_values("pc.give_exp2", move |_, arguments| {
            let amount = number_argument(&arguments, 0).round().max(0.0) as u32;
            with_player(&experience_context, move |access| access.requests.push(super::super::player_link::ConnectionRequest::GiveExperience { amount }))?;
            Ok(Vec::new())
        }),
    );
}

/// Skill groups (`pc.set_skill_group`, `pc.clear_skill`, `pc.is_clear_skill_group`, `pc.get_skill_level`): what the
/// skill masters of the villages do for a character at level 5.
fn register_skills(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    let group_context = Rc::clone(context);
    define(
        lua,
        "pc.set_skill_group",
        lua.native_values("pc.set_skill_group", move |_, arguments| {
            let group = number_argument(&arguments, 0).clamp(0.0, 255.0) as u8;
            with_player(&group_context, move |access| {
                if let Some(packet) = access.character.choose_skill_group(group) {
                    access.packets.push(packet);
                }
            })?;
            Ok(Vec::new())
        }),
    );

    let clear_context = Rc::clone(context);
    define(
        lua,
        "pc.clear_skill",
        lua.native_values("pc.clear_skill", move |_, _| {
            with_player(&clear_context, move |access| {
                let tables = access.tables.clone();
                let packets = access.character.clear_skills(tables.as_deref());
                access.packets.extend(packets);
            })?;
            Ok(Vec::new())
        }),
    );

    // pc.is_clear_skill_group(): the quest flag the skill master sets when the group was cleared before.
    define_getter(lua, context, &["pc.is_clear_skill_group"], |access| Reading::Flag(access.character.quests.flag("skill_group_clear.clear") == 1));

    let level_context = Rc::clone(context);
    define(
        lua,
        "pc.get_skill_level",
        lua.native_values("pc.get_skill_level", move |_, arguments| {
            let vnum = number_argument(&arguments, 0) as u32;
            let level = with_player(&level_context, move |access| access.character.skill_level_of(vnum))?;
            Ok(vec![Value::Number(f64::from(level))])
        }),
    );
}
