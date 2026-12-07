//! `affect` table access: timed buffs/debuffs of a character.

use hyunasf_protocol::generated::common_packets::AffectElement;
use sqlx::MySqlPool;

use super::columns::signed;

#[derive(Clone)]
pub struct AffectRepository {
    pool: MySqlPool,
    table: String,
}

impl AffectRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, table: format!("affect{table_postfix}") }
    }

    pub async fn load(&self, player_id: u32) -> Result<Vec<AffectElement>, sqlx::Error> {
        let statement = format!(
            "SELECT CAST(bType AS SIGNED), CAST(bApplyOn AS SIGNED), CAST(lApplyValue AS SIGNED), CAST(dwFlag AS SIGNED), \
             CAST(lDuration AS SIGNED), CAST(lSPCost AS SIGNED) FROM {} WHERE dwPID=?",
            self.table
        );
        let rows = sqlx::query(&statement).bind(player_id).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                Ok(AffectElement {
                    kind: signed(row, 0)? as u32,
                    apply_on: signed(row, 1)? as u8,
                    apply_value: signed(row, 2)? as i32,
                    flag: signed(row, 3)? as u32,
                    duration: signed(row, 4)? as i32,
                    sp_cost: signed(row, 5)? as i32,
                })
            })
            .collect()
    }

    /// Original `QUERY_ADD_AFFECT`: `REPLACE INTO`.
    pub async fn add(&self, player_id: u32, element: &AffectElement) -> Result<(), sqlx::Error> {
        sqlx::query(&format!(
            "REPLACE INTO {} (dwPID, bType, bApplyOn, lApplyValue, dwFlag, lDuration, lSPCost) VALUES(?, ?, ?, ?, ?, ?, ?)",
            self.table
        ))
        .bind(player_id)
        .bind(element.kind)
        .bind(element.apply_on)
        .bind(element.apply_value)
        .bind(element.flag)
        .bind(element.duration)
        .bind(element.sp_cost)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Original `QUERY_REMOVE_AFFECT`.
    pub async fn remove(&self, player_id: u32, kind: u32, apply_on: u8) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("DELETE FROM {} WHERE dwPID=? AND bType=? AND bApplyOn=?", self.table))
            .bind(player_id)
            .bind(kind)
            .bind(apply_on)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
