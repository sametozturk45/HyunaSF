//! The `target` functions, `find_npc_by_vnum` and `find_pc_cond` (original `questlua_target.cpp`, `questlua_global.cpp`): the arrow a quest puts above the
//! character it sends the player to. The script only asks; the runtime keeps the targets (`quest::targets`).

use std::cell::RefCell;
use std::rc::Rc;

use hyunasf_lua::{Lua, Value};

use super::super::context::{QuestContext, TargetRequest};
use super::super::native_names::define;
use super::super::targets::TargetKind;
use crate::world::PlayerSearch;

use super::{number_argument, text_argument, with_player};

/// The text of an optional argument, empty when it is not a string.
fn optional_text(arguments: &[Value], position: usize) -> String {
    match arguments.get(position) {
        Some(Value::Str(_)) => text_argument(arguments, position),
        _ => String::new(),
    }
}

/// The "show to the client" flag: any number other than 0 (default 1).
fn visible_flag(arguments: &[Value], position: usize) -> bool {
    arguments.get(position).and_then(Value::to_number).is_none_or(|flag| flag != 0.0)
}

pub fn register(lua: &Lua, context: &Rc<RefCell<QuestContext>>) {
    // target.vid(name, vid, [text, show]): an arrow on a character. `npc` and `pc` are older names of the same.
    for function_name in ["target.vid", "target.npc", "target.pc"] {
        let target_context = Rc::clone(context);
        define(
            lua,
            function_name,
            lua.native_values(function_name, move |_, arguments| {
                let (Some(Value::Str(_)), Some(Value::Number(vid))) = (arguments.first(), arguments.get(1)) else {
                    tracing::warn!("QUEST target.vid: invalid argument");
                    return Ok(Vec::new());
                };
                let map_index = with_player(&target_context, |access| {
                    let (x, y, _) = access.character.position();
                    access.regions.map_index_at(x, y)
                })?;
                let mut context = target_context.borrow_mut();
                let quest_name = context.current_quest.clone();
                context.target_requests.push(TargetRequest::Create {
                    quest_name,
                    name: text_argument(&arguments, 0),
                    kind: TargetKind::Character { vid: *vid as u32 },
                    map_index,
                    description: optional_text(&arguments, 2),
                    visible: visible_flag(&arguments, 3),
                });
                Ok(Vec::new())
            }),
        );
    }

    // target.pos(name, x, y, map, [text, show]): an arrow on a place, x and y in meters from the corner of the map.
    let position_context = Rc::clone(context);
    define(
        lua,
        "target.pos",
        lua.native_values("target.pos", move |_, arguments| {
            let (Some(Value::Str(_)), Some(Value::Number(local_x)), Some(Value::Number(local_y))) = (arguments.first(), arguments.get(1), arguments.get(2)) else {
                tracing::warn!("QUEST target.pos: invalid argument");
                return Ok(Vec::new());
            };
            let wanted_map = number_argument(&arguments, 3) as i32;
            let (local_x, local_y) = (*local_x as i32, *local_y as i32);
            let place = with_player(&position_context, move |access| {
                let (x, y, _) = access.character.position();
                let map_index = access.regions.map_index_at(x, y);
                // A target only exists on the map the player is on (original `CreateTarget`).
                let base = access.regions.region(map_index).filter(|_| map_index == wanted_map)?;
                Some((base.start_x + local_x * 100, base.start_y + local_y * 100, map_index))
            })?;
            let Some((x, y, map_index)) = place else { return Ok(Vec::new()) };
            let mut context = position_context.borrow_mut();
            let quest_name = context.current_quest.clone();
            context.target_requests.push(TargetRequest::Create {
                quest_name,
                name: text_argument(&arguments, 0),
                kind: TargetKind::Position { x, y },
                map_index,
                description: optional_text(&arguments, 4),
                visible: visible_flag(&arguments, 5),
            });
            Ok(Vec::new())
        }),
    );

    // target.delete(name) and target.clear() (all targets of the running quest).
    let delete_context = Rc::clone(context);
    define(
        lua,
        "target.delete",
        lua.native_values("target.delete", move |_, arguments| {
            let mut context = delete_context.borrow_mut();
            let quest_name = context.current_quest.clone();
            context.target_requests.push(TargetRequest::Delete { quest_name, name: Some(text_argument(&arguments, 0)) });
            Ok(Vec::new())
        }),
    );
    let clear_context = Rc::clone(context);
    define(
        lua,
        "target.clear",
        lua.native_values("target.clear", move |_, _| {
            let mut context = clear_context.borrow_mut();
            let quest_name = context.current_quest.clone();
            context.target_requests.push(TargetRequest::Delete { quest_name, name: None });
            Ok(Vec::new())
        }),
    );

    // find_npc_by_vnum(vnum): the identity of a non-player of that race (0 when there is none).
    let find_context = Rc::clone(context);
    define(
        lua,
        "find_npc_by_vnum",
        lua.native_values("find_npc_by_vnum", move |_, arguments| {
            let vnum = number_argument(&arguments, 0) as u32;
            let vid = with_player(&find_context, move |access| {
                let (x, y, _) = access.character.position();
                let map_index = access.regions.map_index_at(x, y);
                access.population.as_ref().and_then(|population| population.lock().expect("population poisoned").find_by_vnum(vnum, map_index))
            })?;
            Ok(vec![Value::Number(f64::from(vid.unwrap_or(0)))])
        }),
    );

    // find_pc_cond(lowest level, highest level, job conditions): the identity of another player on the same map who
    // fits, a random one when there are several (0 when there is none).
    let player_context = Rc::clone(context);
    define(
        lua,
        "find_pc_cond",
        lua.native_values("find_pc_cond", move |_, arguments| {
            let (Some(Value::Number(minimum)), Some(Value::Number(maximum)), Some(Value::Number(conditions))) = (arguments.first(), arguments.get(1), arguments.get(2)) else {
                tracing::warn!("QUEST find_pc_cond: invalid argument");
                return Ok(vec![Value::Number(0.0)]);
            };
            let (minimum_level, maximum_level, job_conditions) = (*minimum as i32, *maximum as i32, *conditions as u32);
            let vid = with_player(&player_context, move |access| {
                let (x, y, _) = access.character.position();
                let search = PlayerSearch { except_vid: access.character.vid(), map_index: access.regions.map_index_at(x, y), minimum_level, maximum_level, job_conditions };
                access.world.as_ref().and_then(|world| world.find_player(&search, &mut fastrand::Rng::new()))
            })?;
            Ok(vec![Value::Number(f64::from(vid.unwrap_or(0)))])
        }),
    );
}
