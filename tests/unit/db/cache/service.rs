//! Unit tests of `src/db/src/cache/service.rs`; compiled into that module as its `tests` child.

use std::sync::Mutex as StdMutex;

use futures::future::BoxFuture;

use super::*;
use crate::cache::persistence::PersistenceError;

/// Records every write so tests can assert on what reached "SQL".
#[derive(Default)]
struct RecordingPersistence {
    log: StdMutex<Vec<String>>,
    /// The database refuses everything while this is set.
    is_down: std::sync::atomic::AtomicBool,
    /// How long saving an item takes.
    item_delay: StdMutex<Duration>,
}

impl RecordingPersistence {
    fn entries(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    fn result(&self) -> Result<(), PersistenceError> {
        if self.is_down.load(std::sync::atomic::Ordering::Relaxed) { Err(PersistenceError::Database(sqlx::Error::PoolClosed)) } else { Ok(()) }
    }
}

impl CachePersistence for RecordingPersistence {
    fn save_player<'a>(&'a self, player: &'a PlayerTable) -> BoxFuture<'a, Result<(), PersistenceError>> {
        self.log.lock().unwrap().push(format!("player {}", player.id));
        Box::pin(async { self.result() })
    }
    fn save_item<'a>(&'a self, item: &'a PlayerItem) -> BoxFuture<'a, Result<(), PersistenceError>> {
        Box::pin(async {
            let delay = *self.item_delay.lock().unwrap();
            tokio::time::sleep(delay).await;
            // Recorded when it reaches the table, not when it is sent.
            self.log.lock().unwrap().push(format!("item {}", item.id));
            self.result()
        })
    }
    fn delete_item(&self, item_id: u32) -> BoxFuture<'_, Result<(), PersistenceError>> {
        self.log.lock().unwrap().push(format!("delete {item_id}"));
        Box::pin(async { Ok(()) })
    }
    fn save_price_list<'a>(&'a self, table: &'a ItemPriceListTable) -> BoxFuture<'a, Result<(), PersistenceError>> {
        self.log.lock().unwrap().push(format!("prices {}", table.owner_id));
        Box::pin(async { Ok(()) })
    }
}

fn service() -> (Arc<RecordingPersistence>, CacheService) {
    let persistence = Arc::new(RecordingPersistence::default());
    (persistence.clone(), CacheService::new(CacheSettings::default(), persistence))
}

fn player(id: u32) -> PlayerTable {
    PlayerTable { id, ..PlayerTable::default() }
}

fn item(id: u32, owner: u32) -> PlayerItem {
    PlayerItem { id, owner, vnum: 10, ..PlayerItem::default() }
}

#[tokio::test(start_paused = true)]
async fn nothing_is_written_before_the_flush_timeouts() {
    let (persistence, cache) = service();
    cache.put_player(player(1));
    cache.open_owner_set(1);
    cache.put_item(item(5, 1)).await;
    tokio::time::advance(Duration::from_secs(299)).await;
    cache.tick().await;
    assert!(persistence.entries().is_empty());
}

#[tokio::test(start_paused = true)]
async fn items_flush_at_300_seconds_and_players_at_420() {
    let (persistence, cache) = service();
    cache.put_player(player(1));
    cache.open_owner_set(1);
    cache.put_item(item(5, 1)).await;
    tokio::time::advance(Duration::from_secs(301)).await;
    cache.tick().await;
    assert_eq!(persistence.entries(), vec!["item 5"]);
    // Keep the player "in use" so only the flush timeout (not the idle timeout) applies.
    cache.get_player(1);
    tokio::time::advance(Duration::from_secs(120)).await;
    cache.tick().await;
    assert_eq!(persistence.entries(), vec!["item 5", "player 1"]);
}

#[tokio::test(start_paused = true)]
async fn item_without_set_is_written_at_once() {
    let (persistence, cache) = service();
    cache.put_item(item(5, 1)).await;
    assert_eq!(persistence.entries(), vec!["item 5"]);
}

#[tokio::test(start_paused = true)]
async fn logout_flushes_and_drops_after_ten_minutes() {
    let (persistence, cache) = service();
    cache.put_player(player(1));
    cache.open_owner_set(1);
    cache.put_item(item(5, 1)).await;
    cache.record_logout(1);
    tokio::time::advance(Duration::from_secs(601)).await;
    cache.tick().await;
    let entries = persistence.entries();
    // The idle timeout fired first, then the logout expiry evicted everything; nothing is lost or duplicated.
    assert!(entries.contains(&"item 5".to_string()) && entries.contains(&"player 1".to_string()), "{entries:?}");
    assert!(cache.get_player(1).is_none());
    assert!(cache.get_item(5).is_none());
    assert!(!cache.is_logout_pending(1));
}

#[tokio::test(start_paused = true)]
async fn returning_player_keeps_its_cache() {
    let (_persistence, cache) = service();
    cache.put_player(player(1));
    cache.record_logout(1);
    cache.cancel_logout(1);
    tokio::time::advance(Duration::from_secs(700)).await;
    cache.get_player(1);
    cache.tick().await;
    assert!(cache.get_player(1).is_some());
}

#[tokio::test(start_paused = true)]
async fn flush_all_writes_everything_dirty_once() {
    let (persistence, cache) = service();
    cache.put_player(player(1));
    cache.open_owner_set(1);
    cache.put_item(item(5, 1)).await;
    cache.flush_all().await;
    cache.flush_all().await;
    assert_eq!(persistence.entries(), vec!["player 1", "item 5"]);
}

#[tokio::test(start_paused = true)]
async fn flusher_task_flushes_on_shutdown() {
    let (persistence, cache) = service();
    let cache = Arc::new(cache);
    cache.put_player(player(1));
    let (sender, receiver) = watch::channel(false);
    let task = tokio::spawn(cache.clone().run_flusher(receiver));
    sender.send(true).unwrap();
    task.await.unwrap();
    assert_eq!(persistence.entries(), vec!["player 1"]);
}

#[tokio::test(start_paused = true)]
async fn price_lists_flush_after_540_seconds_and_on_shutdown() {
    let (persistence, cache) = service();
    let entry = |vnum| ItemPriceInfo { vnum, price: 5 };
    cache.insert_loaded_price_list(3, &[entry(1)]);
    assert!(cache.update_price_list(3, &[entry(2)]));
    assert!(!cache.update_price_list(4, &[entry(2)]));
    tokio::time::advance(Duration::from_secs(540)).await;
    cache.tick().await;
    assert!(persistence.entries().is_empty());
    tokio::time::advance(Duration::from_secs(1)).await;
    cache.tick().await;
    assert_eq!(persistence.entries(), vec!["prices 3"]);
    assert!(cache.peek_price_list(3).is_none(), "flushed lists leave the cache");

    cache.insert_loaded_price_list(5, &[entry(1)]);
    cache.update_price_list(5, &[entry(9)]);
    cache.flush_all().await;
    assert_eq!(persistence.entries(), vec!["prices 3", "prices 5"]);
}

#[tokio::test(start_paused = true)]
async fn nothing_is_written_while_a_stored_character_is_changed() {
    let (persistence, cache) = service();
    cache.put_player(player(1));
    let cache = Arc::new(cache);
    let held = cache.edit_stored_characters().await;
    let flushing = tokio::spawn({
        let cache = Arc::clone(&cache);
        async move { cache.flush_all().await }
    });
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(persistence.entries().is_empty());
    drop(held);
    flushing.await.unwrap();
    assert_eq!(persistence.entries(), ["player 1"]);
}

#[tokio::test(start_paused = true)]
async fn the_changed_rows_of_one_character_are_written_at_once() {
    let (persistence, cache) = service();
    for id in [1, 2] {
        cache.put_player(player(id));
        cache.open_owner_set(id);
        cache.put_item(item(id * 10, id)).await;
        cache.insert_loaded_item(item(id * 10 + 1, id));
    }
    cache.write_character(1).await;
    assert_eq!(persistence.entries(), ["player 1", "item 10"], "neither the other character nor the unchanged item");
    cache.write_character(1).await;
    assert_eq!(persistence.entries().len(), 2, "nothing is left to write");
}

#[tokio::test(start_paused = true)]
async fn a_character_the_database_refused_is_written_later() {
    let (persistence, cache) = service();
    cache.put_player(player(1));
    cache.open_owner_set(1);
    cache.put_item(item(5, 1)).await;
    persistence.is_down.store(true, std::sync::atomic::Ordering::Relaxed);
    cache.write_character(1).await;
    persistence.is_down.store(false, std::sync::atomic::Ordering::Relaxed);
    cache.flush_all().await;
    cache.flush_all().await;
    assert_eq!(persistence.entries(), ["player 1", "item 5", "player 1", "item 5"]);
}

/// A row that is on its way to the database must not come back after its item was deleted.
#[tokio::test(start_paused = true)]
async fn an_item_is_not_deleted_while_a_character_is_written() {
    let (persistence, cache) = service();
    let cache = Arc::new(cache);
    let held = cache.edit_stored_characters().await;
    let deleting = tokio::spawn({
        let cache = Arc::clone(&cache);
        async move { cache.destroy_item(5).await }
    });
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(persistence.entries().is_empty());
    drop(held);
    deleting.await.unwrap();
    assert_eq!(persistence.entries(), ["delete 5"]);
}

/// The flusher is busy with item 5, item 6 waits for its turn. Returns what reached the database in the end.
async fn while_the_flusher_writes(meanwhile: impl AsyncFnOnce(&CacheService)) -> Vec<String> {
    let (persistence, cache) = service();
    let cache = Arc::new(cache);
    cache.open_owner_set(1);
    cache.put_item(item(5, 1)).await;
    cache.put_item(item(6, 1)).await;
    *persistence.item_delay.lock().unwrap() = Duration::from_secs(1);
    tokio::time::advance(Duration::from_secs(301)).await;
    let flushing = tokio::spawn({
        let cache = Arc::clone(&cache);
        async move { cache.tick().await }
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    meanwhile(&cache).await;
    flushing.await.unwrap();
    persistence.entries()
}

#[tokio::test(start_paused = true)]
async fn an_item_deleted_while_its_row_is_being_written_stays_deleted() {
    assert_eq!(while_the_flusher_writes(async |cache| cache.destroy_item(5).await).await, ["item 5", "delete 5", "item 6"]);
}

#[tokio::test(start_paused = true)]
async fn an_item_deleted_before_its_turn_is_not_written_any_more() {
    assert_eq!(while_the_flusher_writes(async |cache| cache.destroy_item(6).await).await, ["item 5", "delete 6"]);
}

/// An item put into the storage: its old place in the inventory must not be written after the new one.
#[tokio::test(start_paused = true)]
async fn an_item_written_past_the_cache_is_not_overwritten_by_its_older_state() {
    assert_eq!(while_the_flusher_writes(async |cache| cache.save_item_directly(item(6, 1)).await).await, ["item 5", "item 6"]);
}

#[tokio::test(start_paused = true)]
async fn the_items_of_a_deleted_character_are_not_written_any_more() {
    assert_eq!(while_the_flusher_writes(async |cache| cache.discard_character(1).await).await, ["item 5", "delete 5", "delete 6"]);
}

/// Ten minutes after the logout of character 1 its row and its items 5 and 6 are written, a second per item. Something
/// happens while item 5 is on its way; returns the cache after that pass and what reached the database.
async fn during_the_last_flush_of_a_logout(meanwhile: impl AsyncFnOnce(&CacheService)) -> (Arc<CacheService>, Arc<RecordingPersistence>) {
    let persistence = Arc::new(RecordingPersistence::default());
    // Without the ordinary flushes everything waits for the logout.
    let settings = CacheSettings { flush_limit_per_second: 0, player_flush_seconds: 1800, ..CacheSettings::default() };
    let cache = Arc::new(CacheService::new(settings, persistence.clone()));
    cache.put_player(PlayerTable { level: 50, ..player(1) });
    cache.open_owner_set(1);
    cache.put_item(item(5, 1)).await;
    cache.put_item(item(6, 1)).await;
    cache.record_logout(1);
    *persistence.item_delay.lock().unwrap() = Duration::from_secs(1);
    tokio::time::advance(Duration::from_secs(601)).await;
    let flushing = tokio::spawn({
        let cache = Arc::clone(&cache);
        async move { cache.tick().await }
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    meanwhile(&cache).await;
    flushing.await.unwrap();
    (cache, persistence)
}

#[tokio::test(start_paused = true)]
async fn a_character_deleted_during_its_last_flush_leaves_no_item_behind() {
    let (cache, persistence) = during_the_last_flush_of_a_logout(async |cache| cache.discard_character(1).await).await;
    // Item 5 was on its way and is deleted after it landed; item 6 is never written.
    let items: Vec<String> = persistence.entries().into_iter().filter(|entry| !entry.starts_with("player")).collect();
    assert_eq!(items, ["item 5", "delete 5", "delete 6"]);
    assert!(cache.get_player(1).is_none() && !cache.has_owner_set(1));
}

/// The table still has the old rows while they are being written, so the cache has to answer; it is not taken away
/// from a player who is in the game again.
#[tokio::test(start_paused = true)]
async fn a_player_who_returns_during_the_last_flush_gets_the_current_state_and_keeps_its_cache() {
    let (cache, persistence) = during_the_last_flush_of_a_logout(async |cache| {
        cache.cancel_logout(1);
        assert_eq!(cache.get_player_for_load(1).map(|player| player.level), Some(50));
        assert_eq!(cache.items_of_owner(1).len(), 2);
    })
    .await;
    assert_eq!(persistence.entries(), ["item 5", "item 6", "player 1"]);
    assert!(cache.get_player(1).is_some() && cache.has_owner_set(1));
}

/// In the game again and out once more: the ten minutes start over.
#[tokio::test(start_paused = true)]
async fn a_second_logout_during_the_last_flush_starts_the_wait_again() {
    let (cache, _persistence) = during_the_last_flush_of_a_logout(async |cache| {
        cache.cancel_logout(1);
        cache.record_logout(1);
    })
    .await;
    assert!(cache.is_logout_pending(1) && cache.get_player(1).is_some());
    tokio::time::advance(Duration::from_secs(601)).await;
    cache.tick().await;
    assert!(!cache.is_logout_pending(1) && cache.get_player(1).is_none() && !cache.has_owner_set(1));
}

#[tokio::test(start_paused = true)]
async fn a_change_made_during_the_last_flush_is_written_before_the_cache_is_dropped() {
    for changes_the_item in [true, false] {
        let (cache, persistence) = during_the_last_flush_of_a_logout(async |cache| {
            if changes_the_item {
                cache.put_item(item(5, 1)).await;
            } else {
                cache.put_player(player(1));
            }
        })
        .await;
        assert!(cache.is_logout_pending(1) && cache.has_owner_set(1), "the change is still in the cache");
        cache.tick().await;
        assert_eq!(persistence.entries()[3..], [if changes_the_item { "item 5" } else { "player 1" }]);
        assert!(!cache.is_logout_pending(1) && !cache.has_owner_set(1) && cache.get_player(1).is_none());
    }
}

// ---- giving an item up for something else -----------------------------------------------------

/// Item 5 of character 1 with a change that is not written yet.
async fn service_with_a_changed_item() -> (Arc<RecordingPersistence>, CacheService) {
    let (persistence, cache) = service();
    cache.open_owner_set(1);
    cache.put_item(item(5, 1)).await;
    (persistence, cache)
}

#[tokio::test(start_paused = true)]
async fn an_exchanged_item_is_forgotten_and_never_written_again() {
    let (persistence, cache) = service_with_a_changed_item().await;
    assert_eq!(cache.exchange_item(5, 1, 10, async { true }, |done| *done).await, Some(true));
    assert!(cache.get_item(5).is_none());
    cache.flush_all().await;
    assert!(persistence.entries().is_empty(), "the deleted item must not come back");
}

#[tokio::test(start_paused = true)]
async fn an_item_whose_exchange_failed_is_still_there_with_its_changes() {
    let (persistence, cache) = service_with_a_changed_item().await;
    assert_eq!(cache.exchange_item(5, 1, 10, async { false }, |done| *done).await, Some(false));
    assert!(cache.get_item(5).is_some());
    cache.flush_all().await;
    assert_eq!(persistence.entries(), vec!["item 5"]);
}

#[tokio::test(start_paused = true)]
async fn only_the_very_item_of_its_owner_is_exchanged() {
    let (_persistence, cache) = service_with_a_changed_item().await;
    for (item_id, owner, vnum) in [(6, 1, 10), (5, 2, 10), (5, 1, 11)] {
        let result = cache.exchange_item(item_id, owner, vnum, async { panic!("the database must not be asked") }, |(): &()| true).await;
        assert_eq!(result, None);
    }
    assert!(cache.get_item(5).is_some());
}

#[tokio::test(start_paused = true)]
async fn an_item_exchanged_while_the_flusher_writes_is_not_written_afterwards() {
    let written = while_the_flusher_writes(async |cache| {
        cache.exchange_item(6, 1, 10, async {}, |()| true).await;
    })
    .await;
    assert!(!written.contains(&"item 6".to_string()), "{written:?}");
}
