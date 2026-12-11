//! Typed view of a game/auth `CONFIG` file (plus `HYUNASF_*` environment overrides).

use hyunasf_common::config::{ConfigError, LegacyConfig, SqlEndpoint};

/// Maps one core may host (`MAX_MAP_ALLOW`).
pub const MAX_ALLOWED_MAPS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceRole {
    Auth,
    GameChannelCore,
}

#[derive(Debug, Clone)]
pub struct GameServiceConfig {
    pub role: ServiceRole,
    pub hostname: String,
    pub channel: u8,
    pub client_port: u16,
    pub peer_port: u16,
    pub db_address: String,
    pub db_port: u16,
    /// Address announced to the other cores and clients (`PROXY_IP`).
    pub public_ip: String,
    pub allowed_maps: Vec<i32>,
    /// Account database the auth core checks passwords against (`PLAYER_SQL` of the auth config; the original
    /// auth core read the account table itself). `None` on channel cores.
    pub account_sql: Option<SqlEndpoint>,
    /// Directory with the map index and the map settings (`MAP_DIR`).
    pub map_dir: std::path::PathBuf,
    /// Directory with `group.txt` and `group_group.txt` (`GROUP_DIR`).
    pub group_dir: std::path::PathBuf,
    /// The `data` directory of the original server with the monster motions (`DATA_DIR`).
    pub data_dir: std::path::PathBuf,
    /// Emotions take an emotion mask (`EMOTION_MASK_REQUIRE`).
    pub is_emotion_mask_required: bool,
}

impl GameServiceConfig {
    /// Whether the config asks for an emotion mask (original `emotion_mask_require`, and its older spelling
    /// `disable_emotion_mask`): asked for unless the config says otherwise, like the original.
    fn is_emotion_mask_required(config: &LegacyConfig) -> bool {
        !config.contains("DISABLE_EMOTION_MASK") && config.get("EMOTION_MASK_REQUIRE").is_none_or(|value| value.trim() != "0")
    }

    pub fn from_legacy(config: &LegacyConfig) -> Result<Self, ConfigError> {
        let allowed_maps: Vec<i32> = config.get_list("MAP_ALLOW")?;
        if allowed_maps.len() > MAX_ALLOWED_MAPS {
            return Err(ConfigError::InvalidValue {
                key: "MAP_ALLOW".into(),
                value: format!("{} maps, at most {MAX_ALLOWED_MAPS} are supported", allowed_maps.len()),
            });
        }
        Ok(Self {
            role: if config.contains("AUTH_SERVER") { ServiceRole::Auth } else { ServiceRole::GameChannelCore },
            hostname: config.get_required("HOSTNAME")?,
            channel: config.get_required("CHANNEL")?,
            client_port: config.get_required("PORT")?,
            peer_port: config.get_required("P2P_PORT")?,
            db_address: config.get_required("DB_ADDR")?,
            db_port: config.get_required("DB_PORT")?,
            public_ip: config.get("PROXY_IP").unwrap_or("127.0.0.1").to_string(),
            allowed_maps,
            account_sql: config.get("PLAYER_SQL").map(|value| SqlEndpoint::parse_game_order("PLAYER_SQL", value)).transpose()?,
            map_dir: config.get("MAP_DIR").unwrap_or("/data/maps").into(),
            group_dir: config.get("GROUP_DIR").unwrap_or("/data/locale").into(),
            data_dir: config.get("DATA_DIR").unwrap_or("/data/game").into(),
            is_emotion_mask_required: Self::is_emotion_mask_required(config),
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/game/service_config.rs"]
mod tests;
