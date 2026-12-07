//! Quest targets (original `CTargetManager`, `questlua_target.cpp`): the yellow arrow above the head of the NPC a quest
//! sends the player to, and the mark on the minimap.
//!
//! A script creates a target on a character (`target.vid`) or a place (`target.pos`). The book keeps the targets of every
//! player; the runtime checks them once a second: the arrow follows a character that moves, arriving near the target
//! fires the `arrive` event of the quest, a character that is gone fires `die`.

use hyunasf_protocol::generated::game_to_client::{TargetCreate, TargetDelete, TargetUpdate};
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::wire::{FixedCString, WireCodec};

use super::player_link::PlayerLink;

/// How close the player has to get for `arrive` (original `iDist <= 500`).
pub const ARRIVE_DISTANCE_UNITS: f32 = 500.0;

/// Wire values of the target kinds (original `TARGET_TYPE_POS`, `TARGET_TYPE_VID`).
const WIRE_KIND_POSITION: u8 = 1;
const WIRE_KIND_CHARACTER: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetKind {
    Position { x: i32, y: i32 },
    Character { vid: u32 },
}

pub struct Target {
    pub id: i32,
    pub player_id: u32,
    pub quest_name: String,
    pub name: String,
    pub kind: TargetKind,
    pub map_index: i32,
    pub description: String,
    /// The client is told about it (a target may exist only for the scripts).
    pub visible: bool,
    /// The last position sent to the client; the arrow is moved when it changes.
    pub last_sent_position: Option<(i32, i32)>,
    pub link: PlayerLink,
}

#[derive(Default)]
pub struct TargetBook {
    last_id: i32,
    targets: Vec<Target>,
}

impl TargetBook {
    /// Creates a target; a target of the same player, quest and name is replaced. Returns the packets to send: the
    /// delete of the replaced one (when it was visible) and the create of the new one.
    #[allow(clippy::too_many_arguments)]
    pub fn create(&mut self, link: PlayerLink, quest_name: &str, name: &str, kind: TargetKind, map_index: i32, description: &str, visible: bool) -> Vec<Vec<u8>> {
        let mut packets = Vec::new();
        let player_id = link.player_id();
        if let Some(position) = self.targets.iter().position(|target| target.player_id == player_id && target.quest_name == quest_name && target.name == name) {
            let old = self.targets.remove(position);
            if old.visible {
                packets.push(delete_packet(old.id));
            }
        }
        self.last_id += 1;
        let target = Target { id: self.last_id, player_id, quest_name: quest_name.to_string(), name: name.to_string(), kind, map_index, description: description.to_string(), visible, last_sent_position: None, link };
        if visible {
            packets.push(create_packet(&target));
        }
        self.targets.push(target);
        packets
    }

    /// Deletes one target (`name` given) or all of a quest; returns the delete packets for the visible ones.
    pub fn delete(&mut self, player_id: u32, quest_name: &str, name: Option<&str>) -> Vec<Vec<u8>> {
        let mut packets = Vec::new();
        self.targets.retain(|target| {
            let matches = target.player_id == player_id && target.quest_name == quest_name && name.is_none_or(|wanted| target.name == wanted);
            if matches && target.visible {
                packets.push(delete_packet(target.id));
            }
            !matches
        });
        packets
    }

    /// The player left: nothing to tell him.
    pub fn clear_player(&mut self, player_id: u32) {
        self.targets.retain(|target| target.player_id != player_id);
    }

    /// The quest and name of the target of this player that points at the character (original `GetTargetInfo`).
    pub fn find_by_character(&self, player_id: u32, vid: u32) -> Option<(&str, &str)> {
        self.targets
            .iter()
            .find(|target| target.player_id == player_id && target.kind == TargetKind::Character { vid })
            .map(|target| (target.quest_name.as_str(), target.name.as_str()))
    }

    pub fn is_empty(&self) -> bool {
        self.targets.is_empty()
    }

    pub fn len(&self) -> usize {
        self.targets.len()
    }

    pub fn targets_mut(&mut self) -> impl Iterator<Item = &mut Target> {
        self.targets.iter_mut()
    }
}

/// `GC_TARGET_CREATE`.
pub fn create_packet(target: &Target) -> Vec<u8> {
    let (kind, vid) = match target.kind {
        TargetKind::Position { .. } => (WIRE_KIND_POSITION, 0),
        TargetKind::Character { vid } => (WIRE_KIND_CHARACTER, vid),
    };
    TargetCreate { header: game_to_client::TARGET_CREATE, id: target.id, name: FixedCString::from_text(&target.description), vid, kind }.to_wire_bytes()
}

/// `GC_TARGET_UPDATE`: the arrow is at a new place.
pub fn update_packet(id: i32, x: i32, y: i32) -> Vec<u8> {
    TargetUpdate { header: game_to_client::TARGET_UPDATE, id, x, y }.to_wire_bytes()
}

/// `GC_TARGET_DELETE`.
pub fn delete_packet(id: i32) -> Vec<u8> {
    TargetDelete { header: game_to_client::TARGET_DELETE, id }.to_wire_bytes()
}

#[cfg(test)]
#[path = "../../../../tests/unit/game/quest/targets.rs"]
mod tests;
