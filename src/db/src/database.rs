//! One connection pool per MariaDB schema.

use hyunasf_common::database::{connect_options, connect_with_retry};
use sqlx::MySqlPool;
use sqlx::mysql::MySqlPoolOptions;

use crate::config::DbServiceConfig;

const POOL_SIZE: u32 = 8;

#[derive(Clone)]
pub struct DatabasePools {
    pub account: MySqlPool,
    pub common: MySqlPool,
    pub player: MySqlPool,
    pub log: MySqlPool,
}

impl DatabasePools {
    /// Connects to every schema, retrying while MariaDB is still starting.
    pub async fn connect(config: &DbServiceConfig) -> Result<Self, sqlx::Error> {
        let charset = Some(config.charset.as_str());
        Ok(Self {
            account: connect_with_retry(&config.account_database, POOL_SIZE, charset).await?,
            common: connect_with_retry(&config.common_database, POOL_SIZE, charset).await?,
            player: connect_with_retry(&config.player_database, POOL_SIZE, charset).await?,
            log: connect_with_retry(&config.log_database, POOL_SIZE, charset).await?,
        })
    }

    /// Pools that only connect on first use, so handlers that never query can be tested without MariaDB.
    pub fn lazy(config: &DbServiceConfig) -> Self {
        let charset = Some(config.charset.as_str());
        let lazy_pool = |endpoint| MySqlPoolOptions::new().max_connections(POOL_SIZE).connect_lazy_with(connect_options(endpoint, charset));
        Self {
            account: lazy_pool(&config.account_database),
            common: lazy_pool(&config.common_database),
            player: lazy_pool(&config.player_database),
            log: lazy_pool(&config.log_database),
        }
    }
}
