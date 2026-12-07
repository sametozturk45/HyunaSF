//! Cache tuning values (legacy `conf.txt` keys and original defaults).

use hyunasf_common::config::{ConfigError, LegacyConfig};

/// Original `g_iLogoutSeconds`.
pub const DEFAULT_LOGOUT_LINGER_SECONDS: u64 = 600;
/// Original `g_iPlayerCacheFlushSeconds`.
pub const DEFAULT_PLAYER_FLUSH_SECONDS: u64 = 420;
/// Original `g_iItemCacheFlushSeconds`.
pub const DEFAULT_ITEM_FLUSH_SECONDS: u64 = 300;
/// Original `g_iItemPriceListTableCacheFlushSeconds`.
pub const DEFAULT_PRICE_LIST_FLUSH_SECONDS: u64 = 540;
/// Original `m_iCacheFlushCountLimit` default.
pub const DEFAULT_FLUSH_LIMIT_PER_SECOND: usize = 200;
/// Original lower clamp of `SetCacheFlushCountLimit` (`MAX(10, limit)`).
pub const MINIMUM_FLUSH_LIMIT_PER_SECOND: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheSettings {
    pub player_flush_seconds: u64,
    pub item_flush_seconds: u64,
    pub logout_linger_seconds: u64,
    pub price_list_flush_seconds: u64,
    pub flush_limit_per_second: usize,
}

impl Default for CacheSettings {
    fn default() -> Self {
        Self {
            player_flush_seconds: DEFAULT_PLAYER_FLUSH_SECONDS,
            item_flush_seconds: DEFAULT_ITEM_FLUSH_SECONDS,
            logout_linger_seconds: DEFAULT_LOGOUT_LINGER_SECONDS,
            price_list_flush_seconds: DEFAULT_PRICE_LIST_FLUSH_SECONDS,
            flush_limit_per_second: DEFAULT_FLUSH_LIMIT_PER_SECOND,
        }
    }
}

impl CacheSettings {
    /// Reads `PLAYER_CACHE_FLUSH_SECONDS`, `ITEM_CACHE_FLUSH_SECONDS`, `ITEM_PRICELIST_CACHE_FLUSH_SECONDS`,
    /// `CACHE_FLUSH_LIMIT_PER_SECOND`.
    pub fn from_legacy(config: &LegacyConfig) -> Result<Self, ConfigError> {
        let defaults = Self::default();
        Ok(Self {
            player_flush_seconds: config.get_or("PLAYER_CACHE_FLUSH_SECONDS", defaults.player_flush_seconds)?,
            item_flush_seconds: config.get_or("ITEM_CACHE_FLUSH_SECONDS", defaults.item_flush_seconds)?,
            logout_linger_seconds: defaults.logout_linger_seconds,
            price_list_flush_seconds: config.get_or("ITEM_PRICELIST_CACHE_FLUSH_SECONDS", defaults.price_list_flush_seconds)?,
            flush_limit_per_second: config
                .get_or::<usize>("CACHE_FLUSH_LIMIT_PER_SECOND", defaults.flush_limit_per_second)?
                .max(MINIMUM_FLUSH_LIMIT_PER_SECOND),
        })
    }
}
