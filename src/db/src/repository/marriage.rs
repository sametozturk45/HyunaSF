//! `marriage` table (it has no multi-server postfix) joined with the character names.

use sqlx::MySqlPool;

use super::columns::{signed, text_bytes};
use crate::marriage::Marriage;

#[derive(Clone)]
pub struct MarriageRepository {
    pool: MySqlPool,
    /// Postfix of the `player` table the names come from.
    player_postfix: String,
}

impl MarriageRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, player_postfix: table_postfix.to_string() }
    }

    /// Boot: engagements do not survive a restart; every marriage is read with both names.
    pub async fn load_marriages(&self) -> Result<Vec<Marriage>, sqlx::Error> {
        sqlx::query("DELETE FROM marriage WHERE is_married = 0").execute(&self.pool).await?;
        let statement = format!(
            "SELECT CAST(pid1 AS SIGNED), CAST(pid2 AS SIGNED), CAST(COALESCE(love_point, 0) AS SIGNED), CAST(time AS SIGNED), CAST(is_married AS SIGNED), p1.name, p2.name \
             FROM marriage, player{postfix} AS p1, player{postfix} AS p2 WHERE p1.id = pid1 AND p2.id = pid2",
            postfix = self.player_postfix
        );
        let rows = sqlx::query(&statement).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                Ok(Marriage {
                    pid1: signed(row, 0)? as u32,
                    pid2: signed(row, 1)? as u32,
                    love_point: signed(row, 2)? as i32,
                    time: signed(row, 3)? as u32,
                    is_married: signed(row, 4)? as u8,
                    name1: String::from_utf8_lossy(&text_bytes(row, 5)?).into_owned(),
                    name2: String::from_utf8_lossy(&text_bytes(row, 6)?).into_owned(),
                })
            })
            .collect()
    }

    /// Stores a new engagement; `false` when no row was inserted.
    pub async fn insert(&self, pid1: u32, pid2: u32, now: u32) -> Result<bool, sqlx::Error> {
        let result = sqlx::query("INSERT INTO marriage(pid1, pid2, love_point, time) VALUES (?, ?, 0, ?)").bind(pid1).bind(pid2).bind(now).execute(&self.pool).await?;
        Ok(result.rows_affected() > 0)
    }

    /// `false` when no row changed.
    pub async fn update(&self, pid1: u32, pid2: u32, love_point: i32, is_married: u8) -> Result<bool, sqlx::Error> {
        let result = sqlx::query("UPDATE marriage SET love_point = ?, is_married = ? WHERE pid1 = ? AND pid2 = ?")
            .bind(love_point)
            .bind(is_married)
            .bind(pid1)
            .bind(pid2)
            .execute(&self.pool)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    /// `false` when no row was deleted.
    pub async fn delete(&self, pid1: u32, pid2: u32) -> Result<bool, sqlx::Error> {
        let result = sqlx::query("DELETE FROM marriage WHERE pid1 = ? AND pid2 = ?").bind(pid1).bind(pid2).execute(&self.pool).await?;
        Ok(result.rows_affected() > 0)
    }
}
