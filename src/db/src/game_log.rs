//! Writing the log database (`hyn_log`; original `log.cpp`, which sent every row from the game core with its own
//! query to `srv1_log`).
//!
//! The game never waits for a log. Whoever has a row hands it to [`GameLog::record`], which puts it into a queue of
//! limited length and returns; a task ([`run_writer`]) takes the rows out in batches and stores them. When the
//! database is slow or gone the queue fills up and further rows are dropped and counted; the count goes to the
//! service log. A row the database refuses for its content is dropped and counted too, the rows around it are kept.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures::future::BoxFuture;
use hyunasf_protocol::game_events::{ChatRecord, GameEvent, LogRecord};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;
use tracing::{debug, info, warn};

/// Rows that may wait. At the size of a row (well under a kilobyte) the queue stays below some ten megabytes.
pub const QUEUE_LENGTH: usize = 20_000;
/// The most rows one statement stores.
pub const BATCH_SIZE: usize = 200;
/// How long rows gather before they are stored.
const BATCH_PATIENCE: Duration = Duration::from_millis(500);
/// How long one statement may take before it counts as failed.
const WRITE_PATIENCE: Duration = Duration::from_secs(15);
/// Waiting time after a failure; it doubles up to the second one.
const FIRST_RETRY_DELAY: Duration = Duration::from_secs(1);
const LONGEST_RETRY_DELAY: Duration = Duration::from_secs(30);
/// Lost rows are reported at most this often.
const LOSS_REPORT_INTERVAL: Duration = Duration::from_secs(60);
/// How long the rows that still wait may take when the service stops.
const SHUTDOWN_PATIENCE: Duration = Duration::from_secs(5);

/// The core an event came from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EventSource {
    pub channel: u8,
    pub core_name: String,
}

/// Something that was done through the management channel (`hyn_log.management_action`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ManagementAction {
    pub happened_at_ms: i64,
    pub operator_name: String,
    pub action_type: &'static str,
    pub is_success: bool,
    pub ip_address: String,
    pub target_account_id: Option<u32>,
    pub target_character_id: Option<u32>,
    pub target_character_name: Option<String>,
    pub item_id: Option<u32>,
    pub item_vnum: Option<u32>,
    pub item_count: Option<u32>,
    pub gold_change: Option<i64>,
    pub cheque_change: Option<i64>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogRow {
    Event(EventSource, GameEvent),
    Chat(EventSource, ChatRecord),
    Management(ManagementAction),
}

impl LogRow {
    pub fn from_record(source: EventSource, record: LogRecord) -> Self {
        match record {
            LogRecord::Event { event } => Self::Event(source, event),
            LogRecord::Chat { chat } => Self::Chat(source, chat),
        }
    }

    /// Rows of the same number go into the same table.
    fn table_number(&self) -> usize {
        match self {
            Self::Event(..) => 0,
            Self::Chat(..) => 1,
            Self::Management(..) => 2,
        }
    }
}

/// Why rows were not stored.
#[derive(Debug)]
pub enum LogStoreError {
    /// The database refused their content; trying again would not help.
    Refused(String),
    /// The database is not there, not installed or too slow; later it may work.
    Unavailable(String),
}

/// Where the rows go. All rows of one call belong to the same table; they are stored together or not at all.
pub trait LogStore: Send + Sync {
    fn store<'a>(&'a self, rows: &'a [LogRow]) -> BoxFuture<'a, Result<(), LogStoreError>>;
}

/// The way into the log. Cheap to clone; without a log database every row is silently left out.
#[derive(Clone, Default)]
pub struct GameLog {
    queue: Option<mpsc::Sender<LogRow>>,
    lost: Arc<AtomicU64>,
}

impl GameLog {
    /// The log and the queue its writer empties.
    pub fn new(queue_length: usize) -> (Self, mpsc::Receiver<LogRow>) {
        let (queue, rows) = mpsc::channel(queue_length);
        (Self { queue: Some(queue), lost: Arc::default() }, rows)
    }

    /// Never waits: a row that finds the queue full is lost, and counted.
    pub fn record(&self, row: LogRow) {
        if let Some(queue) = &self.queue
            && queue.try_send(row).is_err()
        {
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.queue.is_some()
    }

    /// Rows lost since the start of the service.
    pub fn lost_rows(&self) -> u64 {
        self.lost.load(Ordering::Relaxed)
    }
}

/// Empties the queue into the store until `shutdown` turns true, then stores what still waits.
pub async fn run_writer(log: GameLog, mut rows: mpsc::Receiver<LogRow>, store: Arc<dyn LogStore>, mut shutdown: watch::Receiver<bool>) {
    let mut writer = Writer { store, lost: Arc::clone(&log.lost), reported_lost: 0, last_report: None, is_down: false, at_hand: 0 };
    // The writer must not keep its own queue open.
    drop(log);
    let is_everything_stored = {
        let work = work_off(&mut writer, &mut rows, shutdown.clone());
        tokio::pin!(work);
        tokio::select! {
            () = &mut work => true,
            () = stopped(&mut shutdown) => tokio::time::timeout(SHUTDOWN_PATIENCE, &mut work).await.is_ok(),
        }
    };
    if !is_everything_stored {
        rows.close();
        warn!("the log database did not take the last rows before the service stopped");
        writer.lost.fetch_add(writer.at_hand + rows.len() as u64, Ordering::Relaxed);
    }
    writer.report_loss(true);
}

/// Batch after batch; returns when the queue is empty and closed, which a shutdown does.
async fn work_off(writer: &mut Writer, rows: &mut mpsc::Receiver<LogRow>, mut shutdown: watch::Receiver<bool>) {
    loop {
        let batch = tokio::select! {
            batch = next_batch(rows) => batch,
            () = stopped(&mut shutdown) => break,
        };
        if batch.is_empty() {
            return;
        }
        writer.write(batch).await;
    }
    rows.close();
    let mut batch = Vec::new();
    while rows.recv_many(&mut batch, BATCH_SIZE).await > 0 {
        writer.write(std::mem::take(&mut batch)).await;
    }
}

async fn stopped(shutdown: &mut watch::Receiver<bool>) {
    // A sender that is gone means the service is going down as well.
    let _ = shutdown.wait_for(|is_stopping| *is_stopping).await;
}

/// The rows that gathered; empty when nobody can send any more. Cancelling it loses nothing: `recv_many` takes rows
/// only when it returns them.
async fn next_batch(rows: &mut mpsc::Receiver<LogRow>) -> Vec<LogRow> {
    if rows.len() < BATCH_SIZE && !rows.is_closed() {
        tokio::time::sleep(BATCH_PATIENCE).await;
    }
    let mut batch = Vec::new();
    rows.recv_many(&mut batch, BATCH_SIZE).await;
    batch
}

struct Writer {
    store: Arc<dyn LogStore>,
    lost: Arc<AtomicU64>,
    reported_lost: u64,
    last_report: Option<Instant>,
    /// The last statement failed because the database was not there.
    is_down: bool,
    /// Rows of the current batch that are neither stored nor counted as lost yet.
    at_hand: u64,
}

impl Writer {
    async fn write(&mut self, batch: Vec<LogRow>) {
        self.at_hand = batch.len() as u64;
        let mut tables: [Vec<LogRow>; 3] = Default::default();
        for row in batch {
            tables[row.table_number()].push(row);
        }
        for rows in tables.iter().filter(|rows| !rows.is_empty()) {
            if let Err(reason) = self.store_patiently(rows).await {
                // One of the rows is refused: each one on its own, so only that one is lost.
                debug!(reason, rows = rows.len(), "a batch of log rows was refused, storing them one by one");
                for row in rows {
                    if let Err(reason) = self.store_patiently(std::slice::from_ref(row)).await {
                        warn!(reason, table = row.table_number(), "the log database refused a row");
                        self.lost.fetch_add(1, Ordering::Relaxed);
                    }
                    self.at_hand -= 1;
                }
            } else {
                self.at_hand -= rows.len() as u64;
            }
        }
        self.report_loss(false);
    }

    /// Tries until the database takes the rows or refuses them (the error is its reason).
    async fn store_patiently(&mut self, rows: &[LogRow]) -> Result<(), String> {
        let mut delay = FIRST_RETRY_DELAY;
        loop {
            let result = tokio::time::timeout(WRITE_PATIENCE, self.store.store(rows)).await;
            match result.unwrap_or_else(|_| Err(LogStoreError::Unavailable("no answer in time".into()))) {
                Ok(()) => {
                    if std::mem::take(&mut self.is_down) {
                        info!("the log database takes rows again");
                    }
                    return Ok(());
                }
                Err(LogStoreError::Refused(reason)) => return Err(reason),
                Err(LogStoreError::Unavailable(reason)) => {
                    if !std::mem::replace(&mut self.is_down, true) {
                        warn!(reason, "the log database does not take rows; the game goes on, rows wait and are dropped when too many do (is `hyn_log` installed? docs/setup/infrastructure.md)");
                    }
                    self.report_loss(false);
                    tokio::time::sleep(delay).await;
                    delay = (delay * 2).min(LONGEST_RETRY_DELAY);
                }
            }
        }
    }

    fn report_loss(&mut self, is_last: bool) {
        let lost = self.lost.load(Ordering::Relaxed);
        let is_time = is_last || self.last_report.is_none_or(|at| at.elapsed() >= LOSS_REPORT_INTERVAL);
        if lost > self.reported_lost && is_time {
            warn!(lost = lost - self.reported_lost, total = lost, "log rows were lost");
            self.reported_lost = lost;
            self.last_report = Some(Instant::now());
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/game_log.rs"]
mod tests;
