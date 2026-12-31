//! How the quest thread reaches the player it is serving.
//!
//! The quest engine lives on a thread of its own, but the player (`PlayerCharacter`) belongs to its connection
//! task. A quest function that needs the player ships a small task to the connection; the connection runs it on its
//! own data between two packets and answers. So the character never needs a lock, and a quest function reads and
//! writes the very same data the rest of the game does.
//!
//! `run` waits for the answer (the quest thread is free to wait: it serves nobody else meanwhile, exactly like
//! the single thread of the original). `post` does not wait.

use std::sync::mpsc;

use tokio::sync::mpsc::UnboundedSender;

use std::sync::Arc;

use crate::boot_tables::BootTables;
use crate::inventory::ItemChange;
use crate::item_ids::ItemIdAllocator;
use crate::player_character::PlayerCharacter;

/// Something a quest asks the connection to do that the connection alone can: it holds the shop window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionRequest {
    /// The click was not handled by any quest: a shopkeeper shows its shop (original `m_triggerOnClick`).
    UnhandledClick { vid: u32, npc_vnum: u32 },
    /// A quest opens a shop (`npc.open_shop`): the shop of the NPC, or the shop with the given vnum.
    OpenShop { vid: u32, npc_vnum: u32, shop_vnum: Option<u32> },
    /// A quest sends the player to a place (`pc.warp`, `pc.warp_local`).
    Warp { x: i32, y: i32 },
    /// A quest rewards experience points (`pc.give_exp2`).
    GiveExperience { amount: u32 },
    /// A quest gave the player a timed bonus (`affect.add`): the look and the defense follow.
    AffectsChanged,
    /// A quest changed the sex of the player (`pc.change_sex`): the wardrobe is emptied and the character stored.
    SexChanged,
    /// A quest bought the safebox for the account or changed its size in pages (`game.set_safebox_level`).
    SetSafeboxSize { size: u8 },
    /// The alchemist opens the refine window of the dragon soul stones (`ds.open_refine_window`).
    OpenDragonSoulRefine,
}

/// What a task may touch on the connection side.
pub struct PlayerAccess<'a> {
    pub character: &'a mut PlayerCharacter,
    /// Packets for the client, sent after the task in this order.
    pub packets: Vec<Vec<u8>>,
    /// What the task did to the items (packets, items to store, items gone); applied like any item action.
    pub item_change: ItemChange,
    /// The quest that sent the task, when a quest did (what it gives and takes is recorded under its name).
    pub quest: Option<String>,
    /// Things the connection does after the task.
    pub requests: Vec<ConnectionRequest>,
    /// Ids for new items, and the item table.
    pub item_ids: Arc<ItemIdAllocator>,
    pub tables: Option<Arc<BootTables>>,
    /// Where the monsters and NPCs are (quest targets follow them).
    pub population: Option<Arc<std::sync::Mutex<crate::population::Population>>>,
    /// The players in the game (quests look for them and point at them).
    pub world: Option<Arc<crate::world::World>>,
    /// The parties of the channel.
    pub parties: Option<Arc<std::sync::Mutex<crate::party::PartyRegistry>>>,
    /// The map layout (which map a position is on).
    pub regions: Arc<crate::map_regions::MapRegions>,
}

impl<'a> PlayerAccess<'a> {
    pub fn new(character: &'a mut PlayerCharacter, item_ids: Arc<ItemIdAllocator>, tables: Option<Arc<BootTables>>, regions: Arc<crate::map_regions::MapRegions>) -> Self {
        Self { character, packets: Vec::new(), item_change: ItemChange::default(), quest: None, requests: Vec::new(), item_ids, tables, population: None, world: None, parties: None, regions }
    }
}

impl PlayerAccess<'_> {
    /// Gives the task a view of the monsters and NPCs.
    pub fn with_population(mut self, population: Arc<std::sync::Mutex<crate::population::Population>>) -> Self {
        self.population = Some(population);
        self
    }

    /// Gives the task a view of the other players.
    pub fn with_world(mut self, world: Arc<crate::world::World>) -> Self {
        self.world = Some(world);
        self
    }

    /// Gives the task a view of the parties.
    pub fn with_parties(mut self, parties: Arc<std::sync::Mutex<crate::party::PartyRegistry>>) -> Self {
        self.parties = Some(parties);
        self
    }

    /// Where the character `vid` (a non-player or another player) stands, and on which map.
    pub fn character_position(&self, vid: u32) -> Option<(i32, i32, i32)> {
        let non_player = self.population.as_ref().and_then(|population| population.lock().expect("population poisoned").place_of(vid));
        if let Some(place) = non_player {
            return Some((place.x, place.y, place.map_index));
        }
        let player = self.world.as_ref()?.place_of_player(vid)?;
        Some((player.x, player.y, player.map_index))
    }

    /// Adds what another item action did to the pending change.
    pub fn merge_item_change(&mut self, other: ItemChange) {
        let change = &mut self.item_change;
        change.packets.extend(other.packets);
        change.saves.extend(other.saves);
        change.destroys.extend(other.destroys);
        change.shown_to_all.extend(other.shown_to_all);
        change.appearance_changed |= other.appearance_changed;
        change.intermediate_looks.extend(other.intermediate_looks);
        change.info_line = other.info_line.or(change.info_line);
    }
}

/// A piece of work for the connection of a player.
pub type PlayerTask = Box<dyn FnOnce(&mut PlayerAccess<'_>) + Send>;

/// The way to one player. Cheap to clone.
#[derive(Clone)]
pub struct PlayerLink {
    player_id: u32,
    tasks: UnboundedSender<PlayerTask>,
}

impl PlayerLink {
    pub fn new(player_id: u32, tasks: UnboundedSender<PlayerTask>) -> Self {
        Self { player_id, tasks }
    }

    pub fn player_id(&self) -> u32 {
        self.player_id
    }

    /// Runs `task` on the connection and returns what it returns; `None` when the player is gone.
    pub fn run<R: Send + 'static>(&self, task: impl FnOnce(&mut PlayerAccess<'_>) -> R + Send + 'static) -> Option<R> {
        let (reply, answer) = mpsc::channel();
        let wrapped: PlayerTask = Box::new(move |access| {
            // The quest thread may have stopped waiting; the answer is then simply dropped.
            let _ = reply.send(task(access));
        });
        self.tasks.send(wrapped).ok()?;
        answer.recv().ok()
    }

    /// Runs `task` on the connection without waiting for it.
    pub fn post(&self, task: impl FnOnce(&mut PlayerAccess<'_>) + Send + 'static) {
        let _ = self.tasks.send(Box::new(task));
    }

    /// Sends a packet to the client of the player.
    pub fn send_packet(&self, packet: Vec<u8>) {
        self.post(move |access| access.packets.push(packet));
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/game/quest/player_link_test_support.rs"]
pub mod test_support;
