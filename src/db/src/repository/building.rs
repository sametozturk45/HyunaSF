//! `object` and `land` tables: writes of buildings and land ownership.

use hyunasf_protocol::generated::game_to_db::CreateObject;
use sqlx::MySqlPool;

#[derive(Clone)]
pub struct BuildingRepository {
    pool: MySqlPool,
    postfix: String,
}

impl BuildingRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, postfix: table_postfix.to_string() }
    }

    /// Inserts an object and returns its new id (0 when the insert produced none).
    pub async fn insert_object(&self, request: &CreateObject) -> Result<u32, sqlx::Error> {
        let statement = format!("INSERT INTO object{} (land_id, vnum, map_index, x, y, x_rot, y_rot, z_rot) VALUES(?, ?, ?, ?, ?, ?, ?, ?)", self.postfix);
        let result = sqlx::query(&statement)
            .bind(request.land_id)
            .bind(request.vnum)
            .bind(request.map_index)
            .bind(request.x)
            .bind(request.y)
            .bind(request.x_rot)
            .bind(request.y_rot)
            .bind(request.z_rot)
            .execute(&self.pool)
            .await?;
        Ok(u32::try_from(result.last_insert_id()).unwrap_or(0))
    }

    /// `false` when no object had this id.
    pub async fn delete_object(&self, id: u32) -> Result<bool, sqlx::Error> {
        let result = sqlx::query(&format!("DELETE FROM object{} WHERE id=?", self.postfix)).bind(id).execute(&self.pool).await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn save_land_owner(&self, land_id: u32, guild_id: u32) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("UPDATE land{} SET guild_id=? WHERE id=?", self.postfix)).bind(guild_id).bind(land_id).execute(&self.pool).await?;
        Ok(())
    }
}
