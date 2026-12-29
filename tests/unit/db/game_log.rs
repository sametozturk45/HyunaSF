//! Unit tests of `src/db/src/game_log.rs`; compiled into that module as its `tests` child.

use super::*;
use std::sync::Mutex;

/// What the fake database does with rows.
#[derive(Clone, Copy, PartialEq)]
enum Mood {
    Fine,
    Gone,
    /// Never answers.
    Stuck,
}

struct FakeStore {
    mood: Mutex<Mood>,
    /// The operators of the stored rows, one list for each statement.
    statements: Mutex<Vec<Vec<String>>>,
}

impl FakeStore {
    fn new(mood: Mood) -> Arc<Self> {
        Arc::new(Self { mood: Mutex::new(mood), statements: Mutex::default() })
    }

    fn stored(&self) -> Vec<String> {
        self.statements.lock().unwrap().concat()
    }
}

fn name_of(row: &LogRow) -> String {
    match row {
        LogRow::Management(action) => action.operator_name.clone(),
        LogRow::Event(_, event) => format!("event {}", event.happened_at_ms),
        LogRow::Chat(_, chat) => format!("chat {}", chat.happened_at_ms),
    }
}

impl LogStore for FakeStore {
    fn store<'a>(&'a self, rows: &'a [LogRow]) -> BoxFuture<'a, Result<(), LogStoreError>> {
        Box::pin(async move {
            let mood = *self.mood.lock().unwrap();
            match mood {
                Mood::Gone => return Err(LogStoreError::Unavailable("gone".into())),
                Mood::Stuck => std::future::pending().await,
                Mood::Fine => {}
            }
            let names: Vec<String> = rows.iter().map(name_of).collect();
            if names.iter().any(|name| name == "bad") {
                return Err(LogStoreError::Refused("bad row".into()));
            }
            if names == ["hangs"] {
                std::future::pending::<()>().await;
            }
            assert!(rows.iter().all(|row| row.table_number() == rows[0].table_number()), "one statement, one table");
            self.statements.lock().unwrap().push(names);
            Ok(())
        })
    }
}

fn row(name: &str) -> LogRow {
    LogRow::Management(ManagementAction { operator_name: name.into(), ..ManagementAction::default() })
}

fn event(number: i64) -> LogRow {
    let event = GameEvent {
        happened_at_ms: number,
        kind: hyunasf_protocol::game_events::GameEventKind::Login,
        operation_id: None,
        subject: Default::default(),
        item: None,
        gold_change: None,
        cheque_change: None,
        counterpart: None,
        counterpart_vnum: None,
        detail: None,
    };
    LogRow::Event(EventSource::default(), event)
}

struct Running {
    log: GameLog,
    store: Arc<FakeStore>,
    stop: watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

fn start(queue_length: usize, mood: Mood) -> Running {
    let (log, rows) = GameLog::new(queue_length);
    let store = FakeStore::new(mood);
    let (stop, stopped) = watch::channel(false);
    let task = tokio::spawn(run_writer(log.clone(), rows, store.clone(), stopped));
    Running { log, store, stop, task }
}

#[tokio::test(start_paused = true)]
async fn rows_are_stored_together_and_each_table_by_itself() {
    let running = start(100, Mood::Fine);
    for item in [row("first"), event(1), row("second"), event(2)] {
        running.log.record(item);
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(*running.store.statements.lock().unwrap(), [vec!["event 1", "event 2"], vec!["first", "second"]]);
    assert_eq!(running.log.lost_rows(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_full_queue_costs_rows_and_never_time() {
    let running = start(10, Mood::Stuck);
    let before = Instant::now();
    for number in 0..25 {
        running.log.record(row(&number.to_string()));
    }
    assert_eq!(before.elapsed(), Duration::ZERO);
    assert_eq!(running.log.lost_rows(), 15);
}

#[tokio::test(start_paused = true)]
async fn rows_wait_for_a_database_that_comes_back() {
    let running = start(100, Mood::Gone);
    running.log.record(row("early"));
    tokio::time::sleep(Duration::from_secs(120)).await;
    running.log.record(row("late"));
    *running.store.mood.lock().unwrap() = Mood::Fine;
    tokio::time::sleep(LONGEST_RETRY_DELAY + Duration::from_secs(2)).await;
    assert_eq!(running.store.stored(), ["early", "late"]);
    assert_eq!(running.log.lost_rows(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_refused_row_does_not_take_its_neighbours_with_it() {
    let running = start(100, Mood::Fine);
    for name in ["one", "bad", "two"] {
        running.log.record(row(name));
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(running.store.stored(), ["one", "two"]);
    assert_eq!(running.log.lost_rows(), 1);
}

#[tokio::test(start_paused = true)]
async fn what_waits_is_stored_before_the_service_stops() {
    let running = start(1_000, Mood::Fine);
    for number in 0..450 {
        running.log.record(row(&number.to_string()));
    }
    running.stop.send(true).unwrap();
    running.task.await.unwrap();
    assert_eq!(running.store.stored().len(), 450);
    assert!(running.store.statements.lock().unwrap().iter().all(|rows| rows.len() <= BATCH_SIZE));
}

#[tokio::test(start_paused = true)]
async fn a_database_that_does_not_answer_cannot_keep_the_service_from_stopping() {
    let running = start(1_000, Mood::Stuck);
    for number in 0..250 {
        running.log.record(row(&number.to_string()));
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    let before = Instant::now();
    running.stop.send(true).unwrap();
    running.task.await.unwrap();
    assert!(before.elapsed() <= SHUTDOWN_PATIENCE + Duration::from_secs(1));
    assert_eq!(running.log.lost_rows(), 250, "the batch at hand and the rows in the queue");
}

/// The batch is refused, then stored row by row: "bad" counts as lost at once, "hangs" when the service gives up on it.
#[tokio::test(start_paused = true)]
async fn a_lost_row_is_counted_once() {
    let running = start(100, Mood::Fine);
    for name in ["good", "bad", "hangs"] {
        running.log.record(row(name));
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    running.stop.send(true).unwrap();
    running.task.await.unwrap();
    assert_eq!(running.store.stored(), ["good"]);
    assert_eq!(running.log.lost_rows(), 2);
}

#[test]
fn without_a_log_database_nothing_is_kept_and_nothing_counts_as_lost() {
    let log = GameLog::default();
    log.record(row("nobody reads this"));
    assert!(!log.is_enabled());
    assert_eq!(log.lost_rows(), 0);
}
