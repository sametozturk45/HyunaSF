//! Functions of the global namespace of the quest API (original `questlua_global.cpp`).

use std::cell::RefCell;
use std::rc::Rc;

use hyunasf_lua::{Lua, Value};

use super::super::engine::QuestPaths;
use super::super::native_names::define;
use super::super::world_settings::{ArenaSlot, GotoDestination, MapMusic, WorldSettings, DEFAULT_MUSIC_VOLUME};
use super::{number_argument, text_argument};

pub fn register(lua: &Lua, paths: &QuestPaths, settings: &Rc<RefCell<WorldSettings>>) {
    // The libraries of the quest tree are loaded relative to this directory.
    let locale_directory = paths.locale_directory.to_string_lossy().into_owned();
    define(lua, "get_locale_base_path", lua.native_values("get_locale_base_path", move |_, _| Ok(vec![Value::string(&locale_directory)])));

    // add_goto_info(name, empire, map index, x, y)
    let goto_settings = Rc::clone(settings);
    define(
        lua,
        "add_goto_info",
        lua.native_values("add_goto_info", move |_, arguments| {
            let name = text_argument(&arguments, 0);
            if !name.is_empty() {
                let destination = GotoDestination {
                    empire: number_argument(&arguments, 1) as u8,
                    map_index: number_argument(&arguments, 2) as i32,
                    x: number_argument(&arguments, 3) as i32,
                    y: number_argument(&arguments, 4) as i32,
                };
                goto_settings.borrow_mut().add_goto_destination(&name, destination);
            }
            Ok(Vec::new())
        }),
    );

    // add_bgm_info(map index, music file, [volume])
    let music_settings = Rc::clone(settings);
    define(
        lua,
        "add_bgm_info",
        lua.native_values("add_bgm_info", move |_, arguments| {
            let (Some(map_index), Some(file_name)) = (arguments.first().and_then(Value::to_number), arguments.get(1).and_then(Value::to_text)) else {
                return Ok(Vec::new());
            };
            let volume = arguments.get(2).and_then(Value::to_number).map_or(DEFAULT_MUSIC_VOLUME, |volume| volume as f32);
            let file_name = String::from_utf8_lossy(&file_name).into_owned();
            music_settings.borrow_mut().set_map_music(map_index as i32, MapMusic { file_name, volume });
            Ok(Vec::new())
        }),
    );

    let volume_settings = Rc::clone(settings);
    define(
        lua,
        "set_bgm_volume_enable",
        lua.native_values("set_bgm_volume_enable", move |_, _| {
            volume_settings.borrow_mut().music_volume_enabled = true;
            Ok(Vec::new())
        }),
    );

    // arena.add_map(map index, start A x, start A y, start B x, start B y)
    let arena_settings = Rc::clone(settings);
    define(
        lua,
        "arena.add_map",
        lua.native_values("arena.add_map", move |_, arguments| {
            let slot = ArenaSlot {
                map_index: number_argument(&arguments, 0) as i32,
                start_a: (number_argument(&arguments, 1) as i32, number_argument(&arguments, 2) as i32),
                start_b: (number_argument(&arguments, 3) as i32, number_argument(&arguments, 4) as i32),
            };
            arena_settings.borrow_mut().add_arena_slot(slot);
            Ok(vec![Value::Number(1.0)])
        }),
    );
}
