//! The connection of the management tools: the account, player, common and log schemas named in the db service's config
//! (`tools/docker/config/db.conf`), reached where the container publishes them on this machine.
//!
//! Text columns hold the bytes the client shows (windows-1254 in a latin1 column): the connection uses the db service's
//! character set, and [`game_text`] / [`game_bytes`] translate at the edge. The new log database (`hyn_log`) is UTF-8 and
//! has a connection of its own, [`LogDatabase`].

use std::path::PathBuf;

use anyhow::{Context, Result};
use sqlx::MySqlPool;
use sqlx::mysql::{MySqlPoolOptions, MySqlRow};
use sqlx::Row;

use crate::context::DataPaths;
use crate::proto::database_client::{CONNECT_TIMEOUT, DatabaseTarget};
use crate::stack_environment::StackEnvironment;

/// The compose stack publishes its database on the loopback address only.
const STACK_HOST: &str = "127.0.0.1";
const PORT_VARIABLE: &str = "MARIADB_HOST_PORT";
/// Where `src/docker-compose.yml` publishes the database when `MARIADB_HOST_PORT` is not set.
const DEFAULT_PORT: u16 = 3306;

/// Where to connect.
#[derive(Debug, Clone)]
pub struct DatabaseAddress {
    pub config_file: PathBuf,
    pub host: String,
    pub port: u16,
}

impl DatabaseAddress {
    /// The database of the compose stack, on the port `src/.env` gives it.
    pub fn of_stack(paths: &DataPaths) -> Result<Self> {
        let port = StackEnvironment::load(paths)?.port(PORT_VARIABLE, DEFAULT_PORT)?;
        Ok(Self { config_file: paths.database_config_file(), host: STACK_HOST.to_string(), port })
    }
}

/// `hyn_log` is not there (or the account may not look into it). The server runs without it, so this is a state to show,
/// not a fault; find it in an error with `error.is::<LogDatabaseMissing>()`.
#[derive(Debug, thiserror::Error)]
#[error("Günlük veritabanı (hyn_log) kurulu değil ya da hesabın ona erişimi yok. Kurmak için src/ içinden: docker compose exec mariadb bash /docker-entrypoint-initdb.d/40_hyn_log.sh (ayrıntı: docs/setup/infrastructure.md)")]
pub struct LogDatabaseMissing;

/// The server's error numbers for "no such database", "no right to the database", "no right to the table" and "no such
/// table".
const MISSING_DATABASE_ERRORS: [u16; 4] = [1049, 1044, 1142, 1146];

/// The error as [`LogDatabaseMissing`] when that is what it says.
pub fn log_database_error(error: sqlx::Error) -> anyhow::Error {
    let number = error.as_database_error().and_then(|error| error.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>()).map(sqlx::mysql::MySqlDatabaseError::number);
    if number.is_some_and(|number| MISSING_DATABASE_ERRORS.contains(&number)) { LogDatabaseMissing.into() } else { error.into() }
}

/// An open connection to the log database of the new server (`hyn_log`; schema: `src/db/scripts/mariadb/log/`).
pub struct LogDatabase {
    pub pool: MySqlPool,
}

impl LogDatabase {
    const CONFIG_KEY: &'static str = "SQL_GAME_LOG";
    /// Its texts are UTF-8, unlike those of the game.
    const CHARSET: &'static str = "utf8mb4";

    pub async fn connect(address: &DatabaseAddress) -> Result<Self> {
        let target = DatabaseTarget::from_config_key(&address.config_file, Self::CONFIG_KEY, &address.host, address.port)?;
        let pool = MySqlPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(CONNECT_TIMEOUT)
            .connect_with(target.connect_options().charset(Self::CHARSET))
            .await
            .map_err(log_database_error)
            .with_context(|| format!("günlük veritabanına bağlanılamadı ({})", target.describe()))?;
        Ok(Self { pool })
    }
}

/// An open connection and the schema names. Statements name the schema of every table, so one connection serves all.
pub struct ManagementDatabase {
    /// Connected to the player schema with the character set of the game.
    pub pool: MySqlPool,
    pub table_postfix: String,
    account_schema: String,
    common_schema: String,
    player_schema: String,
    log_schema: String,
    /// For the connection to the log database, which is only made when it is needed.
    address: DatabaseAddress,
}

impl ManagementDatabase {
    pub async fn connect(address: &DatabaseAddress) -> Result<Self> {
        let target = |key: &str| DatabaseTarget::from_config_key(&address.config_file, key, &address.host, address.port);
        let player = target("SQL_PLAYER")?;
        let pool = MySqlPoolOptions::new()
            .max_connections(2)
            .acquire_timeout(CONNECT_TIMEOUT)
            .connect_with(player.connect_options())
            .await
            .with_context(|| format!("veritabanına bağlanılamadı ({}); container ayakta mı?", player.describe()))?;
        Ok(Self {
            pool,
            table_postfix: player.table_postfix().to_string(),
            account_schema: target("SQL_ACCOUNT")?.database_name().to_string(),
            common_schema: target("SQL_COMMON")?.database_name().to_string(),
            player_schema: player.database_name().to_string(),
            log_schema: target("SQL_LOG")?.database_name().to_string(),
            address: address.clone(),
        })
    }

    pub async fn connect_log_database(&self) -> Result<LogDatabase> {
        LogDatabase::connect(&self.address).await
    }

    /// `` `srv1_account`.`account` ``.
    pub fn account_table(&self, table: &str) -> String {
        format!("`{}`.`{table}`", self.account_schema)
    }

    pub fn common_table(&self, table: &str) -> String {
        format!("`{}`.`{table}`", self.common_schema)
    }

    /// A table of the player schema, with the configured postfix.
    pub fn player_table(&self, table: &str) -> String {
        format!("`{}`.`{table}{}`", self.player_schema, self.table_postfix)
    }

    pub fn log_table(&self, table: &str) -> String {
        format!("`{}`.`{table}`", self.log_schema)
    }
}

/// Runs `work` with an open connection on a runtime of its own (the commands and the ToolKit's threads are not
/// asynchronous) and closes the connection.
pub fn with_database<Value>(address: &DatabaseAddress, work: impl AsyncFnOnce(&ManagementDatabase) -> Result<Value>) -> Result<Value> {
    run(async {
        let database = ManagementDatabase::connect(address).await?;
        let result = work(&database).await;
        database.pool.close().await;
        result
    })
}

/// The same for the log database alone.
pub fn with_log_database<Value>(address: &DatabaseAddress, work: impl AsyncFnOnce(&LogDatabase) -> Result<Value>) -> Result<Value> {
    run(async {
        let database = LogDatabase::connect(address).await?;
        let result = work(&database).await;
        database.pool.close().await;
        result
    })
}

fn run<Value>(work: impl Future<Output = Result<Value>>) -> Result<Value> {
    tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(work)
}

/// Text as the Turkish client shows it.
pub use hyunasf_common::game_text::decode as game_text;

/// The bytes the database holds for `text`; a letter the code page does not have becomes a character reference, which
/// finds nothing.
pub fn game_bytes(text: &str) -> Vec<u8> {
    encoding_rs::WINDOWS_1254.encode(text).0.into_owned()
}

/// A column queried as `CAST(.. AS SIGNED)`; NULL reads as 0.
pub fn number(row: &MySqlRow, position: usize) -> Result<i64> {
    Ok(row.try_get::<Option<i64>, _>(position)?.unwrap_or(0))
}

/// A text column; NULL reads as empty.
pub fn text(row: &MySqlRow, position: usize) -> Result<String> {
    Ok(game_text(&row.try_get_unchecked::<Option<Vec<u8>>, _>(position)?.unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_names_survive_the_code_page() {
        for name in ["Hyuna", "ŞahinGöz", "ığdır"] {
            assert_eq!(game_text(&game_bytes(name)), name);
        }
        assert_eq!(game_bytes("ş"), [0xfe]);
    }
}
