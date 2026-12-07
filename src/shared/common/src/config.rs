//! Parser for the legacy server configuration files.
//!
//! Two flavours exist in the original server and both are supported:
//! * game/auth `CONFIG`:  `KEY: value`
//! * db `conf.txt`:       `KEY = "value"`
//!
//! Lines starting with `#` or `//` are comments. A key may appear multiple
//! times (e.g. `MAP_ALLOW`), so every occurrence is preserved in order.

use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to read config file {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("required config key `{0}` is missing")]
    MissingKey(String),
    #[error("config key `{key}` has invalid value `{value}`")]
    InvalidValue { key: String, value: String },
}

/// Parsed key/value configuration with typed accessors.
#[derive(Debug, Default, Clone)]
pub struct LegacyConfig {
    entries: HashMap<String, Vec<String>>,
}

impl LegacyConfig {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let path = path.as_ref();
        let content = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
            path: path.display().to_string(),
            source,
        })?;
        Ok(Self::parse(&content))
    }

    /// Replaces keys with the values of environment variables named `<prefix><KEY>`.
    ///
    /// This lets one shared config file serve many containers: per-instance values such as
    /// `CHANNEL` or `PORT` come from `HYUNASF_CHANNEL`, `HYUNASF_PORT`, ... in the compose file.
    pub fn with_env_overrides(self, prefix: &str) -> Self {
        self.with_overrides(std::env::vars().filter_map(|(name, value)| name.strip_prefix(prefix).map(|key| (key.to_string(), value))))
    }

    /// Replaces keys with explicit `(key, value)` overrides. An override replaces every
    /// previous occurrence of the key (so a multi-line `MAP_ALLOW` becomes the single new value).
    pub fn with_overrides(mut self, overrides: impl IntoIterator<Item = (String, String)>) -> Self {
        for (key, value) in overrides {
            self.entries.insert(key, vec![value.trim().to_string()]);
        }
        self
    }

    pub fn parse(content: &str) -> Self {
        let mut entries: HashMap<String, Vec<String>> = HashMap::new();
        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }
            // The separator is whichever of ':' or '=' comes first on the line.
            let Some(separator_index) = line.find([':', '=']) else {
                continue;
            };
            let key = line[..separator_index].trim();
            let value = line[separator_index + 1..].trim().trim_matches('"').trim();
            if key.is_empty() {
                continue;
            }
            entries.entry(key.to_string()).or_default().push(value.to_string());
        }
        Self { entries }
    }

    /// Last occurrence of the key wins, matching the original loader behaviour.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key)?.last().map(String::as_str)
    }

    /// Consumes the config, yielding `(key, joined value)` pairs. Multi-line keys are joined with
    /// a space, which is how list values (`MAP_ALLOW`) are read back.
    pub fn into_entries(self) -> impl Iterator<Item = (String, String)> {
        self.entries.into_iter().map(|(key, values)| (key, values.join(" ")))
    }

    pub fn contains(&self, key: &str) -> bool {
        self.entries.contains_key(key)
    }

    pub fn get_required<T: FromStr>(&self, key: &str) -> Result<T, ConfigError> {
        let value = self
            .get(key)
            .ok_or_else(|| ConfigError::MissingKey(key.to_string()))?;
        value.parse().map_err(|_| ConfigError::InvalidValue {
            key: key.to_string(),
            value: value.to_string(),
        })
    }

    pub fn get_or<T: FromStr>(&self, key: &str, default: T) -> Result<T, ConfigError> {
        match self.get(key) {
            None => Ok(default),
            Some(value) => value.parse().map_err(|_| ConfigError::InvalidValue {
                key: key.to_string(),
                value: value.to_string(),
            }),
        }
    }

    /// Whitespace separated numeric list, e.g. `MAP_ALLOW: 1 21 41`.
    /// Multiple occurrences of the key are concatenated.
    pub fn get_list<T: FromStr>(&self, key: &str) -> Result<Vec<T>, ConfigError> {
        let Some(lines) = self.entries.get(key) else {
            return Ok(Vec::new());
        };
        lines
            .iter()
            .flat_map(|line| line.split_whitespace())
            .map(|token| {
                token.parse().map_err(|_| ConfigError::InvalidValue {
                    key: key.to_string(),
                    value: token.to_string(),
                })
            })
            .collect()
    }
}

/// Connection parameters of one MariaDB schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlEndpoint {
    pub host: String,
    pub database: String,
    pub user: String,
    pub password: String,
    pub port: u16,
}

impl SqlEndpoint {
    /// Game/auth order: `host user password database port`.
    pub fn parse_game_order(key: &str, value: &str) -> Result<Self, ConfigError> {
        let [host, user, password, database, port] = Self::split_tokens(key, value)?;
        Self::build(key, value, host, database, user, password, port)
    }

    /// DB service order: `host database user password port`.
    pub fn parse_db_order(key: &str, value: &str) -> Result<Self, ConfigError> {
        let [host, database, user, password, port] = Self::split_tokens(key, value)?;
        Self::build(key, value, host, database, user, password, port)
    }

    fn split_tokens<'a>(key: &str, value: &'a str) -> Result<[&'a str; 5], ConfigError> {
        let tokens: Vec<&str> = value.split_whitespace().collect();
        <[&str; 5]>::try_from(tokens).map_err(|_| ConfigError::InvalidValue {
            key: key.to_string(),
            value: value.to_string(),
        })
    }

    fn build(
        key: &str,
        value: &str,
        host: &str,
        database: &str,
        user: &str,
        password: &str,
        port: &str,
    ) -> Result<Self, ConfigError> {
        Ok(Self {
            host: host.to_string(),
            database: database.to_string(),
            user: user.to_string(),
            password: password.to_string(),
            port: port.parse().map_err(|_| ConfigError::InvalidValue {
                key: key.to_string(),
                value: value.to_string(),
            })?,
        })
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/common/config.rs"]
mod tests;
