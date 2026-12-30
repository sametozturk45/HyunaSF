//! Private copies of a map (original `SECTREE_MANAGER::CreatePrivateMap`, `DestroyPrivateMap` and the counting of
//! `CDungeon::IncMember` / `DecMember`).
//!
//! A copy, an instance, has a number of its own: `map * 10000 + a running number`. The world coordinates stay those of
//! the map, so only the number keeps the copies apart: the [`World`](crate::world::World), the monsters and the items
//! on the ground all go by it. The client never learns it.
//!
//! This registry hands out the numbers, knows who was let into which instance and says when one that stands empty is to
//! be cleared away. It does not know the clock, the world or the connections.

use std::collections::{HashMap, HashSet};

use crate::map_regions::{INSTANCES_PER_MAP, MapPlace, base_map, is_instance};

/// How long an instance waits for somebody to come (back) before it is cleared away (original `DecMember`: 300 seconds).
pub const EMPTY_INSTANCE_LIFETIME_MS: u32 = 300_000;

/// Where a warp leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarpPlace {
    pub x: i32,
    pub y: i32,
    /// The instance the place is meant in; `None` for the map everybody shares.
    pub instance: Option<i32>,
}

impl WarpPlace {
    /// A place on the map everybody shares.
    pub fn shared(x: i32, y: i32) -> Self {
        Self { x, y, instance: None }
    }
}

/// The same place, in the same instance when it is in one.
impl From<MapPlace> for WarpPlace {
    fn from(place: MapPlace) -> Self {
        Self { x: place.x, y: place.y, instance: is_instance(place.map_index).then_some(place.map_index) }
    }
}

struct Instance {
    /// Who may be in it (player ids).
    admitted: HashSet<u32>,
    /// Since when nobody has been in it; `None` while somebody is.
    empty_since_ms: Option<u32>,
}

/// The instances of this core.
#[derive(Default)]
pub struct MapInstances {
    /// The maps of this core: only they can be copied here.
    hosted_maps: HashSet<i32>,
    /// The running number the next instance of a map gets, when it is free.
    next_numbers: HashMap<i32, i32>,
    instances: HashMap<i32, Instance>,
}

impl MapInstances {
    pub fn new(hosted_maps: impl IntoIterator<Item = i32>) -> Self {
        Self { hosted_maps: hosted_maps.into_iter().collect(), ..Self::default() }
    }

    /// Opens an empty instance of the map and returns its number; `None` when this core does not host the map (an
    /// instance is no map to copy either) or every number of the map is taken.
    pub fn open(&mut self, map_index: i32, now_ms: u32) -> Option<i32> {
        if is_instance(map_index) || !self.hosted_maps.contains(&map_index) {
            return None;
        }
        let first = map_index * INSTANCES_PER_MAP;
        let next = self.next_numbers.get(&map_index).copied().unwrap_or(0);
        // The numbers go round, so one that was just cleared away is not used again at once.
        let number = (0..INSTANCES_PER_MAP).map(|step| (next + step) % INSTANCES_PER_MAP).find(|number| !self.instances.contains_key(&(first + number)))?;
        self.next_numbers.insert(map_index, (number + 1) % INSTANCES_PER_MAP);
        self.instances.insert(first + number, Instance { admitted: HashSet::new(), empty_since_ms: Some(now_ms) });
        Some(first + number)
    }

    /// Lets the player into the instance: it is about to be sent there. `false` when there is no such instance.
    pub fn admit(&mut self, instance: i32, player_id: u32) -> bool {
        self.instances.get_mut(&instance).map(|found| found.admitted.insert(player_id)).is_some()
    }

    /// Whether the player who arrives may be in the instance; it then has the whole waiting time to finish loading.
    ///
    /// The original only looked whether an instance of this number exists. The numbers start over with the core, so
    /// somebody whose stored place was in an old instance could wake up in the dungeon of strangers.
    pub fn arrive(&mut self, instance: i32, player_id: u32, now_ms: u32) -> bool {
        let Some(found) = self.instances.get_mut(&instance).filter(|found| found.admitted.contains(&player_id)) else { return false };
        if let Some(empty_since_ms) = &mut found.empty_since_ms {
            *empty_since_ms = now_ms;
        }
        true
    }

    /// One beat: `occupied` are the maps players are on. Returns the instances nobody came (back) to in time; they no
    /// longer exist, what is left in them is to be cleared away.
    pub fn tick(&mut self, now_ms: u32, occupied: &HashSet<i32>) -> Vec<i32> {
        for (number, instance) in &mut self.instances {
            instance.empty_since_ms = if occupied.contains(number) { None } else { instance.empty_since_ms.or(Some(now_ms)) };
        }
        let is_over = |instance: &Instance| instance.empty_since_ms.is_some_and(|since| now_ms.wrapping_sub(since) >= EMPTY_INSTANCE_LIFETIME_MS);
        let mut closed: Vec<i32> = self.instances.iter().filter(|(_, instance)| is_over(instance)).map(|(number, _)| *number).collect();
        closed.sort_unstable();
        for number in &closed {
            self.instances.remove(number);
        }
        closed
    }

    /// How many instances of the map there are.
    pub fn count_of(&self, map_index: i32) -> usize {
        self.instances.keys().filter(|number| base_map(**number) == map_index).count()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/map_instances.rs"]
mod tests;
