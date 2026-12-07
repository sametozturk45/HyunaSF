//! The SQL side of the cache, abstracted so the cache logic is testable without a database.

use futures::future::BoxFuture;
use hyunasf_protocol::generated::tables::{ItemPriceListTable, PlayerItem, PlayerTable};

#[derive(Debug, thiserror::Error)]
pub enum PersistenceError {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

/// Writes cached records to MariaDB. Implemented by the SQL repositories (S4b/S4c).
///
/// Failures are reported to the cache only so they can be logged; like the original,
/// the cache never retries a failed write.
pub trait CachePersistence: Send + Sync {
    fn save_player<'a>(&'a self, player: &'a PlayerTable) -> BoxFuture<'a, Result<(), PersistenceError>>;
    fn save_item<'a>(&'a self, item: &'a PlayerItem) -> BoxFuture<'a, Result<(), PersistenceError>>;
    fn delete_item(&self, item_id: u32) -> BoxFuture<'_, Result<(), PersistenceError>>;
    /// Replaces the stored price list of the table's owner.
    fn save_price_list<'a>(&'a self, table: &'a ItemPriceListTable) -> BoxFuture<'a, Result<(), PersistenceError>>;
}

/// Persistence that discards everything (used until the SQL repositories exist and in unrelated tests).
#[derive(Debug, Default)]
pub struct NullPersistence;

impl CachePersistence for NullPersistence {
    fn save_player<'a>(&'a self, _player: &'a PlayerTable) -> BoxFuture<'a, Result<(), PersistenceError>> {
        Box::pin(async { Ok(()) })
    }
    fn save_item<'a>(&'a self, _item: &'a PlayerItem) -> BoxFuture<'a, Result<(), PersistenceError>> {
        Box::pin(async { Ok(()) })
    }
    fn delete_item(&self, _item_id: u32) -> BoxFuture<'_, Result<(), PersistenceError>> {
        Box::pin(async { Ok(()) })
    }
    fn save_price_list<'a>(&'a self, _table: &'a ItemPriceListTable) -> BoxFuture<'a, Result<(), PersistenceError>> {
        Box::pin(async { Ok(()) })
    }
}

/// MariaDB-backed persistence.
pub struct SqlCachePersistence {
    items: crate::repository::item::ItemRepository,
    players: crate::repository::player::PlayerRepository,
    price_lists: crate::repository::price_list::PriceListRepository,
}

impl SqlCachePersistence {
    pub fn new(
        items: crate::repository::item::ItemRepository,
        players: crate::repository::player::PlayerRepository,
        price_lists: crate::repository::price_list::PriceListRepository,
    ) -> Self {
        Self { items, players, price_lists }
    }
}

impl CachePersistence for SqlCachePersistence {
    fn save_player<'a>(&'a self, player: &'a PlayerTable) -> BoxFuture<'a, Result<(), PersistenceError>> {
        Box::pin(async move { Ok(self.players.save(player).await?) })
    }
    fn save_item<'a>(&'a self, item: &'a PlayerItem) -> BoxFuture<'a, Result<(), PersistenceError>> {
        Box::pin(async move { Ok(self.items.save(item).await?) })
    }
    fn delete_item(&self, item_id: u32) -> BoxFuture<'_, Result<(), PersistenceError>> {
        Box::pin(async move { Ok(self.items.delete(item_id).await?) })
    }
    fn save_price_list<'a>(&'a self, table: &'a ItemPriceListTable) -> BoxFuture<'a, Result<(), PersistenceError>> {
        Box::pin(async move { Ok(self.price_lists.replace_all(table.owner_id, crate::cache::price_list::entries_of(table)).await?) })
    }
}
