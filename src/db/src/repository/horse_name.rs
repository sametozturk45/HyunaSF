//! `horse_name` table: the names players gave their horses.

use sqlx::{MySqlPool, Row};

#[derive(Clone)]
pub struct HorseNameRepository {
    pool: MySqlPool,
}

impl HorseNameRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// Original `REPLACE INTO horse_name VALUES(id, name)`.
    pub async fn replace(&self, player_id: u32, name: &[u8]) -> Result<(), sqlx::Error> {
        sqlx::query("REPLACE INTO horse_name VALUES(?, ?)").bind(player_id).bind(name.to_vec()).execute(&self.pool).await?;
        Ok(())
    }

    /// The horse name, or `None` when the player never named it.
    pub async fn find(&self, player_id: u32) -> Result<Option<Vec<u8>>, sqlx::Error> {
        let row = sqlx::query("SELECT name FROM horse_name WHERE id = ?").bind(player_id).fetch_optional(&self.pool).await?;
        row.map(|row| row.try_get::<Vec<u8>, _>(0)).transpose()
    }
}
