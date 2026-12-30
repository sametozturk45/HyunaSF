//! What every client connection of the service shares.

use std::sync::{Arc, Mutex, OnceLock};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::account_directory::AccountDirectory;
use crate::auth_sessions::AuthSessions;
use crate::boot_tables::BootTableStore;
use crate::commands::CommandRegistry;
use crate::drop_tables::DropTables;
use crate::dungeon_catalog::DungeonCatalog;
use crate::dungeon_runs::DungeonRuns;
use crate::treasure_chests::TreasureChests;
use crate::ground_items::GroundItems;
use crate::item_ids::ItemIdAllocator;
use crate::item_use::ItemUseRegistry;
use crate::db_client::DbClient;
use crate::map_instances::MapInstances;
use crate::map_locations::MapLocations;
use crate::map_regions::MapRegions;
use crate::party::PartyRegistry;
use crate::population::Population;
use crate::trade::TradeRegistry;
use crate::world::World;
use crate::service_config::ServiceRole;

pub struct ServiceContext {
    pub role: ServiceRole,
    /// Channel of this core (original `g_bChannel`).
    pub channel: u8,
    /// Address handed to clients instead of the address a core announced (original `PROXY_IP`).
    pub proxy_address: Option<[u8; 4]>,
    pub db: DbClient,
    /// Account lookups; only the auth core has them.
    pub accounts: Option<Arc<dyn AccountDirectory>>,
    pub sessions: Arc<AuthSessions>,
    pub regions: Arc<MapRegions>,
    pub locations: Arc<MapLocations>,
    /// The private copies of the maps of this core. Never locked together with another registry.
    pub map_instances: Arc<Mutex<MapInstances>>,
    /// The dungeons that are open on this core. Never locked together with another registry.
    pub dungeon_runs: Arc<Mutex<DungeonRuns>>,
    /// The dungeons there are; set together with the drops.
    pub dungeons: Arc<OnceLock<DungeonCatalog>>,
    /// The tables of the db service (items, banned words, ...), once they arrived.
    pub tables: Arc<BootTableStore>,
    /// The chat commands players and game masters can use.
    pub commands: Arc<CommandRegistry>,
    /// The rule about emotion masks and who agreed to emotions with whom.
    pub emotions: Arc<crate::emotions::EmotionStage>,
    /// What the usable items do.
    pub item_uses: Arc<ItemUseRegistry>,
    /// Ids for the items created here.
    pub item_ids: Arc<ItemIdAllocator>,
    /// The characters in the game and who sees whom.
    pub world: Arc<World>,
    /// The monsters and NPCs; attacks from connections and the world tick both go through it. The lock is only
    /// held for a short, non-blocking stretch (never across an `.await`).
    pub population: Arc<Mutex<Population>>,
    /// Items and gold on the ground.
    pub ground_items: Arc<Mutex<GroundItems>>,
    /// Who trades with whom, and what lies on the table between them.
    pub trades: Arc<Mutex<TradeRegistry>>,
    /// The parties of the channel. Locked after the population and before the world, never the other way round.
    pub parties: Arc<Mutex<PartyRegistry>>,
    /// What monsters drop; set once the boot tables are there.
    pub drop_tables: Arc<OnceLock<DropTables>>,
    /// What the chests hold; set together with the drops.
    pub treasure_chests: Arc<OnceLock<TreasureChests>>,
    /// The quest thread; `None` when the quest files are not there (quests are then off).
    pub quests: Option<crate::quest::host::QuestHost>,
    /// Last identity handed out to an object of the world (original `CHARACTER_MANAGER::AllocVID`).
    pub vid_counter: AtomicU32,
}

impl ServiceContext {
    /// Hands out the next world identity (VID); never 0.
    pub fn next_vid(&self) -> u32 {
        self.vid_counter.fetch_add(1, Ordering::Relaxed) + 1
    }
}
