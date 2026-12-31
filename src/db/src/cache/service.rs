//! Facade over the player cache, item cache and logout tracker, plus the periodic flusher.
//!
//! Locking: the state lives behind one short-lived `std::sync::Mutex`. SQL writes are collected under the
//! lock and executed after it was released, so the lock is never held across an `await`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use hyunasf_protocol::generated::tables::{ItemPriceInfo, ItemPriceListTable, PlayerItem, PlayerTable};
use tokio::sync::watch;
use tokio::time::Instant;
use tracing::{debug, error, info};

use super::item::{ItemCache, ItemWrite};
use super::persistence::{CachePersistence, NullPersistence};
use super::player::{LogoutTracker, PlayerCache};
use super::price_list::PriceListCache;
use super::settings::CacheSettings;

/// How often the flusher runs (original: the db main loop ticks once per second).
const FLUSH_TICK_INTERVAL: Duration = Duration::from_secs(1);

struct CacheState {
    players: PlayerCache,
    items: ItemCache,
    price_lists: PriceListCache,
    logouts: LogoutTracker,
    /// Items the flusher took out to write and has not written yet, by id. Whoever deletes such an item or writes it
    /// past the cache takes it back from here ([`CacheService::write_item_now`]).
    outgoing_items: BTreeMap<u32, ItemWrite>,
}

impl CacheState {
    fn queue_items(&mut self, writes: Vec<ItemWrite>) {
        self.outgoing_items.extend(writes.into_iter().map(|write| (write.item_id(), write)));
    }
}

pub struct CacheService {
    state: Mutex<CacheState>,
    persistence: Arc<dyn CachePersistence>,
    settings: CacheSettings,
    /// Held for writing while the management changes a character that is not in the game or writes the rows of one at
    /// once ([`Self::write_character`]), for reading by whoever loads a character, writes cached rows or writes and
    /// deletes items past the cache. Without it a row that was taken out to be written could land on top of the
    /// change, or bring a deleted item back.
    stored_characters: tokio::sync::RwLock<()>,
    /// Held while one item row is written or deleted, so the writes of the same item keep their order.
    item_row: tokio::sync::Mutex<()>,
}

impl CacheService {
    pub fn new(settings: CacheSettings, persistence: Arc<dyn CachePersistence>) -> Self {
        Self {
            state: Mutex::new(CacheState {
                players: PlayerCache::new(settings.player_flush_seconds),
                items: ItemCache::new(settings.item_flush_seconds),
                price_lists: PriceListCache::new(settings.price_list_flush_seconds),
                logouts: LogoutTracker::new(settings.logout_linger_seconds),
                outgoing_items: BTreeMap::new(),
            }),
            persistence,
            settings,
            stored_characters: tokio::sync::RwLock::default(),
            item_row: tokio::sync::Mutex::default(),
        }
    }

    /// Service that never writes anywhere (tests, or before SQL persistence exists).
    pub fn without_persistence(settings: CacheSettings) -> Self {
        Self::new(settings, Arc::new(NullPersistence))
    }

    fn lock(&self) -> MutexGuard<'_, CacheState> {
        self.state.lock().expect("cache state poisoned")
    }

    // ---- changing stored characters ---------------------------------------------------------------

    /// For whoever loads a character: nobody changes a stored one meanwhile.
    pub async fn use_stored_characters(&self) -> tokio::sync::RwLockReadGuard<'_, ()> {
        self.stored_characters.read().await
    }

    /// For whoever changes a character that is not in the game: until the guard is dropped nobody loads one and this
    /// cache writes nothing on its own.
    pub async fn edit_stored_characters(&self) -> tokio::sync::RwLockWriteGuard<'_, ()> {
        self.stored_characters.write().await
    }

    // ---- players -------------------------------------------------------------------------------

    pub fn put_player(&self, player: PlayerTable) {
        self.lock().players.put(player, Instant::now());
    }

    pub fn insert_loaded_player(&self, player: PlayerTable) {
        self.lock().players.insert_loaded(player, Instant::now());
    }

    pub fn get_player(&self, player_id: u32) -> Option<PlayerTable> {
        self.lock().players.get(player_id, Instant::now())
    }

    /// Original `GetPlayerCache(..)->Get(false)`: no access time refresh (used when building character lists).
    pub fn peek_player(&self, player_id: u32) -> Option<PlayerTable> {
        self.lock().players.peek(player_id)
    }

    /// Cached row for `GD_PLAYER_LOAD`, with `logoff_interval` filled in.
    pub fn get_player_for_load(&self, player_id: u32) -> Option<PlayerTable> {
        self.lock().players.get_for_load(player_id, Instant::now())
    }

    pub fn has_owner_set(&self, owner: u32) -> bool {
        self.lock().items.has_owner_set(owner)
    }

    /// Original `QUERY_FLUSH_CACHE`: writes the player row now when dirty.
    pub async fn flush_player(&self, player_id: u32) {
        let _writing = self.use_stored_characters().await;
        let write = self.lock().players.flush(player_id, Instant::now());
        if let Some(player) = write {
            self.write_player(&player).await;
        }
    }

    /// Writes the changed row and the changed items of a character now, as the management promises. Alone: an older
    /// state of a row that somebody else is writing cannot land on top of these. What the database refuses stays
    /// marked as changed, so the ordinary flush tries again; the original gives up on such a row.
    pub async fn write_character(&self, player_id: u32) {
        let _alone = self.edit_stored_characters().await;
        let (player, items) = {
            let now = Instant::now();
            let mut state = self.lock();
            (state.players.flush(player_id, now), state.items.collect_owner_writes(player_id, now))
        };
        if let Some(player) = player
            && !self.write_player(&player).await
        {
            self.lock().players.mark_unsaved(player_id);
        }
        for write in items {
            let item_id = write.item_id();
            if !self.execute_item_write(write).await {
                self.lock().items.mark_unsaved(item_id);
            }
        }
    }

    // ---- items ---------------------------------------------------------------------------------

    pub fn open_owner_set(&self, owner: u32) {
        self.lock().items.open_owner_set(owner);
    }

    pub fn insert_loaded_item(&self, item: PlayerItem) {
        self.lock().items.insert_loaded(item, Instant::now());
    }

    pub fn get_item(&self, item_id: u32) -> Option<PlayerItem> {
        self.lock().items.get(item_id, Instant::now())
    }

    pub fn items_of_owner(&self, owner: u32) -> Vec<PlayerItem> {
        self.lock().items.items_of_owner(owner, Instant::now())
    }

    /// Original `PutItemCache`: caches the change, or writes it now when the owner has no cache set.
    pub async fn put_item(&self, item: PlayerItem) {
        let _writing = self.use_stored_characters().await;
        let write = self.lock().items.put(item, Instant::now());
        if let Some(write) = write {
            self.write_item_now(write).await;
        }
    }

    /// Writes an item of a window the cache does not keep (safebox, mall, ...); a cached copy would later overwrite it.
    pub async fn save_item_directly(&self, item: PlayerItem) {
        let _writing = self.use_stored_characters().await;
        self.lock().items.evict(item.id);
        self.write_item_now(ItemWrite::Save(item)).await;
    }

    /// Original `QUERY_ITEM_FLUSH`: writes one cached item now if it is dirty.
    pub async fn flush_item(&self, item_id: u32) {
        let _writing = self.use_stored_characters().await;
        let write = self.lock().items.flush_item(item_id, Instant::now());
        if let Some(write) = write {
            self.write_item_now(write).await;
        }
    }

    /// Original `QUERY_ITEM_DESTROY`: deletes the row immediately.
    pub async fn destroy_item(&self, item_id: u32) {
        let _writing = self.use_stored_characters().await;
        let write = self.lock().items.destroy(item_id);
        self.write_item_now(write).await;
    }

    /// Gives an item up for something else the database does in one transaction with the deletion of its row (`exchange`).
    /// Nothing happens (`None`) unless `owner` has that very item. The cached copy is dropped only when `is_done` says that
    /// the transaction went through, together with an older state that waits to be written; until then nobody writes an
    /// item, so neither the item nor what it was given up for can be lost or be there twice.
    pub async fn exchange_item<T>(&self, item_id: u32, owner: u32, vnum: u32, exchange: impl Future<Output = T>, is_done: impl FnOnce(&T) -> bool) -> Option<T> {
        let _writing = self.use_stored_characters().await;
        let _row = self.item_row.lock().await;
        // Every item of a character that is in the game is cached.
        self.get_item(item_id).filter(|item| item.owner == owner && item.vnum == vnum)?;
        let result = exchange.await;
        if is_done(&result) {
            let mut state = self.lock();
            state.outgoing_items.remove(&item_id);
            state.items.evict(item_id);
        }
        Some(result)
    }

    /// Drops an item from the cache without writing (safebox/mall items are written directly by their handler).
    pub fn evict_item(&self, item_id: u32) {
        self.lock().items.evict(item_id);
    }

    /// Character deletion: forget the player row (unwritten) and delete its cached items from SQL.
    pub async fn discard_character(&self, player_id: u32) {
        let _writing = self.use_stored_characters().await;
        let writes = {
            let mut state = self.lock();
            state.players.discard(player_id);
            state.logouts.forget(player_id);
            state.outgoing_items.retain(|_, write| !matches!(write, ItemWrite::Save(item) if item.owner == player_id));
            state.items.discard_owner_set(player_id)
        };
        for write in writes {
            self.write_item_now(write).await;
        }
        // The flusher may be at an item of the character: the caller deletes the rows next, so that one has to land first.
        drop(self.item_row.lock().await);
    }

    // ---- my shop price lists --------------------------------------------------------------------

    /// Cached price list of a shop owner (no access time refresh), if any.
    pub fn peek_price_list(&self, owner_id: u32) -> Option<ItemPriceListTable> {
        self.lock().price_lists.peek(owner_id)
    }

    /// Stores a price list read from SQL as clean cache content.
    pub fn insert_loaded_price_list(&self, owner_id: u32, entries: &[ItemPriceInfo]) {
        self.lock().price_lists.insert_loaded(owner_id, entries, Instant::now());
    }

    /// Merges an update into the cached list (it must be cached; returns false otherwise).
    pub fn update_price_list(&self, owner_id: u32, update: &[ItemPriceInfo]) -> bool {
        self.lock().price_lists.update(owner_id, update, Instant::now())
    }

    // ---- logout lifecycle ----------------------------------------------------------------------

    /// Original `InsertLogoutPlayer`.
    pub fn record_logout(&self, player_id: u32) {
        self.lock().logouts.record(player_id, Instant::now());
    }

    /// Original `PLAYER_LOAD`: the player is back, its cache must not be dropped.
    pub fn cancel_logout(&self, player_id: u32) {
        self.lock().logouts.forget(player_id);
    }

    pub fn is_logout_pending(&self, player_id: u32) -> bool {
        self.lock().logouts.contains(player_id)
    }

    // ---- periodic work -------------------------------------------------------------------------

    /// One flusher pass (original `Process` timers): players, then items, then expired logouts.
    pub async fn tick(&self) {
        let _writing = self.use_stored_characters().await;
        let now = Instant::now();
        let (player_writes, expired_logouts, price_list_writes) = {
            let mut state = self.lock();
            let player_actions = state.players.collect_due(now);
            let mut player_writes = Vec::new();
            let mut item_writes = Vec::new();
            for action in player_actions {
                player_writes.extend(action.write);
                if action.flush_owner_items {
                    item_writes.extend(state.items.collect_owner_writes(action.player_id, now));
                }
            }
            item_writes.extend(state.items.collect_due_writes(now, self.settings.flush_limit_per_second));
            let expired = state.logouts.expired(now);
            let price_lists = state.price_lists.collect_due(now);
            state.queue_items(item_writes);
            (player_writes, expired, price_lists)
        };

        for player in &player_writes {
            self.write_player(player).await;
        }
        self.write_outgoing_items().await;
        for player_id in expired_logouts {
            self.drop_logged_out_player(player_id).await;
        }
        for table in &price_list_writes {
            self.write_price_list(table).await;
        }
    }

    /// Original `UpdateLogoutPlayer`: writes the player's items and row, then drops them from the cache.
    ///
    /// Dropped only once they are in the database: a player who comes back during the writing still finds the current
    /// state in the cache, and then keeps it (`PLAYER_LOAD` cancels the logout before it reads anything).
    async fn drop_logged_out_player(&self, player_id: u32) {
        let player_write = {
            let now = Instant::now();
            let mut state = self.lock();
            if !state.logouts.is_expired(player_id, now) {
                return;
            }
            let item_writes = state.items.collect_owner_writes(player_id, now);
            state.queue_items(item_writes);
            state.players.flush(player_id, now)
        };
        self.write_outgoing_items().await;
        if let Some(player) = player_write {
            self.write_player(&player).await;
        }

        let now = Instant::now();
        let mut state = self.lock();
        // Back in the game, deleted, or changed once more: the next pass looks at it again when it is still logged out.
        if !state.logouts.is_expired(player_id, now) || state.players.has_unsaved(player_id) || state.items.has_unsaved(player_id) {
            return;
        }
        state.logouts.forget(player_id);
        state.items.close_owner_set(player_id, now);
        state.players.evict(player_id, now);
        debug!(player_id, "dropped cache of logged-out player");
    }

    /// Writes every dirty record (clean shutdown, original `Destroy`).
    pub async fn flush_all(&self) {
        let _writing = self.use_stored_characters().await;
        let now = Instant::now();
        let (players, items, price_lists) = {
            let mut state = self.lock();
            let items = state.items.collect_all_writes(now);
            let item_count = items.len();
            state.queue_items(items);
            (state.players.collect_all(now), item_count, state.price_lists.collect_all(now))
        };
        info!(players = players.len(), items, price_lists = price_lists.len(), "flushing caches");
        for player in &players {
            self.write_player(player).await;
        }
        self.write_outgoing_items().await;
        for table in &price_lists {
            self.write_price_list(table).await;
        }
    }

    /// Runs [`Self::tick`] every second until `shutdown` turns true, then flushes everything.
    pub async fn run_flusher(self: Arc<Self>, mut shutdown: watch::Receiver<bool>) {
        let mut interval = tokio::time::interval(FLUSH_TICK_INTERVAL);
        loop {
            tokio::select! {
                _ = interval.tick() => self.tick().await,
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        break;
                    }
                }
            }
        }
        self.flush_all().await;
    }

    // ---- SQL execution (errors are logged and, but for `write_character`, dropped like in the original) ----

    /// `false` when the database refused it.
    async fn write_player(&self, player: &PlayerTable) -> bool {
        let result = self.persistence.save_player(player).await;
        if let Err(error) = &result {
            error!(player_id = player.id, %error, "player cache flush failed");
        }
        result.is_ok()
    }

    /// Writes the queued items one by one. An item is taken from the queue only when its turn comes: until then it can
    /// be taken back.
    async fn write_outgoing_items(&self) {
        loop {
            let _row = self.item_row.lock().await;
            let next = self.lock().outgoing_items.pop_first();
            let Some((_, write)) = next else { return };
            self.execute_item_write(write).await;
        }
    }

    /// Writes or deletes an item at once, after the flusher finished the row it is at. An older state of the item that
    /// still waits in the queue is dropped: written later it would bring a deleted item back.
    async fn write_item_now(&self, write: ItemWrite) {
        self.lock().outgoing_items.remove(&write.item_id());
        let _row = self.item_row.lock().await;
        self.execute_item_write(write).await;
    }

    async fn write_price_list(&self, table: &ItemPriceListTable) {
        if let Err(error) = self.persistence.save_price_list(table).await {
            error!(owner_id = table.owner_id, %error, "price list cache flush failed");
        }
    }

    /// `false` when the database refused it.
    async fn execute_item_write(&self, write: ItemWrite) -> bool {
        let result = match &write {
            ItemWrite::Save(item) => self.persistence.save_item(item).await,
            ItemWrite::Delete(item_id) => self.persistence.delete_item(*item_id).await,
        };
        if let Err(error) = &result {
            error!(item_id = write.item_id(), %error, "item cache flush failed");
        }
        result.is_ok()
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/db/cache/service.rs"]
mod tests;
