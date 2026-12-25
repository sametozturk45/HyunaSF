//! Typed view of the legacy db `conf.txt`.

use hyunasf_common::config::{ConfigError, LegacyConfig, SqlEndpoint};
use hyunasf_management::session::{MINIMUM_KEY_LENGTH, ManagementKey};

/// Where the management channel listens unless the configuration says otherwise.
const MANAGEMENT_DEFAULT_PORT: u16 = 30090;
const MANAGEMENT_DEFAULT_BIND: &str = "127.0.0.1";

/// The management channel (`docs/architecture/management-channel.md`).
#[derive(Debug, Clone)]
pub struct ManagementConfig {
    /// `MANAGEMENT_BIND`: the address the port is opened on. In a container this is every address of the container; the
    /// compose file then publishes the port on the loopback address only.
    pub bind_address: std::net::IpAddr,
    /// `MANAGEMENT_PORT`.
    pub port: u16,
    /// `MANAGEMENT_KEY`.
    pub key: ManagementKey,
}

impl ManagementConfig {
    /// `None` when there is no key (or one too short to be safe): the channel stays closed.
    fn from_legacy(config: &LegacyConfig) -> Result<Option<Self>, ConfigError> {
        let text = config.get("MANAGEMENT_KEY").unwrap_or_default();
        if text.trim().is_empty() {
            return Ok(None);
        }
        // The key itself is never named in a message.
        let Some(key) = ManagementKey::from_text(text) else {
            tracing::error!("MANAGEMENT_KEY has less than {MINIMUM_KEY_LENGTH} characters; the management channel stays closed");
            return Ok(None);
        };
        Ok(Some(Self { bind_address: config.get_or("MANAGEMENT_BIND", MANAGEMENT_DEFAULT_BIND.parse().expect("the default is an address"))?, port: config.get_or("MANAGEMENT_PORT", MANAGEMENT_DEFAULT_PORT)?, key }))
    }
}

#[derive(Debug, Clone)]
pub struct DbServiceConfig {
    pub bind_port: u16,
    pub account_database: SqlEndpoint,
    pub common_database: SqlEndpoint,
    pub player_database: SqlEndpoint,
    pub log_database: SqlEndpoint,
    /// `SQL_GAME_LOG`: the new log database (`hyn_log`); without it no events are recorded.
    pub game_log_database: Option<SqlEndpoint>,
    pub management: Option<ManagementConfig>,
    /// Suffix appended to table names of multi-server setups (usually empty).
    pub table_postfix: String,
    pub player_id_start: u32,
    pub player_delete_level_limit: u32,
    /// Characters below this level cannot be deleted (original `PLAYER_DELETE_LEVEL_LIMIT_LOWER`, default 0).
    pub player_delete_level_limit_lower: u32,
    /// Inclusive start and exclusive end of the item id range owned by this db.
    pub item_id_range: (u32, u32),
    pub proto_from_db: bool,
    pub mirror_protos_to_db: bool,
    /// Connection character set (legacy `LOCALE`, e.g. `latin1`).
    pub charset: String,
    /// Directory holding `item_proto.txt`, `mob_proto.txt` and the name files (`PROTO_DIR`, default: working directory).
    pub proto_dir: std::path::PathBuf,
    /// Write-behind cache tuning.
    pub cache: crate::cache::CacheSettings,
    /// Formulas for the strength of a guild and the handicap of a reserved war (`POLY_POWER`, `POLY_HANDICAP`; empty = unset).
    pub poly_power: String,
    pub poly_handicap: String,
}

impl DbServiceConfig {
    pub fn from_legacy(config: &LegacyConfig) -> Result<Self, ConfigError> {
        let endpoint = |key: &str| -> Result<SqlEndpoint, ConfigError> {
            let value = config.get(key).ok_or_else(|| ConfigError::MissingKey(key.to_string()))?;
            SqlEndpoint::parse_db_order(key, value)
        };
        let item_id_range: Vec<u32> = config.get_list("ITEM_ID_RANGE")?;
        let item_id_range = match item_id_range.as_slice() {
            [start, end] => (*start, *end),
            _ => return Err(ConfigError::InvalidValue { key: "ITEM_ID_RANGE".into(), value: "expected `<start> <end>`".into() }),
        };
        Ok(Self {
            bind_port: config.get_required("BIND_PORT")?,
            account_database: endpoint("SQL_ACCOUNT")?,
            common_database: endpoint("SQL_COMMON")?,
            player_database: endpoint("SQL_PLAYER")?,
            log_database: endpoint("SQL_LOG")?,
            game_log_database: config.get("SQL_GAME_LOG").filter(|value| !value.trim().is_empty()).map(|value| SqlEndpoint::parse_db_order("SQL_GAME_LOG", value)).transpose()?,
            management: ManagementConfig::from_legacy(config)?,
            table_postfix: config.get("TABLE_POSTFIX").unwrap_or_default().to_string(),
            player_id_start: config.get_or("PLAYER_ID_START", 100)?,
            player_delete_level_limit: config.get_or("PLAYER_DELETE_LEVEL_LIMIT", 70)?,
            player_delete_level_limit_lower: config.get_or("PLAYER_DELETE_LEVEL_LIMIT_LOWER", 0)?,
            item_id_range,
            proto_from_db: config.get_or::<u8>("PROTO_FROM_DB", 0)? != 0,
            mirror_protos_to_db: config.get_or::<u8>("MIRROR2DB", 0)? != 0,
            charset: config.get("LOCALE").unwrap_or("latin1").to_string(),
            proto_dir: config.get("PROTO_DIR").unwrap_or(".").into(),
            cache: crate::cache::CacheSettings::from_legacy(config)?,
            poly_power: config.get("POLY_POWER").unwrap_or_default().to_string(),
            poly_handicap: config.get("POLY_HANDICAP").unwrap_or_default().to_string(),
        })
    }

    /// Placeholder configuration for tests that never touch the database.
    pub fn for_tests() -> Self {
        let endpoint = |database: &str| SqlEndpoint {
            host: "127.0.0.1".into(),
            database: database.into(),
            user: "test".into(),
            password: "test".into(),
            port: 3306,
        };
        Self {
            bind_port: 0,
            account_database: endpoint("account"),
            common_database: endpoint("common"),
            player_database: endpoint("player"),
            log_database: endpoint("log"),
            game_log_database: None,
            management: None,
            table_postfix: String::new(),
            player_id_start: 100,
            player_delete_level_limit: 70,
            player_delete_level_limit_lower: 0,
            item_id_range: (100_000_000, 200_000_000),
            proto_from_db: false,
            mirror_protos_to_db: false,
            charset: "latin1".into(),
            proto_dir: ".".into(),
            cache: crate::cache::CacheSettings::default(),
            poly_power: String::new(),
            poly_handicap: String::new(),
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/db/config.rs"]
mod tests;
