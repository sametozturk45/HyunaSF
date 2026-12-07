//! World settings the quest library declares at boot (`settings.lua`): the `/goto` destinations and the
//! background music of the maps (original `CHARACTER_AddGotoInfo`, `CHARACTER_AddBGMInfo`).

use std::collections::HashMap;

/// A `/goto <name>` destination of an empire (empire 0 means "any empire").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GotoDestination {
    pub empire: u8,
    pub map_index: i32,
    pub x: i32,
    pub y: i32,
}

/// The music of a map and its volume.
#[derive(Debug, Clone, PartialEq)]
pub struct MapMusic {
    pub file_name: String,
    pub volume: f32,
}

/// The volume used when `add_bgm_info` is given none (original `(1/5) * 0.1`).
pub const DEFAULT_MUSIC_VOLUME: f32 = 0.02;

/// A duel arena: the map and where the two fighters start (original `CArenaManager::AddArena`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArenaSlot {
    pub map_index: i32,
    pub start_a: (i32, i32),
    pub start_b: (i32, i32),
}

#[derive(Debug, Default)]
pub struct WorldSettings {
    arena_slots: Vec<ArenaSlot>,
    goto_destinations: HashMap<String, Vec<GotoDestination>>,
    map_music: HashMap<i32, MapMusic>,
    pub music_volume_enabled: bool,
}

impl WorldSettings {
    pub fn add_goto_destination(&mut self, name: &str, destination: GotoDestination) {
        self.goto_destinations.entry(name.to_string()).or_default().push(destination);
    }

    /// The destinations of a `/goto` name (several: one per empire or numbered spot).
    pub fn goto_destinations(&self, name: &str) -> &[GotoDestination] {
        self.goto_destinations.get(name).map_or(&[], Vec::as_slice)
    }

    pub fn set_map_music(&mut self, map_index: i32, music: MapMusic) {
        self.map_music.insert(map_index, music);
    }

    pub fn map_music(&self, map_index: i32) -> Option<&MapMusic> {
        self.map_music.get(&map_index)
    }

    pub fn add_arena_slot(&mut self, slot: ArenaSlot) {
        self.arena_slots.push(slot);
    }

    pub fn arena_slots(&self) -> &[ArenaSlot] {
        &self.arena_slots
    }

    pub fn goto_name_count(&self) -> usize {
        self.goto_destinations.len()
    }
}
