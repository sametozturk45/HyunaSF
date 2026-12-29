//! The log database `hyn_log` (schema: `src/db/scripts/mariadb/log/`, columns: `KURULUM.md` 6.1). Only `INSERT`s: the
//! account of the service needs no other right there.
//!
//! "None" is `NULL` in every column, never 0 or an empty text. Texts longer than their column are cut.

use futures::future::BoxFuture;
use sqlx::mysql::{MySqlArguments, MySqlPoolOptions};
use sqlx::query::Query;
use sqlx::{MySql, MySqlPool};

use hyunasf_common::config::SqlEndpoint;
use hyunasf_common::database::connect_options;
use hyunasf_protocol::game_events::EventSubject;

use crate::game_log::{EventSource, LogRow, LogStore, LogStoreError, ManagementAction};

/// The texts of the log are UTF-8, unlike those of the game.
const CHARSET: &str = "utf8mb4";
const POOL_SIZE: u32 = 2;

const EVENT_COLUMNS: &str = "event_date, event_type, operation_id, account_id, character_id, character_name, character_level, channel, core_name, ip_address, map_index, \
     position_x, position_y, item_id, item_vnum, item_count, gold_change, cheque_change, counterpart_character_id, counterpart_name, counterpart_vnum, detail";
const CHAT_COLUMNS: &str = "event_date, chat_type, account_id, character_id, character_name, channel, core_name, ip_address, map_index, message";
const MANAGEMENT_COLUMNS: &str = "event_date, operator_name, source, action_type, is_success, ip_address, target_account_id, target_character_id, \
     target_character_name, item_id, item_vnum, item_count, gold_change, cheque_change, detail";

/// `management_action.source` of what came through the management channel: the server did it. What a tool does in the
/// database by itself, it records under its own name.
const MANAGEMENT_SOURCE: &str = "SERVER";

/// Lengths of the text columns in characters.
const NAME_LENGTH: usize = 24;
const CORE_NAME_LENGTH: usize = 32;
const ADDRESS_LENGTH: usize = 45;
const LONG_TEXT_LENGTH: usize = 512;

type Statement<'q> = Query<'q, MySql, MySqlArguments>;

pub struct GameLogRepository {
    pool: MySqlPool,
}

impl GameLogRepository {
    /// Connects with the first row; a log database that is not there keeps nobody from starting.
    pub fn new(endpoint: &SqlEndpoint) -> Self {
        Self { pool: MySqlPoolOptions::new().max_connections(POOL_SIZE).connect_lazy_with(connect_options(endpoint, Some(CHARSET))) }
    }

    async fn insert(&self, rows: &[LogRow]) -> Result<(), sqlx::Error> {
        let (table, columns) = match rows.first() {
            Some(LogRow::Event(..)) => ("game_event", EVENT_COLUMNS),
            Some(LogRow::Chat(..)) => ("chat_message", CHAT_COLUMNS),
            Some(LogRow::Management(..)) => ("management_action", MANAGEMENT_COLUMNS),
            None => return Ok(()),
        };
        // The date is counted from 1970 by hand: `FROM_UNIXTIME` would answer in the time zone of the session.
        let values = format!("(TIMESTAMPADD(MICROSECOND, ?, '1970-01-01 00:00:00'){})", ", ?".repeat(columns.split(',').count() - 1));
        let statement = format!("INSERT INTO {table} ({columns}) VALUES {}", vec![values; rows.len()].join(", "));
        // Every number of rows is another statement; the server is not asked to remember them all.
        let query = rows.iter().fold(sqlx::query(&statement).persistent(false), bind_row);
        query.execute(&self.pool).await?;
        Ok(())
    }
}

impl LogStore for GameLogRepository {
    fn store<'a>(&'a self, rows: &'a [LogRow]) -> BoxFuture<'a, Result<(), LogStoreError>> {
        Box::pin(async move { self.insert(rows).await.map_err(classify) })
    }
}

/// SQLSTATE classes 22 (a value that does not fit) and 23 (a rule of the table): the row is wrong. Everything else
/// (no connection, no such table, no right, a deadlock) is the state of the database.
fn classify(error: sqlx::Error) -> LogStoreError {
    let is_about_the_row = error.as_database_error().and_then(|error| error.code()).is_some_and(|state| state.starts_with("22") || state.starts_with("23"));
    if is_about_the_row { LogStoreError::Refused(error.to_string()) } else { LogStoreError::Unavailable(error.to_string()) }
}

fn bind_row<'q>(query: Statement<'q>, row: &LogRow) -> Statement<'q> {
    match row {
        LogRow::Event(source, event) => {
            let subject = &event.subject;
            let query = bind_subject(query.bind(microseconds(event.happened_at_ms)).bind(event.kind.code()).bind(event.operation_id), subject);
            let query = query.bind(number(u32::from(subject.character_level)));
            let query = bind_place(query, source, subject).bind(subject.x).bind(subject.y);
            query
                .bind(event.item.and_then(|item| item.id))
                .bind(event.item.map(|item| item.vnum))
                .bind(event.item.map(|item| item.count))
                .bind(event.gold_change)
                .bind(event.cheque_change)
                .bind(event.counterpart.as_ref().and_then(|counterpart| number(counterpart.character_id)))
                .bind(event.counterpart.as_ref().and_then(|counterpart| text(&counterpart.name, NAME_LENGTH)))
                .bind(event.counterpart_vnum)
                .bind(event.detail.as_deref().and_then(|detail| text(detail, LONG_TEXT_LENGTH)))
        }
        LogRow::Chat(source, chat) => {
            let query = bind_subject(query.bind(microseconds(chat.happened_at_ms)).bind(chat.kind.code()), &chat.subject);
            bind_place(query, source, &chat.subject).bind(cut(&chat.message, LONG_TEXT_LENGTH))
        }
        LogRow::Management(action) => bind_management(query, action),
    }
}

fn bind_subject<'q>(query: Statement<'q>, subject: &EventSubject) -> Statement<'q> {
    query.bind(number(subject.account_id)).bind(number(subject.character_id)).bind(text(&subject.character_name, NAME_LENGTH))
}

fn bind_place<'q>(query: Statement<'q>, source: &EventSource, subject: &EventSubject) -> Statement<'q> {
    query.bind(number(u32::from(source.channel))).bind(ascii(&source.core_name, CORE_NAME_LENGTH)).bind(ascii(&subject.ip_address, ADDRESS_LENGTH)).bind(subject.map_index)
}

fn bind_management<'q>(query: Statement<'q>, action: &ManagementAction) -> Statement<'q> {
    query
        .bind(microseconds(action.happened_at_ms))
        // The channel refuses longer names, and empty ones.
        .bind(action.operator_name.clone())
        .bind(MANAGEMENT_SOURCE)
        .bind(action.action_type)
        .bind(action.is_success)
        .bind(ascii(&action.ip_address, ADDRESS_LENGTH))
        .bind(action.target_account_id.and_then(number))
        .bind(action.target_character_id.and_then(number))
        .bind(action.target_character_name.as_deref().and_then(|name| text(name, NAME_LENGTH)))
        .bind(action.item_id)
        .bind(action.item_vnum)
        .bind(action.item_count)
        .bind(action.gold_change)
        .bind(action.cheque_change)
        .bind(action.detail.as_deref().and_then(|detail| text(detail, LONG_TEXT_LENGTH)))
}

/// A nonsense time must not stop the writer; the database refuses it.
fn microseconds(milliseconds: i64) -> i64 {
    milliseconds.saturating_mul(1000)
}

/// 0 stands for "none" in the messages of the cores.
fn number(value: u32) -> Option<u32> {
    (value != 0).then_some(value)
}

fn cut(value: &str, length: usize) -> String {
    value.chars().take(length).collect()
}

fn text(value: &str, length: usize) -> Option<String> {
    (!value.is_empty()).then(|| cut(value, length))
}

/// For the columns that hold ASCII only.
fn ascii(value: &str, length: usize) -> Option<String> {
    let printable: String = value.chars().filter(char::is_ascii_graphic).take(length).collect();
    (!printable.is_empty()).then_some(printable)
}

#[cfg(test)]
#[path = "../../../../tests/unit/db/repository/game_log.rs"]
mod tests;
