//! Items and gold lying on the ground (original `CItem::AddToGround`, `SetOwnership`, `StartDestroyEvent`,
//! `CHARACTER::PickupItem`).
//!
//! A dropped item belongs to the player who earned it for a while, then to everybody, and vanishes after a few
//! minutes. Items are objects of the [`World`], so the players in sight see them appear and disappear; this
//! collection only knows who may take what.

use std::collections::HashMap;

use hyunasf_protocol::generated::game_to_client::{ItemGroundAdd, ItemGroundDel, ItemOwnership};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::generated::tables::PlayerItem;
use hyunasf_protocol::wire::{FixedCString, WireCodec};

use crate::mob_ai;
use crate::world::World;

/// How long a drop belongs to the one who earned it (original `SetOwnership`: 30 seconds).
const OWNERSHIP_MS: u32 = 30_000;
/// How long a monster drop stays in total before it vanishes: 30 s owned plus 30 s free for everybody.
pub const MONSTER_DROP_LIFETIME_MS: u32 = 60_000;
/// How long an item or gold a player threw away stays on the ground.
pub const PLAYER_DROP_LIFETIME_MS: u32 = 5_000;
/// An item given to a player whose inventory is full falls at its feet (original `AutoGiveItem`): it stays five
/// minutes (`ITEM_DESTROY_TIME_AUTOGIVE`) and belongs to the player for one minute, five for items that cannot be
/// dropped.
pub const AUTO_GIVE_LIFETIME_MS: u32 = 300_000;
pub const AUTO_GIVE_OWNERSHIP_MS: u32 = 60_000;
pub const AUTO_GIVE_UNDROPPABLE_OWNERSHIP_MS: u32 = 300_000;
/// How close a player has to be to take an item (original `DistanceValid`).
pub const PICKUP_DISTANCE_UNITS: f32 = 900.0;

/// Who a dropped item belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub player_id: u32,
    pub name: String,
}

/// An item or pile of gold on the ground.
#[derive(Debug, Clone, PartialEq)]
pub struct GroundItem {
    pub vid: u32,
    pub vnum: u32,
    pub count: u32,
    pub map_index: i32,
    pub x: i32,
    pub y: i32,
    pub owner: Option<Owner>,
    /// The item as a player dropped it (sockets, attributes, rolled random base bonuses, look); `None` for what
    /// monsters drop, which is made (and rolls) when it is picked up.
    pub original: Option<PlayerItem>,
    ownership_ends_at_ms: u32,
    destroy_at_ms: u32,
}

/// What is to be put on the ground.
#[derive(Debug, Clone)]
pub struct GroundDrop {
    pub map_index: i32,
    pub position: (i32, i32),
    pub vnum: u32,
    pub count: u32,
    pub owner: Option<Owner>,
    pub is_gold: bool,
    pub original: Option<PlayerItem>,
    /// Milliseconds until the drop vanishes.
    pub lifetime_ms: u32,
    /// Milliseconds the drop belongs to its owner.
    pub ownership_ms: u32,
}

impl GroundDrop {
    /// A drop of a monster: new items that may belong to the killer, or gold.
    pub fn new(map_index: i32, position: (i32, i32), vnum: u32, count: u32, owner: Option<Owner>, is_gold: bool) -> Self {
        Self { map_index, position, vnum, count, owner, is_gold, original: None, lifetime_ms: MONSTER_DROP_LIFETIME_MS, ownership_ms: OWNERSHIP_MS }
    }
}

/// Why a player cannot take an item now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickupRefusal {
    /// There is no such item (any more).
    Gone,
    TooFar,
    /// It still belongs to somebody else.
    NotYours,
}

#[derive(Default)]
pub struct GroundItems {
    items: HashMap<u32, GroundItem>,
}

impl GroundItems {
    /// Puts an item on the ground. The players in sight see it, and its owner's name above it.
    pub fn drop_item(&mut self, world: &World, vid: u32, drop: GroundDrop, now_ms: u32) {
        let item = GroundItem {
            vid,
            vnum: drop.vnum,
            count: drop.count,
            map_index: drop.map_index,
            x: drop.position.0,
            y: drop.position.1,
            owner: drop.owner,
            original: drop.original,
            ownership_ends_at_ms: now_ms + drop.ownership_ms,
            destroy_at_ms: now_ms + drop.lifetime_ms,
        };
        world.spawn_object(vid, item.map_index, item.x, item.y, appearance_packets(&item), ItemGroundDel { header: game_to_client::ITEM_GROUND_DEL, vid }.to_wire_bytes());
        self.items.insert(vid, item);
    }

    /// Whether `player_id`, standing at `position` on `map_index`, may take the item now (original `PickupItem`).
    pub fn check_pickup(&self, vid: u32, player_id: u32, map_index: i32, position: (i32, i32)) -> Result<&GroundItem, PickupRefusal> {
        let item = self.items.get(&vid).ok_or(PickupRefusal::Gone)?;
        if item.map_index != map_index || mob_ai::distance(position, (item.x, item.y)) > PICKUP_DISTANCE_UNITS {
            return Err(PickupRefusal::TooFar);
        }
        match &item.owner {
            Some(owner) if owner.player_id != player_id => Err(PickupRefusal::NotYours),
            _ => Ok(item),
        }
    }

    /// Takes the item off the ground: it disappears for everybody.
    pub fn remove(&mut self, world: &World, vid: u32) -> Option<GroundItem> {
        let item = self.items.remove(&vid)?;
        world.despawn_non_player(vid);
        Some(item)
    }

    /// Takes everything off the ground of the map (original `DestroyPrivateMap`); returns what lay there.
    pub fn clear_map(&mut self, world: &World, map_index: i32) -> Vec<GroundItem> {
        let vids: Vec<u32> = self.items.values().filter(|item| item.map_index == map_index).map(|item| item.vid).collect();
        vids.into_iter().filter_map(|vid| self.remove(world, vid)).collect()
    }

    /// Ownership ends and old items vanish; returns those.
    pub fn tick(&mut self, world: &World, now_ms: u32) -> Vec<GroundItem> {
        let expired: Vec<u32> = self.items.values().filter(|item| time_reached(now_ms, item.destroy_at_ms)).map(|item| item.vid).collect();
        let vanished = expired.into_iter().filter_map(|vid| self.remove(world, vid)).collect();
        for item in self.items.values_mut().filter(|item| item.owner.is_some() && time_reached(now_ms, item.ownership_ends_at_ms)) {
            item.owner = None;
            // Everybody in sight sees the owner's name disappear; newcomers get the plain item.
            let free = ItemOwnership { header: game_to_client::ITEM_OWNERSHIP, vid: item.vid, name: FixedCString::default() }.to_wire_bytes();
            world.replace_appearance(item.vid, free, appearance_packets(item));
        }
        vanished
    }

    pub fn get(&self, vid: u32) -> Option<&GroundItem> {
        self.items.get(&vid)
    }

    /// The identities of everything on the ground.
    pub fn vids(&self) -> Vec<u32> {
        self.items.keys().copied().collect()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

fn time_reached(now_ms: u32, deadline_ms: u32) -> bool {
    now_ms.wrapping_sub(deadline_ms) <= u32::MAX / 2
}

/// What a client needs to show the item (original `CItem::EncodeInsertPacket`): the item on the ground, and the
/// name of its owner when it has one.
fn appearance_packets(item: &GroundItem) -> Vec<u8> {
    let mut bytes = ItemGroundAdd { header: game_to_client::ITEM_GROUND_ADD, x: item.x, y: item.y, z: 0, vid: item.vid, vnum: item.vnum }.to_wire_bytes();
    if let Some(owner) = &item.owner {
        bytes.extend(ItemOwnership { header: game_to_client::ITEM_OWNERSHIP, vid: item.vid, name: FixedCString::from_text(&owner.name) }.to_wire_bytes());
    }
    bytes
}

#[cfg(test)]
#[path = "../../../tests/unit/game/ground_items.rs"]
mod tests;
