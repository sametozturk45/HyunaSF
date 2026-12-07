//! MariaDB connectivity helpers.

use std::time::Duration;

use sqlx::mysql::{MySqlConnectOptions, MySqlPoolOptions};
use sqlx::MySqlPool;
use tracing::warn;

use crate::config::SqlEndpoint;

const CONNECT_RETRY_DELAY: Duration = Duration::from_secs(2);
const MAX_CONNECT_ATTEMPTS: u32 = 30;

/// Connection options for one schema. `charset` is the legacy `LOCALE` (e.g. `latin1`): the
/// original db set it on every connection, so text columns are exchanged as the raw bytes the
/// game client expects instead of being re-encoded to UTF-8.
pub fn connect_options(endpoint: &SqlEndpoint, charset: Option<&str>) -> MySqlConnectOptions {
    let options = MySqlConnectOptions::new()
        .host(&endpoint.host)
        .port(endpoint.port)
        .username(&endpoint.user)
        .password(&endpoint.password)
        .database(&endpoint.database);
    match charset {
        Some(charset) => options.charset(charset),
        None => options,
    }
}

/// Connects to one schema, retrying while the database container is still starting.
pub async fn connect_with_retry(endpoint: &SqlEndpoint, max_connections: u32, charset: Option<&str>) -> Result<MySqlPool, sqlx::Error> {
    let options = connect_options(endpoint, charset);

    let mut attempt = 1;
    loop {
        let result = MySqlPoolOptions::new()
            .max_connections(max_connections)
            .acquire_timeout(Duration::from_secs(5))
            .connect_with(options.clone())
            .await;
        match result {
            Ok(pool) => return Ok(pool),
            Err(error) if attempt < MAX_CONNECT_ATTEMPTS => {
                warn!(
                    database = %endpoint.database,
                    attempt,
                    %error,
                    "database not reachable yet, retrying"
                );
                attempt += 1;
                tokio::time::sleep(CONNECT_RETRY_DELAY).await;
            }
            Err(error) => return Err(error),
        }
    }
}
