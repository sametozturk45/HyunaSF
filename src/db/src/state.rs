//! Shared service state.

use std::sync::{Arc, RwLock};

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_protocol::generated::tables::ItemIDRangeTable;
use hyunasf_protocol::generated::game_to_db::Setup;

use crate::boot::BootData;
use crate::cache::CacheService;
use crate::cache::persistence::SqlCachePersistence;
use crate::repository::affect::AffectRepository;
use crate::repository::character::CharacterRepository;
use crate::repository::horse_name::HorseNameRepository;
use crate::repository::guild::GuildRepository;
use crate::repository::safebox::SafeboxRepository;
use crate::repository::item::ItemRepository;
use crate::repository::price_list::PriceListRepository;
use crate::repository::priv_settings::PrivSettingsRepository;
use crate::repository::wallet::WalletRepository;
use crate::repository::wardrobe::WardrobeRepository;
use crate::priv_manager::PrivManager;
use crate::channel_status::ChannelStatusRegistry;
use crate::event_flags::EventFlagRegistry;
use crate::money_log::MoneyLogAggregator;
use crate::create_throttle::CreateThrottle;
use crate::repository::player::PlayerRepository;
use crate::repository::quest::QuestRepository;
use crate::config::DbServiceConfig;
use crate::item_award::ItemAwardRegistry;
use crate::item_id_range::{ItemIdRangeAllocator, OwnItemIds};
use crate::repository::item_award::ItemAwardRepository;
use crate::database::DatabasePools;
use crate::dispatch::{HandlerContext, HandlerError};
use crate::login::LoginRegistry;
use crate::peer::{PeerHandle, PeerId};
use crate::repository::account::AccountRepository;
use crate::repository::boot::BootRepository;

/// Observer for peer lifecycle events. The original `QUERY_SETUP` fans out to many systems
/// (parties, guilds, priv settings, event flags, marriage, login recovery); each later slice
/// registers one listener instead of `SETUP` knowing about all of them.
pub trait PeerLifecycleListener: Send + Sync {
    /// Called at the end of `GD_SETUP`. `trailing` holds the login records that follow the setup struct.
    fn on_peer_setup<'a>(
        &'a self,
        _context: &'a HandlerContext,
        _setup: &'a Setup,
        _trailing: &'a [u8],
    ) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async { Ok(()) })
    }

    /// Called after a peer's connection ended and it was removed from the registry.
    fn on_peer_disconnected<'a>(&'a self, _state: &'a DbState, _peer: &'a PeerHandle) -> BoxFuture<'a, ()> {
        Box::pin(async {})
    }
}

/// Observer for account session events. Later slices (the player cache, ...) react to logouts
/// without the login handlers knowing about them.
pub trait AccountSessionListener: Send + Sync {
    /// An account logged out; these are the ids of its character slots (empty slots omitted).
    fn on_account_logout(&self, _player_ids: &[u32]) {}
}

/// All connected peers, oldest first. Iteration for broadcasts is newest first, matching the
/// original `m_peerList.push_front`.
#[derive(Default)]
pub struct PeerRegistry {
    peers: RwLock<Vec<Arc<PeerHandle>>>,
    auth_peer: RwLock<Option<PeerId>>,
}

impl PeerRegistry {
    pub fn add(&self, peer: Arc<PeerHandle>) {
        self.peers.write().expect("peer registry poisoned").push(peer);
    }

    /// Removes the peer and clears the auth slot when it was the auth core.
    pub fn remove(&self, peer_id: PeerId) -> bool {
        let mut auth_peer = self.auth_peer.write().expect("peer registry poisoned");
        if *auth_peer == Some(peer_id) {
            *auth_peer = None;
        }
        let mut peers = self.peers.write().expect("peer registry poisoned");
        let before = peers.len();
        peers.retain(|peer| peer.id() != peer_id);
        peers.len() != before
    }

    pub fn find(&self, peer_id: PeerId) -> Option<Arc<PeerHandle>> {
        self.peers.read().expect("peer registry poisoned").iter().find(|peer| peer.id() == peer_id).cloned()
    }

    /// Snapshot of all peers, newest connection first.
    pub fn newest_first(&self) -> Vec<Arc<PeerHandle>> {
        self.peers.read().expect("peer registry poisoned").iter().rev().cloned().collect()
    }

    /// Original `ForwardPacket`: sends one frame (handle 0) to every set-up core, newest first.
    /// `except` skips a peer; a non-zero `channel` limits the delivery to that channel.
    pub fn forward(&self, header: u8, payload: &Bytes, except: Option<PeerId>, channel: u8) {
        for peer in self.newest_first() {
            let info = peer.info();
            if Some(peer.id()) == except || info.channel == 0 || (channel != 0 && info.channel != channel) {
                continue;
            }
            peer.send_raw(header, 0, payload.clone());
        }
    }

    /// Sends a frame to every set-up core; the requesting core gets it under the request's handle, the others
    /// under `others_handle` (original monarchy broadcasts answered the asker with its handle).
    pub fn forward_replying(&self, header: u8, payload: &Bytes, requester: PeerId, requester_handle: u32, others_handle: u32) {
        for peer in self.newest_first() {
            if peer.info().channel == 0 {
                continue;
            }
            let handle = if peer.id() == requester { requester_handle } else { others_handle };
            peer.send_raw(header, handle, payload.clone());
        }
    }

    /// Sends a frame (handle 0) to every connected peer, also those that did not register a channel.
    pub fn forward_to_every_peer(&self, header: u8, payload: &Bytes) {
        for peer in self.newest_first() {
            peer.send_raw(header, 0, payload.clone());
        }
    }

    pub fn len(&self) -> usize {
        self.peers.read().expect("peer registry poisoned").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn set_auth_peer(&self, peer_id: PeerId) {
        *self.auth_peer.write().expect("peer registry poisoned") = Some(peer_id);
    }

    pub fn auth_peer(&self) -> Option<Arc<PeerHandle>> {
        let auth_id = (*self.auth_peer.read().expect("peer registry poisoned"))?;
        self.peers.read().expect("peer registry poisoned").iter().find(|peer| peer.id() == auth_id).cloned()
    }
}

pub struct DbState {
    pub config: DbServiceConfig,
    pub pools: DatabasePools,
    pub peers: PeerRegistry,
    pub logins: LoginRegistry,
    pub accounts: AccountRepository,
    pub boot_tables: BootRepository,
    pub item_ids: ItemIdRangeAllocator,
    /// Write-behind cache for player rows and items.
    pub cache: Arc<CacheService>,
    /// Direct (uncached) item row access for safebox/mall writes.
    pub items: ItemRepository,
    pub players: PlayerRepository,
    pub characters: CharacterRepository,
    pub create_throttle: CreateThrottle,
    pub quests: QuestRepository,
    pub affects: AffectRepository,
    pub horse_names: HorseNameRepository,
    /// Party membership per channel (memory only).
    pub parties: std::sync::Mutex<crate::party::PartyRegistry>,
    /// Guild statistics, ranking and skill cooldowns, and their SQL access.
    pub guilds: std::sync::Mutex<crate::guild::GuildRegistry>,
    pub guild_store: GuildRepository,
    /// Event calendar and its SQL access.
    pub events: std::sync::Mutex<crate::event_manager::EventCalendar>,
    pub event_store: crate::repository::event_manager::EventRepository,
    /// Item shop catalog, its SQL access and the lock that serialises purchases.
    pub item_shop: std::sync::Mutex<crate::item_shop::ItemShopCatalog>,
    pub item_shop_store: crate::repository::item_shop::ItemShopRepository,
    pub item_shop_lock: tokio::sync::Mutex<()>,
    /// Guild lands and buildings with their SQL access.
    pub buildings: std::sync::Mutex<crate::building::BuildingBook>,
    pub building_store: crate::repository::building::BuildingRepository,
    /// Monarchs, treasuries, candidates and votes with their SQL access.
    pub monarchy: std::sync::Mutex<crate::monarch::MonarchBook>,
    pub monarch_store: crate::repository::monarch::MonarchRepository,
    /// Couples, running weddings and the marriage table access.
    pub marriages: std::sync::Mutex<crate::marriage::MarriageBook>,
    pub weddings: std::sync::Mutex<crate::marriage::WeddingBoard>,
    pub marriage_store: crate::repository::marriage::MarriageRepository,
    /// Open declarations, running wars and war timers.
    pub war_board: std::sync::Mutex<crate::guild_war::GuildWarBoard>,
    /// Reserved wars with their bets, the formulas that rate them, locale based timings and their SQL access.
    pub war_reservations: std::sync::Mutex<crate::guild_reservation::ReservationBook>,
    pub war_formulas: std::sync::Mutex<crate::guild_reservation::WarFormulas>,
    pub war_timings: crate::guild_reservation::WarTimings,
    pub guild_war_store: crate::repository::guild_war::GuildWarRepository,
    /// Queued rewards (`item_award`): in-memory registry, its SQL access and the lock that serialises deliveries.
    pub item_awards: ItemAwardRegistry,
    pub item_award_store: ItemAwardRepository,
    pub award_delivery: tokio::sync::Mutex<()>,
    /// Item ids the db hands out itself.
    pub own_item_ids: OwnItemIds,
    pub safeboxes: SafeboxRepository,
    /// The looks of the accounts and characters.
    pub wardrobes: WardrobeRepository,
    pub price_lists: PriceListRepository,
    pub wallet: WalletRepository,
    pub event_flags: EventFlagRegistry,
    pub channel_status: ChannelStatusRegistry,
    pub money_log: MoneyLogAggregator,
    pub privs: std::sync::Mutex<PrivManager>,
    pub priv_settings: PrivSettingsRepository,
    /// Rows for the log database; without one they are left out.
    pub game_log: crate::game_log::GameLog,
    /// Who is in the game on which core.
    pub presence: crate::presence::PresenceRegistry,
    /// Orders of the management the cores have not answered yet.
    pub core_orders: crate::management::orders::CoreOrders,
    /// Tables served in `DG_BOOT`; `None` until the first load finished.
    boot_data: RwLock<Option<Arc<BootData>>>,
    peer_listeners: Vec<Arc<dyn PeerLifecycleListener>>,
    account_listeners: Vec<Arc<dyn AccountSessionListener>>,
}

impl DbState {
    pub fn new(config: DbServiceConfig, pools: DatabasePools) -> Self {
        let accounts = AccountRepository::new(pools.player.clone(), config.table_postfix.clone());
        let (pools_for_ids, table_postfix) = (pools.player.clone(), config.table_postfix.clone());
        let boot_tables = BootRepository::new(pools.player.clone(), pools.common.clone(), config.table_postfix.clone());
        let items = ItemRepository::new(pools.player.clone(), &config.table_postfix);
        let players = PlayerRepository::new(pools.player.clone(), &config.table_postfix);
        let quests = QuestRepository::new(pools.player.clone(), &config.table_postfix);
        let affects = AffectRepository::new(pools.player.clone(), &config.table_postfix);
        let horse_names = HorseNameRepository::new(pools.player.clone());
        let item_award_store = ItemAwardRepository::new(pools.player.clone(), &config.table_postfix);
        let safeboxes = SafeboxRepository::new(pools.player.clone(), &config.table_postfix);
        let guild_store = GuildRepository::new(pools.player.clone(), &config.table_postfix);
        let event_store = crate::repository::event_manager::EventRepository::new(pools.player.clone());
        let item_shop_store = crate::repository::item_shop::ItemShopRepository::new(pools.player.clone());
        let building_store = crate::repository::building::BuildingRepository::new(pools.player.clone(), &config.table_postfix);
        let monarch_store = crate::repository::monarch::MonarchRepository::new(pools.player.clone(), &config.table_postfix);
        let marriage_store = crate::repository::marriage::MarriageRepository::new(pools.player.clone(), &config.table_postfix);
        let guild_war_store = crate::repository::guild_war::GuildWarRepository::new(pools.player.clone(), &config.table_postfix);
        let (war_formulas, formula_problems) = crate::guild_reservation::WarFormulas::new(&config.poly_power, &config.poly_handicap);
        for problem in formula_problems {
            tracing::error!("{problem}");
        }
        let war_timings = crate::guild_reservation::WarTimings::for_locale(&config.charset);
        let priv_settings = PrivSettingsRepository::new(pools.common.clone());
        let wallet = WalletRepository::new(pools.account.clone());
        let characters = CharacterRepository::new(pools.player.clone(), config.table_postfix.clone());
        let wardrobes = WardrobeRepository::new(pools.player.clone(), &config.table_postfix);
        let price_lists = PriceListRepository::new(pools.player.clone(), &config.table_postfix);
        let cache = Arc::new(CacheService::new(config.cache, Arc::new(SqlCachePersistence::new(items.clone(), players.clone(), price_lists.clone()))));
        Self {
            config,
            pools,
            peers: PeerRegistry::default(),
            logins: LoginRegistry::default(),
            accounts,
            boot_tables,
            item_ids: ItemIdRangeAllocator::new(pools_for_ids, table_postfix),
            cache,
            items,
            players,
            characters,
            create_throttle: CreateThrottle::default(),
            quests,
            affects,
            horse_names,
            parties: std::sync::Mutex::new(crate::party::PartyRegistry::default()),
            guilds: std::sync::Mutex::new(crate::guild::GuildRegistry::default()),
            guild_store,
            events: std::sync::Mutex::new(crate::event_manager::EventCalendar::default()),
            event_store,
            item_shop: std::sync::Mutex::new(crate::item_shop::ItemShopCatalog::default()),
            item_shop_store,
            item_shop_lock: tokio::sync::Mutex::new(()),
            buildings: std::sync::Mutex::new(crate::building::BuildingBook::default()),
            building_store,
            monarchy: std::sync::Mutex::new(crate::monarch::MonarchBook::default()),
            monarch_store,
            marriages: std::sync::Mutex::new(crate::marriage::MarriageBook::default()),
            weddings: std::sync::Mutex::new(crate::marriage::WeddingBoard::default()),
            marriage_store,
            war_board: std::sync::Mutex::new(crate::guild_war::GuildWarBoard::default()),
            war_reservations: std::sync::Mutex::new(crate::guild_reservation::ReservationBook::default()),
            war_formulas: std::sync::Mutex::new(war_formulas),
            war_timings,
            guild_war_store,
            item_awards: ItemAwardRegistry::default(),
            item_award_store,
            award_delivery: tokio::sync::Mutex::new(()),
            own_item_ids: OwnItemIds::default(),
            safeboxes,
            wardrobes,
            price_lists,
            wallet,
            event_flags: EventFlagRegistry::default(),
            channel_status: ChannelStatusRegistry::default(),
            money_log: MoneyLogAggregator::default(),
            privs: std::sync::Mutex::new(PrivManager::default()),
            priv_settings,
            game_log: Default::default(),
            presence: Default::default(),
            core_orders: Default::default(),
            boot_data: RwLock::new(None),
            peer_listeners: Vec::new(),
            account_listeners: Vec::new(),
        }
    }

    /// Replaces the cache (used to inject the SQL-backed persistence or a test double).
    pub fn with_cache(mut self, cache: Arc<CacheService>) -> Self {
        self.cache = cache;
        self
    }

    pub fn with_game_log(mut self, game_log: crate::game_log::GameLog) -> Self {
        self.game_log = game_log;
        self
    }

    pub fn with_peer_listener(mut self, listener: Arc<dyn PeerLifecycleListener>) -> Self {
        self.peer_listeners.push(listener);
        self
    }

    pub fn with_account_listener(mut self, listener: Arc<dyn AccountSessionListener>) -> Self {
        self.account_listeners.push(listener);
        self
    }

    /// Current boot tables, if loaded.
    pub fn boot_data(&self) -> Option<Arc<BootData>> {
        self.boot_data.read().expect("boot data poisoned").clone()
    }

    /// Original `LoadEventFlag`: reads the persisted event flags into RAM.
    pub async fn load_event_flags(&self) -> Result<(), sqlx::Error> {
        self.event_flags.load(self.quests.load_event_flags().await?);
        Ok(())
    }

    pub fn set_boot_data(&self, data: BootData) {
        *self.boot_data.write().expect("boot data poisoned") = Some(Arc::new(data));
    }

    /// Item id ranges currently held by connected cores (working and spare), for collision checks.
    pub fn item_ranges_in_use(&self) -> Vec<ItemIDRangeTable> {
        self.peers.newest_first().iter().flat_map(|peer| {
            let (working, spare) = peer.item_ranges();
            [working, spare]
        }).collect()
    }

    pub fn listeners(&self) -> &[Arc<dyn PeerLifecycleListener>] {
        &self.peer_listeners
    }

    pub fn account_listeners(&self) -> &[Arc<dyn AccountSessionListener>] {
        &self.account_listeners
    }
}
