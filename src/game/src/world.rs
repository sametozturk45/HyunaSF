//! Who is in the game and who can see whom (the part of the original `SECTREE_MANAGER` / `CEntity` that decides
//! which players know about each other).
//!
//! Every connection that has a character in the game joins the world and gets a channel on which the world
//! pushes the packets meant for its client. Visibility is a plain distance rule on the same map: two players see
//! each other while they are within [`VISIBLE_DISTANCE`] on both axes. The original used a grid of sectors
//! (6400 units wide, the 3x3 around the player); the effect is the same for a handful of players, and the grid
//! comes with the monsters and NPCs that make it worth having.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use hyunasf_protocol::generated::game_to_client::CharacterDelete;
use hyunasf_protocol::generated::headers::game_to_client;
use hyunasf_protocol::wire::WireCodec;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::block_mode::BlockMode;
use crate::combat::DefenderProfile;
use crate::job::CharacterJob;
use crate::map_instances::WarpPlace;
use crate::map_regions::MapPlace;
use crate::mob_ai::{self, WalkPath};
use crate::party::{Candidate, PlayerName};
use crate::trade::TradeCandidate;
use crate::vitals::Vitals;

/// Players closer than this on both axes (world units) see each other.
pub const VISIBLE_DISTANCE: i32 = 12_800;

/// Something that happens to a player and is decided elsewhere (by the world tick or by another player's
/// connection); the player's own connection carries it out.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    /// A monster the player hurt was killed: the player's share of its experience (before the level factor)
    /// and the level of the monster.
    KillCredit { experience: u32, monster_level: u8 },
    /// The player did the most damage to a monster that was killed: its drops are the player's (original
    /// `Reward` for the attacker `DistributeExp` returns).
    Loot { kill: Box<crate::population::KillReport> },
    /// The player fell and its pet goes (original `CPetActor::Update`).
    PetLeaves,
    /// A game master wants this player turned back into a new character (`/resetalldata <name>`).
    ResetAllData,
    /// Another player cast a support skill on this one: what it does (computed with the caster's numbers).
    SkillEffects { skill_vnum: u32, effects: Vec<crate::skill_casting::SkillEffect> },
    /// A management tool wants something done to this character.
    Management { order: Box<hyunasf_protocol::management::CharacterOrder>, reply: crate::management::OrderReply },
    /// Another player opened a trade with this one.
    TradeStarted,
    /// The trade is over, done or not.
    TradeEnded,
    /// Both have accepted: the other connection is ready and wants to know whether this side is too.
    /// The rows of the log share `operation_id`.
    TradeSettles { trade_id: u32, operation: crate::event_log::Operation, reply: crate::trade::SettlementReply },
    /// The player is in a party now, or not any more, or its role gives it something else.
    PartyChanged,
    /// The leader of the party calls the player to this place.
    PartySummons { place: WarpPlace },
    /// The boss of the dungeon the player is in fell after so many seconds.
    DungeonCleared { boss_vnum: u32, seconds: i32 },
    /// The visit of the dungeon is over: whoever is still in this private map goes out.
    LeaveInstance { instance: i32 },
    /// A member of the party this player leads killed a monster: the quests of the leader hear of it.
    PartyKill { monster_vnum: u32 },
}

/// A packet for one player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivery {
    pub vid: u32,
    pub packet: Vec<u8>,
}

/// Bytes that go to one client, already encoded (and not yet encrypted).
pub type Outbox = UnboundedSender<Vec<u8>>;

struct Entry {
    name: String,
    map_index: i32,
    x: i32,
    y: i32,
    /// The walk of a player that ends at `x`, `y`; `None` when it stands (and for everything that is not a player).
    walk: Option<WalkPath>,
    /// Where the world pushes packets for this entry; `None` for monsters and NPCs, which have no client.
    outbox: Option<Outbox>,
    /// The packets that make this entry appear on a client (add, additional info, update).
    appearance: Vec<u8>,
    /// The health of a player; monsters hit players through it.
    vitals: Option<Arc<Vitals>>,
    /// What the player defends with; monsters need it for their hits.
    defense: DefenderProfile,
    /// Whether a player is camouflaged or invisible: monsters do not notice it.
    is_hidden: bool,
    /// Where events for this player are sent.
    events: Option<UnboundedSender<PlayerEvent>>,
    /// What makes this entry disappear from a client; the removal of a character for everything but objects
    /// (items on the ground have their own packet).
    removal: Option<Vec<u8>>,
    /// The race (class and sex) of a player, once its connection told it; `None` for everything else.
    race: Option<u16>,
    /// Whether a player sits on a mount (emotions ask for it).
    is_riding: bool,
    /// How far a player has come, once its connection told it (quests look for players by it); `None` for everything else.
    progress: Option<PlayerProgress>,
    /// The number of a player's character in the database, once its connection told it; `None` for everything else.
    player_id: Option<u32>,
    /// The name of a player as its client has it, and its empire, once its connection told them.
    introduction: Option<(PlayerName, u8)>,
    /// What a player refuses to be asked or told by others.
    block_mode: BlockMode,
    /// Whether a player has the window of a shop open: nobody trades with it then.
    is_shopping: bool,
}

/// The level and the skill group of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerProgress {
    pub level: u8,
    pub skill_group: u8,
}

/// What kind of player a quest looks for (original `CHARACTER_MANAGER::FindSpecifyPC`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSearch {
    /// The player who asks; never found.
    pub except_vid: u32,
    pub map_index: i32,
    pub minimum_level: i32,
    pub maximum_level: i32,
    /// Accepted classes and skill groups (`CharacterJob::quest_condition_bit`); 0 accepts all.
    pub job_conditions: u32,
}

/// Where a player is and what it looks like, however far away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerPlace {
    pub map_index: i32,
    pub x: i32,
    pub y: i32,
    /// `None` when the player's connection has not told its race.
    pub race: Option<u16>,
}

/// Somebody a player addresses by name, wherever on this core it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddressedPlayer {
    pub vid: u32,
    pub block_mode: BlockMode,
}

/// A player somebody sees, as far as the world knows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeenPlayer {
    pub vid: u32,
    pub x: i32,
    pub y: i32,
    /// `None` when the player's connection has not told its race.
    pub race: Option<u16>,
    pub is_riding: bool,
}

/// A player as the world tick sees it.
#[derive(Clone)]
pub struct PlayerSnapshot {
    pub vid: u32,
    pub map_index: i32,
    /// The place the player's client reported last: the end of its `walk`, when it is on one.
    pub x: i32,
    pub y: i32,
    pub walk: Option<WalkPath>,
    pub vitals: Arc<Vitals>,
    pub defender: DefenderProfile,
    /// Camouflaged or invisible: a monster that looks for somebody to attack does not see it.
    pub is_hidden: bool,
}

/// Which way somebody walks (a vector of length 1) and how fast, in world units per second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heading {
    pub direction: (f32, f32),
    pub speed: f32,
}

/// A player counts as walking this much longer than its last step takes: the original notices the end of a walk with the next
/// beat of the player's state (4 pulses). It also covers the moment until the next step of a longer walk is reported.
const WALK_END_NOTICED_MS: u32 = 160;

impl PlayerSnapshot {
    /// Where the player is right now (original `GetX`, `GetY`).
    pub fn current_position(&self, now_ms: u32) -> (i32, i32) {
        self.walk.map_or((self.x, self.y), |walk| walk.position((self.x, self.y), now_ms))
    }

    /// Where the player is heading; `None` when it stands (original `IsState(m_stateMove)`, `GetRotation`, `GetMoveSpeed`). The
    /// speed is the one of its last step, which other clients see too.
    pub fn heading(&self, now_ms: u32) -> Option<Heading> {
        let walk = self.walk.filter(|walk| walk.duration_ms > 0 && now_ms.wrapping_sub(walk.started_ms) < walk.duration_ms.saturating_add(WALK_END_NOTICED_MS))?;
        let distance = mob_ai::distance(walk.from, (self.x, self.y));
        (distance > 0.0).then(|| Heading { direction: ((self.x - walk.from.0) as f32 / distance, (self.y - walk.from.1) as f32 / distance), speed: distance * 1000.0 / walk.duration_ms as f32 })
    }
}

impl Entry {
    /// The packet that removes the entry `vid` from a client.
    fn removal_for(&self, vid: u32) -> Vec<u8> {
        self.removal.clone().unwrap_or_else(|| removal_packet(vid))
    }

    /// Sends to the client of this entry, if it has one.
    fn deliver(&self, bytes: Vec<u8>) {
        if let Some(outbox) = &self.outbox {
            let _ = outbox.send(bytes);
        }
    }
}

/// Two places on the same map closer than [`VISIBLE_DISTANCE`] on both axes.
fn in_sight(map_a: i32, x_a: i32, y_a: i32, map_b: i32, x_b: i32, y_b: i32) -> bool {
    map_a == map_b && (x_a - x_b).abs() <= VISIBLE_DISTANCE && (y_a - y_b).abs() <= VISIBLE_DISTANCE
}

/// A map cell of the index: `(map index, column, row)`. Cells are as wide as the sight, so everything an entry
/// can see lies in its own cell and the eight around it.
type CellKey = (i32, i32, i32);

/// Everything that is in the world, with an index by place (the part of the original that sectors do) so that
/// asking "who is around here" costs the few entries nearby instead of the whole world.
#[derive(Default)]
struct Space {
    /// Players and non-players alike, by VID.
    entries: HashMap<u32, Entry>,
    /// Every entry by cell.
    cells: HashMap<CellKey, HashSet<u32>>,
    /// Only the players by cell: a monster that moves has to tell players, not other monsters.
    player_cells: HashMap<CellKey, HashSet<u32>>,
}

fn cell_of(map_index: i32, x: i32, y: i32) -> CellKey {
    (map_index, x.div_euclid(VISIBLE_DISTANCE), y.div_euclid(VISIBLE_DISTANCE))
}

impl Space {
    fn insert(&mut self, vid: u32, entry: Entry) {
        let cell = cell_of(entry.map_index, entry.x, entry.y);
        self.cells.entry(cell).or_default().insert(vid);
        if entry.outbox.is_some() {
            self.player_cells.entry(cell).or_default().insert(vid);
        }
        self.entries.insert(vid, entry);
    }

    fn remove(&mut self, vid: u32) -> Option<Entry> {
        let entry = self.entries.remove(&vid)?;
        let cell = cell_of(entry.map_index, entry.x, entry.y);
        for grid in [&mut self.cells, &mut self.player_cells] {
            if let Some(members) = grid.get_mut(&cell) {
                members.remove(&vid);
                if members.is_empty() {
                    grid.remove(&cell);
                }
            }
        }
        Some(entry)
    }

    /// Puts an entry at a new place, moving it between cells when it crosses a border.
    fn move_entry(&mut self, vid: u32, map_index: i32, x: i32, y: i32) {
        let Some(entry) = self.entries.get_mut(&vid) else { return };
        let (old_cell, new_cell) = (cell_of(entry.map_index, entry.x, entry.y), cell_of(map_index, x, y));
        (entry.map_index, entry.x, entry.y) = (map_index, x, y);
        if old_cell == new_cell {
            return;
        }
        let is_player = entry.outbox.is_some();
        for (grid, relevant) in [(&mut self.cells, true), (&mut self.player_cells, is_player)] {
            if !relevant {
                continue;
            }
            if let Some(members) = grid.get_mut(&old_cell) {
                members.remove(&vid);
                if members.is_empty() {
                    grid.remove(&old_cell);
                }
            }
            grid.entry(new_cell).or_default().insert(vid);
        }
    }

    /// The entries within sight of a place (the entry standing there, if any, included); only players when
    /// `players_only`.
    fn near(&self, map_index: i32, x: i32, y: i32, players_only: bool) -> Vec<u32> {
        let (_, column, row) = cell_of(map_index, x, y);
        let grid = if players_only { &self.player_cells } else { &self.cells };
        let mut found = Vec::new();
        for delta_column in -1..=1 {
            for delta_row in -1..=1 {
                let Some(members) = grid.get(&(map_index, column + delta_column, row + delta_row)) else { continue };
                found.extend(members.iter().copied().filter(|vid| self.entries.get(vid).is_some_and(|other| in_sight(map_index, x, y, other.map_index, other.x, other.y))));
            }
        }
        found
    }

    /// The entries that see the entry `vid` (itself included).
    fn around(&self, vid: u32, players_only: bool) -> Vec<u32> {
        self.entries.get(&vid).map(|center| self.near(center.map_index, center.x, center.y, players_only)).unwrap_or_default()
    }
}

#[derive(Default)]
pub struct World {
    space: Mutex<Space>,
}

impl World {
    fn lock(&self) -> std::sync::MutexGuard<'_, Space> {
        self.space.lock().expect("world poisoned")
    }

    /// Puts a character into the world. Everybody within sight appears on its client and it appears on theirs.
    pub fn join(self: &Arc<Self>, vid: u32, name: &str, map_index: i32, x: i32, y: i32, appearance: Vec<u8>) -> (WorldMember, UnboundedReceiver<Vec<u8>>) {
        let (outbox, inbox) = unbounded_channel();
        let entry = Entry { name: name.to_string(), map_index, x, y, walk: None, outbox: Some(outbox), appearance, vitals: None, defense: DefenderProfile::new(0, 0), is_hidden: false, events: None, removal: None, race: None, is_riding: false, progress: None, player_id: None, introduction: None, block_mode: BlockMode::default(), is_shopping: false };
        let mut space = self.lock();
        for other_vid in space.near(map_index, x, y, false) {
            let other = &space.entries[&other_vid];
            entry.deliver(other.appearance.clone());
            other.deliver(entry.appearance.clone());
        }
        space.insert(vid, entry);
        (WorldMember { world: Arc::clone(self), vid }, inbox)
    }

    /// Puts a monster or NPC into the world; the players in sight see it appear.
    pub fn spawn_non_player(&self, vid: u32, map_index: i32, x: i32, y: i32, appearance: Vec<u8>) {
        self.spawn_entry(vid, map_index, x, y, appearance, None);
    }

    /// Puts an object into the world (an item on the ground): the players in sight see `appearance`, and
    /// `removal` is what they get when it goes away.
    pub fn spawn_object(&self, vid: u32, map_index: i32, x: i32, y: i32, appearance: Vec<u8>, removal: Vec<u8>) {
        self.spawn_entry(vid, map_index, x, y, appearance, Some(removal));
    }

    fn spawn_entry(&self, vid: u32, map_index: i32, x: i32, y: i32, appearance: Vec<u8>, removal: Option<Vec<u8>>) {
        let entry = Entry { name: String::new(), map_index, x, y, walk: None, outbox: None, appearance, vitals: None, defense: DefenderProfile::new(0, 0), is_hidden: false, events: None, removal, race: None, is_riding: false, progress: None, player_id: None, introduction: None, block_mode: BlockMode::default(), is_shopping: false };
        let mut space = self.lock();
        for other_vid in space.near(map_index, x, y, true) {
            space.entries[&other_vid].deliver(entry.appearance.clone());
        }
        space.insert(vid, entry);
    }

    /// The look of an entry changes for those who come into sight later, and `update` goes to those who see it now
    /// (an item whose owner changed, ...).
    pub fn replace_appearance(&self, vid: u32, update: Vec<u8>, appearance: Vec<u8>) {
        let mut space = self.lock();
        for other_vid in space.around(vid, true) {
            space.entries[&other_vid].deliver(update.clone());
        }
        if let Some(entry) = space.entries.get_mut(&vid) {
            entry.appearance = appearance;
        }
    }

    /// Takes a monster, NPC or object out of the world; the players that saw it get a removal.
    pub fn despawn_non_player(&self, vid: u32) {
        let mut space = self.lock();
        let watchers = space.around(vid, true);
        let Some(gone) = space.remove(vid) else { return };
        for watcher in watchers.into_iter().filter(|watcher| *watcher != vid) {
            space.entries[&watcher].deliver(gone.removal_for(vid));
        }
    }

    /// A monster or NPC walks to a new place. `movement` is the step packet, `appearance` the look it shows to
    /// players that come into sight from now on (it carries the new position).
    pub fn move_non_player(&self, vid: u32, x: i32, y: i32, movement: &[u8], appearance: Vec<u8>) {
        let mut space = self.lock();
        let Some(entry) = space.entries.get_mut(&vid) else { return };
        // The new look first: whoever comes into sight with this step gets it, not the old position.
        entry.appearance = appearance;
        let map_index = entry.map_index;
        relocate(&mut space, vid, map_index, x, y, movement);
    }

    /// Sends something to every player that sees the entry `vid` (a hit, a death, ...).
    pub fn broadcast_around(&self, vid: u32, bytes: Vec<u8>) {
        let space = self.lock();
        for other in space.around(vid, true) {
            space.entries[&other].deliver(bytes.clone());
        }
    }

    /// Hands the health of a joined player to the world, so monsters can hit it.
    pub fn attach_vitals(&self, vid: u32, vitals: Arc<Vitals>, defense: DefenderProfile) {
        if let Some(entry) = self.lock().entries.get_mut(&vid) {
            entry.vitals = Some(vitals);
            entry.defense = defense;
        }
    }

    /// Hands the world the channel on which events for a player arrive.
    pub fn attach_events(&self, vid: u32, events: UnboundedSender<PlayerEvent>) {
        if let Some(entry) = self.lock().entries.get_mut(&vid) {
            entry.events = Some(events);
        }
    }

    /// Tells a player something (a kill credit, ...). Players that left in the meantime miss it.
    pub fn notify(&self, vid: u32, event: PlayerEvent) {
        if let Some(events) = self.lock().entries.get(&vid).and_then(|entry| entry.events.as_ref()) {
            let _ = events.send(event);
        }
    }

    /// Tells the player of this name something; `false` when nobody of that name is in the game.
    pub fn notify_by_name(&self, name: &str, event: PlayerEvent) -> bool {
        let space = self.lock();
        let target = space.player_cells.values().flatten().filter_map(|vid| space.entries.get(vid)).find(|entry| entry.name.eq_ignore_ascii_case(name));
        match target.and_then(|entry| entry.events.as_ref()) {
            Some(events) => events.send(event).is_ok(),
            None => false,
        }
    }

    /// Tells the world which character of the database the player `vid` is.
    pub fn attach_player_id(&self, vid: u32, player_id: u32) {
        if let Some(entry) = self.lock().entries.get_mut(&vid) {
            entry.player_id = Some(player_id);
        }
    }

    /// Tells the world the name (in the bytes of the client) and the empire of the player `vid`.
    pub fn introduce(&self, vid: u32, name: PlayerName, empire: u8) {
        if let Some(entry) = self.lock().entries.get_mut(&vid) {
            entry.introduction = Some((name, empire));
        }
    }

    /// Tells the character `player_id` something; `false` when it is not in the game here.
    pub fn notify_player_id(&self, player_id: u32, event: PlayerEvent) -> bool {
        let space = self.lock();
        let target = space.player_cells.values().flatten().filter_map(|vid| space.entries.get(vid)).find(|entry| entry.player_id == Some(player_id));
        target.and_then(|entry| entry.events.as_ref()).is_some_and(|events| events.send(event).is_ok())
    }

    /// Sends something to every player on this core; returns how many there are.
    pub fn send_to_all(&self, bytes: &[u8]) -> usize {
        let space = self.lock();
        let players = space.player_cells.values().flatten().filter_map(|vid| space.entries.get(vid));
        players.inspect(|entry| entry.deliver(bytes.to_vec())).count()
    }

    /// Sends something to everybody that sees the entry `vid` except the entry itself.
    pub fn broadcast_to_others(&self, vid: u32, bytes: Vec<u8>) {
        let space = self.lock();
        for other in space.around(vid, true).into_iter().filter(|other| *other != vid) {
            space.entries[&other].deliver(bytes.clone());
        }
    }

    /// The defense of a player changed (armor, level).
    pub fn update_defense(&self, vid: u32, defense: DefenderProfile) {
        if let Some(entry) = self.lock().entries.get_mut(&vid) {
            entry.defense = defense;
        }
    }

    /// Tells the world whether monsters fail to notice the player `vid` (camouflage, invisibility).
    pub fn update_hidden(&self, vid: u32, is_hidden: bool) {
        if let Some(entry) = self.lock().entries.get_mut(&vid) {
            entry.is_hidden = is_hidden;
        }
    }

    /// All players that have health attached (the world tick asks once per beat).
    pub fn player_snapshots(&self) -> Vec<PlayerSnapshot> {
        let space = self.lock();
        let players = space.player_cells.values().flatten();
        players.filter_map(|vid| space.entries.get(vid).map(|entry| (*vid, entry))).filter_map(|(vid, entry)| Some(PlayerSnapshot { vid, map_index: entry.map_index, x: entry.x, y: entry.y, walk: entry.walk, vitals: Arc::clone(entry.vitals.as_ref()?), defender: entry.defense, is_hidden: entry.is_hidden })).collect()
    }

    /// Sends something to one entry only (a point change for the player who was hit, ...).
    pub fn send_to(&self, vid: u32, bytes: Vec<u8>) {
        if let Some(entry) = self.lock().entries.get(&vid) {
            entry.deliver(bytes);
        }
    }

    /// Sends packets to one player each, in their order.
    pub fn deliver(&self, deliveries: Vec<Delivery>) {
        let space = self.lock();
        for Delivery { vid, packet } in deliveries {
            if let Some(entry) = space.entries.get(&vid) {
                entry.deliver(packet);
            }
        }
    }

    /// The player is shown again to everybody in sight (original `RestartAtSamePos`): everybody gets `own_look` (a
    /// removal followed by the appearance of the player) and the player itself gets, after its own removal, the
    /// appearance of everything in sight again. The removal of itself makes the client forget the whole
    /// neighbourhood, so it has to be told about it anew.
    pub fn refresh_view(&self, vid: u32, own_look: Vec<u8>) {
        let space = self.lock();
        let Some(me) = space.entries.get(&vid) else { return };
        // The player's own removal must reach its client first: it wipes what the client knows, so everything
        // sent before it would be gone again.
        me.deliver(own_look.clone());
        for other_vid in space.around(vid, false).into_iter().filter(|other| *other != vid) {
            let other = &space.entries[&other_vid];
            me.deliver(other.appearance.clone());
            other.deliver(own_look.clone());
        }
    }

    /// Tells the world the race (class and sex) of the player `vid`.
    pub fn attach_race(&self, vid: u32, race: u16) {
        if let Some(entry) = self.lock().entries.get_mut(&vid) {
            entry.race = Some(race);
        }
    }

    /// Tells the world whether the player `vid` sits on a mount.
    pub fn update_riding(&self, vid: u32, is_riding: bool) {
        if let Some(entry) = self.lock().entries.get_mut(&vid) {
            entry.is_riding = is_riding;
        }
    }

    /// Tells the world the level and the skill group of the player `vid`.
    pub fn update_progress(&self, vid: u32, progress: PlayerProgress) {
        if let Some(entry) = self.lock().entries.get_mut(&vid) {
            entry.progress = Some(progress);
        }
    }

    /// A random player among those that fit (original `FindSpecifyPC`: every one is as likely as the others).
    pub fn find_player(&self, search: &PlayerSearch, random: &mut fastrand::Rng) -> Option<u32> {
        let space = self.lock();
        let fits = |vid: &u32| {
            let Some(entry) = space.entries.get(vid) else { return false };
            let (Some(progress), Some(race)) = (entry.progress, entry.race) else { return false };
            let has_wanted_job = search.job_conditions == 0 || CharacterJob::from_race(race).is_some_and(|job| search.job_conditions & job.quest_condition_bit(progress.skill_group) != 0);
            *vid != search.except_vid && entry.map_index == search.map_index && (search.minimum_level..=search.maximum_level).contains(&i32::from(progress.level)) && has_wanted_job
        };
        let candidates: Vec<u32> = space.player_cells.values().flatten().copied().filter(fits).collect();
        random.choice(candidates)
    }

    /// Where the player `vid` is; `None` when it is not in the world or not a player.
    pub fn place_of_player(&self, vid: u32) -> Option<PlayerPlace> {
        let space = self.lock();
        let entry = space.entries.get(&vid).filter(|entry| entry.outbox.is_some())?;
        Some(PlayerPlace { map_index: entry.map_index, x: entry.x, y: entry.y, race: entry.race })
    }

    /// The player called `name` among those the entry `vid` sees, itself included (original
    /// `FindCharacterInView` for players only; names are compared without regard to case).
    pub fn player_in_sight(&self, vid: u32, name: &str) -> Option<SeenPlayer> {
        let space = self.lock();
        space.around(vid, true).into_iter().find_map(|seen_vid| {
            let entry = space.entries.get(&seen_vid).filter(|entry| entry.name.eq_ignore_ascii_case(name))?;
            Some(SeenPlayer { vid: seen_vid, x: entry.x, y: entry.y, race: entry.race, is_riding: entry.is_riding })
        })
    }

    /// Where the player of this name is (original `FindPC`), leaving out the asking character itself.
    pub fn place_of_named(&self, name: &str, except_vid: u32) -> Option<MapPlace> {
        let space = self.lock();
        space.player_cells.values().flatten().filter(|vid| **vid != except_vid).filter_map(|vid| space.entries.get(vid)).find(|entry| entry.name.eq_ignore_ascii_case(name)).map(|entry| MapPlace { map_index: entry.map_index, x: entry.x, y: entry.y })
    }

    /// The character of the database behind the player of this name, and the name as it is written; leaves out the asking
    /// character itself.
    pub fn character_named(&self, name: &str, except_vid: u32) -> Option<(u32, String)> {
        let space = self.lock();
        let named = space.player_cells.values().flatten().filter(|vid| **vid != except_vid).filter_map(|vid| space.entries.get(vid)).find(|entry| entry.name.eq_ignore_ascii_case(name))?;
        Some((named.player_id?, named.name.clone()))
    }

    /// Tells the world what the player `vid` refuses.
    pub fn update_block_mode(&self, vid: u32, block_mode: BlockMode) {
        if let Some(entry) = self.lock().entries.get_mut(&vid) {
            entry.block_mode = block_mode;
        }
    }

    /// Tells the world whether the player `vid` has a shop or its safebox open.
    pub fn update_shopping(&self, vid: u32, is_shopping: bool) {
        if let Some(entry) = self.lock().entries.get_mut(&vid) {
            entry.is_shopping = is_shopping;
        }
    }

    /// What a trade has to know about the player `vid`; `None` when it is not in the world or not a player.
    pub fn trade_candidate(&self, vid: u32) -> Option<TradeCandidate> {
        let space = self.lock();
        let entry = space.entries.get(&vid).filter(|entry| entry.outbox.is_some())?;
        let is_dead = entry.vitals.as_ref().is_some_and(|vitals| vitals.is_dead());
        Some(TradeCandidate { map_index: entry.map_index, x: entry.x, y: entry.y, is_dead, is_shopping: entry.is_shopping, block_mode: entry.block_mode })
    }

    /// What a party has to know about the player `vid`; `None` when it is not in the world, not a player, or its connection
    /// has not told who it is.
    pub fn party_candidate(&self, vid: u32) -> Option<Candidate> {
        let space = self.lock();
        let entry = space.entries.get(&vid)?;
        let ((name, empire), progress) = (entry.introduction?, entry.progress?);
        let health = entry.vitals.as_ref()?.snapshot();
        let hit_points_percent = if health.max_hit_points <= 0 { 0 } else { (health.hit_points * 100 / health.max_hit_points).clamp(0, 100) as u8 };
        Some(Candidate { vid, player_id: entry.player_id?, name, empire, level: progress.level, has_skill_group: progress.skill_group != 0, block_mode: entry.block_mode, hit_points_percent, map_index: entry.map_index, x: entry.x, y: entry.y })
    }

    /// The player of this name on this core (original `FindPC`), leaving out the asking character itself.
    pub fn addressed_player(&self, name: &str, except_vid: u32) -> Option<AddressedPlayer> {
        let space = self.lock();
        let others = space.player_cells.values().flatten().copied().filter(|vid| *vid != except_vid);
        others.filter_map(|vid| Some((vid, space.entries.get(&vid)?))).find(|(_, entry)| entry.name.eq_ignore_ascii_case(name)).map(|(vid, entry)| AddressedPlayer { vid, block_mode: entry.block_mode })
    }

    /// Number of players in the world.
    pub fn player_count(&self) -> usize {
        self.lock().player_cells.values().map(HashSet::len).sum()
    }

    /// Number of monsters, NPCs and objects in the world.
    pub fn non_player_count(&self) -> usize {
        let space = self.lock();
        space.entries.len() - space.player_cells.values().map(HashSet::len).sum::<usize>()
    }
}

/// Moves an entry and tells whoever needs to know: entries that stay in sight get `movement`, entries that come
/// into sight get the appearance (and the mover theirs), entries that fall out of sight get a removal. A monster
/// only has to look at the players around: the others have no client to tell.
fn relocate(space: &mut Space, vid: u32, map_index: i32, x: i32, y: i32, movement: &[u8]) {
    let Some(mover) = space.entries.get(&vid) else { return };
    let (before_map, before_x, before_y) = (mover.map_index, mover.x, mover.y);
    let players_only = mover.outbox.is_none();
    let mut candidates = space.near(before_map, before_x, before_y, players_only);
    candidates.extend(space.near(map_index, x, y, players_only));
    candidates.sort_unstable();
    candidates.dedup();
    for other_vid in candidates.into_iter().filter(|other| *other != vid) {
        let other = &space.entries[&other_vid];
        let was_visible = in_sight(before_map, before_x, before_y, other.map_index, other.x, other.y);
        let is_visible = in_sight(map_index, x, y, other.map_index, other.x, other.y);
        let mover = &space.entries[&vid];
        match (was_visible, is_visible) {
            (true, true) => other.deliver(movement.to_vec()),
            (false, true) => {
                mover.deliver(other.appearance.clone());
                other.deliver(mover.appearance.clone());
            }
            (true, false) => {
                mover.deliver(other.removal_for(other_vid));
                other.deliver(mover.removal_for(vid));
            }
            (false, false) => {}
        }
    }
    space.move_entry(vid, map_index, x, y);
}

/// A character's place in the world. Dropping it removes the character and makes it vanish for everybody who saw it.
pub struct WorldMember {
    world: Arc<World>,
    vid: u32,
}

impl WorldMember {
    /// The character is at a new place and stands there. `movement` is the packet that tells the others about the step; players
    /// that stay in sight get it, players that come into sight get the character's appearance (and it theirs),
    /// players that fall out of sight get a removal (and the character gets theirs). `appearance` is the look
    /// with the new place in it: whoever comes into sight from now on (a player that enters the game next to a
    /// character standing still, too) must see the character where it stands, not where it once appeared.
    pub fn moved(&self, map_index: i32, x: i32, y: i32, movement: &[u8], appearance: Vec<u8>) {
        self.change_place(map_index, x, y, movement, appearance, None);
    }

    /// The same for a character that is on its way to the new place.
    pub fn walked(&self, map_index: i32, x: i32, y: i32, movement: &[u8], appearance: Vec<u8>, walk: WalkPath) {
        self.change_place(map_index, x, y, movement, appearance, Some(walk));
    }

    fn change_place(&self, map_index: i32, x: i32, y: i32, movement: &[u8], appearance: Vec<u8>, walk: Option<WalkPath>) {
        let mut space = self.world.lock();
        let Some(entry) = space.entries.get_mut(&self.vid) else { return };
        entry.walk = walk;
        // The new look first: whoever comes into sight with this step gets it, not the old position.
        entry.appearance = appearance;
        relocate(&mut space, self.vid, map_index, x, y, movement);
    }

    /// The look of the character changed (it put on armor, ...): `update` goes to the players in sight and the
    /// stored appearance, which newcomers get, follows.
    pub fn appearance_changed(&self, update: &[u8], appearance: Vec<u8>) {
        let mut space = self.world.lock();
        for other in space.around(self.vid, true).into_iter().filter(|other| *other != self.vid) {
            space.entries[&other].deliver(update.to_vec());
        }
        if let Some(me) = space.entries.get_mut(&self.vid) {
            me.appearance = appearance;
        }
    }

    /// Something said aloud: everybody on the map hears it, the speaker included (original `FEmpireChatPacket`
    /// without the empire garbling).
    pub fn say_on_map(&self, packet: &[u8]) {
        let space = self.world.lock();
        let Some(me) = space.entries.get(&self.vid) else { return };
        for other in space.player_cells.values().flatten().filter_map(|vid| space.entries.get(vid)).filter(|other| other.map_index == me.map_index) {
            other.deliver(packet.to_vec());
        }
    }
}

impl Drop for WorldMember {
    fn drop(&mut self) {
        let mut space = self.world.lock();
        let watchers = space.around(self.vid, true);
        let Some(me) = space.remove(self.vid) else { return };
        for watcher in watchers.into_iter().filter(|watcher| *watcher != self.vid) {
            space.entries[&watcher].deliver(me.removal_for(self.vid));
        }
    }
}

/// Original `GC_CHARACTER_DEL`: the character is gone from the client's world.
pub fn removal_packet(vid: u32) -> Vec<u8> {
    CharacterDelete { header: game_to_client::CHARACTER_DEL, id: vid }.to_wire_bytes()
}

/// How long the step to a new place takes (original `CalculateDuration` with the default speed and motion data
/// not ported): when the client keeps walking its own timestamps give the real pace, otherwise the distance is
/// walked at the default pace.
pub fn move_duration(distance: f32, client_time: u32, previous_client_time: Option<u32>) -> u32 {
    /// Pace of a run in world units per second (original fallback `GetMoveMotionSpeed`).
    const DEFAULT_MOTION_SPEED: f32 = 300.0;
    /// A step that follows the previous one within this time continues the same walk.
    const CONTINUOUS_WALK_MS: u32 = 1_500;
    match previous_client_time.map(|previous| client_time.wrapping_sub(previous)) {
        Some(elapsed) if (1..=CONTINUOUS_WALK_MS).contains(&elapsed) => elapsed,
        _ => (distance / DEFAULT_MOTION_SPEED * 1000.0) as u32,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/world.rs"]
mod tests;
