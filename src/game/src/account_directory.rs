//! Account lookups of the auth core (original `QID_AUTH_LOGIN` query on the account database).

use futures::future::BoxFuture;
use hyunasf_common::database::{connect_with_retry};
use hyunasf_common::config::SqlEndpoint;
use sqlx::{MySqlPool, Row};

/// Premium expiry columns in the order of the `PREMIUM_*` slots.
const PREMIUM_COLUMNS: [&str; 7] = ["silver_expire", "gold_expire", "safebox_expire", "autoloot_expire", "fish_mind_expire", "marriage_fast_expire", "money_drop_rate_expire"];

/// What the auth core needs to know about an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRecord {
    pub id: u32,
    /// The typed password matches the stored hash.
    pub password_matches: bool,
    pub social_id: String,
    pub hwid: String,
    /// `status` column; anything but `OK` is reported to the client as the failure reason.
    pub status: String,
    /// `availDt - NOW() > 0`: the account is blocked for now.
    pub unavailable: bool,
    /// Expiry times (unix seconds) by `PREMIUM_*` slot; slots 7 and 8 stay 0.
    pub premium_times: [i32; 9],
}

pub type AccountFuture<'a, T> = BoxFuture<'a, Result<T, sqlx::Error>>;

/// Where accounts come from; a trait so the login flow can be tested without a database.
pub trait AccountDirectory: Send + Sync {
    /// The account with this (normalised) login, with the verdict on the typed password; `None` when unknown.
    fn lookup<'a>(&'a self, login: &'a str, password: &'a str) -> AccountFuture<'a, Option<AccountRecord>>;

    /// Records the time of the login (original `UPDATE account SET last_play=NOW()`).
    fn touch_last_play<'a>(&'a self, account_id: u32) -> AccountFuture<'a, ()>;
}

/// [`AccountDirectory`] over the account schema of MariaDB.
pub struct SqlAccountDirectory {
    pool: MySqlPool,
}

impl SqlAccountDirectory {
    pub async fn connect(endpoint: &SqlEndpoint) -> Result<Self, sqlx::Error> {
        Ok(Self { pool: connect_with_retry(endpoint, 4, None).await? })
    }
}

impl AccountDirectory for SqlAccountDirectory {
    fn lookup<'a>(&'a self, login: &'a str, password: &'a str) -> AccountFuture<'a, Option<AccountRecord>> {
        Box::pin(async move {
            // The stored hash is MySQL's native one: `*` + upper case hex of SHA1(SHA1(password)). The server
            // computes the hash of the typed password, so the clear text never has to be handled here. The binary
            // comparison keeps it case sensitive like the original `strcmp`.
            let premium: String = PREMIUM_COLUMNS.iter().map(|column| format!("CAST(UNIX_TIMESTAMP({column}) AS SIGNED)")).collect::<Vec<_>>().join(", ");
            let statement = format!(
                "SELECT CAST(id AS SIGNED), CAST(BINARY password = CONCAT('*', UPPER(SHA1(UNHEX(SHA1(?))))) AS SIGNED), social_id, cshield_hwid, status, \
                 CAST(availDt - NOW() > 0 AS SIGNED), {premium} FROM account WHERE login = ?"
            );
            let Some(row) = sqlx::query(&statement).bind(password).bind(login).fetch_optional(&self.pool).await? else { return Ok(None) };
            let mut premium_times = [0i32; 9];
            for (slot, value) in premium_times.iter_mut().take(PREMIUM_COLUMNS.len()).enumerate() {
                // An expiry of 0000-00-00 reads as NULL: no premium.
                *value = row.try_get::<Option<i64>, _>(6 + slot)?.unwrap_or(0) as i32;
            }
            Ok(Some(AccountRecord {
                id: row.try_get::<i64, _>(0)? as u32,
                password_matches: row.try_get::<i64, _>(1)? != 0,
                social_id: String::from_utf8_lossy(&row.try_get::<Vec<u8>, _>(2)?).into_owned(),
                hwid: String::from_utf8_lossy(&row.try_get::<Vec<u8>, _>(3)?).into_owned(),
                status: String::from_utf8_lossy(&row.try_get::<Vec<u8>, _>(4)?).into_owned(),
                unavailable: row.try_get::<i64, _>(5)? != 0,
                premium_times,
            }))
        })
    }

    fn touch_last_play<'a>(&'a self, account_id: u32) -> AccountFuture<'a, ()> {
        Box::pin(async move {
            sqlx::query("UPDATE account SET last_play=NOW() WHERE id=?").bind(account_id).execute(&self.pool).await?;
            Ok(())
        })
    }
}
