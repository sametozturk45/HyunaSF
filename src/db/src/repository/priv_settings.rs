//! `priv_settings` table (common database): privs that survive a db restart (original `ENABLE_DEFAULT_PRIV`).

use sqlx::{MySqlPool, Row};

use super::columns::{signed, text_bytes};

/// Which kind of target a stored priv applies to (the table's `priv_type` enum).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrivTarget {
    Empire,
    Guild,
    Player,
}

impl PrivTarget {
    fn as_sql(self) -> &'static str {
        match self {
            Self::Empire => "EMPIRE",
            Self::Guild => "GUILD",
            Self::Player => "PLAYER",
        }
    }
}

/// One stored row; `end_time` is a unix timestamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPriv {
    pub target: PrivTarget,
    pub id: u32,
    pub kind: u8,
    pub value: i32,
    pub end_time: i64,
}

#[derive(Clone)]
pub struct PrivSettingsRepository {
    pool: MySqlPool,
}

impl PrivSettingsRepository {
    pub fn new(common_pool: MySqlPool) -> Self {
        Self { pool: common_pool }
    }

    /// Original startup clean-up; returns how many rows were removed.
    pub async fn remove_expired(&self) -> Result<u64, sqlx::Error> {
        Ok(sqlx::query("DELETE FROM priv_settings WHERE value <= 0 OR duration <= NOW()").execute(&self.pool).await?.rows_affected())
    }

    pub async fn load_all(&self) -> Result<Vec<StoredPriv>, sqlx::Error> {
        let rows = sqlx::query("SELECT priv_type, CAST(id AS SIGNED), CAST(type AS SIGNED), CAST(value AS SIGNED), CAST(UNIX_TIMESTAMP(duration) AS SIGNED) FROM priv_settings")
            .fetch_all(&self.pool)
            .await?;
        let mut stored = Vec::new();
        for row in &rows {
            let target = match text_bytes(row, 0)?.as_slice() {
                b"EMPIRE" => PrivTarget::Empire,
                b"GUILD" => PrivTarget::Guild,
                b"PLAYER" => PrivTarget::Player,
                _ => continue, // unknown kinds are skipped like in the original `if/else if` chain
            };
            stored.push(StoredPriv {
                target,
                id: signed(row, 1)? as u32,
                kind: signed(row, 2)? as u8,
                value: signed(row, 3)? as i32,
                end_time: row.try_get::<Option<i64>, _>(4)?.unwrap_or(0),
            });
        }
        Ok(stored)
    }

    /// Original `__UpdateDefaultPriv`: remembers a grant so it can be restored after a restart.
    pub async fn store(&self, target: PrivTarget, id: u32, kind: u8, value: i32, duration_seconds: i64) -> Result<(), sqlx::Error> {
        sqlx::query("REPLACE INTO priv_settings SET priv_type=?, id=?, type=?, value=?, duration=DATE_ADD(NOW(), INTERVAL ? SECOND)")
            .bind(target.as_sql())
            .bind(id)
            .bind(kind)
            .bind(value)
            .bind(duration_seconds)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
