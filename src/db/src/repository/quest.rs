//! `quest` table access: per-character quest flags.

use hyunasf_protocol::generated::tables::QuestTable;
use sqlx::MySqlPool;

use super::columns::{fixed_text, signed, text_bytes};

/// Event flag names are stored as raw latin1 bytes; map them 1:1 to `char`s and back so no byte is lost.
fn latin1_to_string(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

fn string_to_latin1(text: &str) -> Vec<u8> {
    text.chars().map(|character| u8::try_from(u32::from(character)).unwrap_or(b'?')).collect()
}

#[derive(Clone)]
pub struct QuestRepository {
    pool: MySqlPool,
    table: String,
}

impl QuestRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, table: format!("quest{table_postfix}") }
    }

    /// Quest rows of a character. `nonzero_only` reproduces the original cache-hit load, which skipped
    /// zero values (`lValue<>0`) while the database load returned them all.
    pub async fn load(&self, player_id: u32, nonzero_only: bool) -> Result<Vec<QuestTable>, sqlx::Error> {
        let filter = if nonzero_only { " AND lValue<>0" } else { "" };
        let statement = format!(
            "SELECT CAST(dwPID AS SIGNED), szName, szState, CAST(lValue AS SIGNED) FROM {} WHERE dwPID=?{filter}",
            self.table
        );
        let rows = sqlx::query(&statement).bind(player_id).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| Ok(QuestTable { pid: signed(row, 0)? as u32, name: fixed_text(row, 1)?, state: fixed_text(row, 2)?, value: signed(row, 3)? as i32 }))
            .collect()
    }

    /// Event flags are quest rows of player 0 (original `LoadEventFlag`).
    pub async fn load_event_flags(&self) -> Result<Vec<(String, i32)>, sqlx::Error> {
        let rows = sqlx::query(&format!("SELECT szName, CAST(lValue AS SIGNED) FROM {} WHERE dwPID = 0", self.table)).fetch_all(&self.pool).await?;
        rows.iter().map(|row| Ok((latin1_to_string(&text_bytes(row, 0)?), signed(row, 1)? as i32))).collect()
    }

    /// Original `SetEventFlag` persistence: `REPLACE INTO quest (0, name, '', value)`.
    pub async fn save_event_flag(&self, name: &str, value: i32) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("REPLACE INTO {} (dwPID, szName, szState, lValue) VALUES(0, ?, '', ?)", self.table))
            .bind(string_to_latin1(name))
            .bind(value)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Original `QUERY_QUEST_SAVE` for one entry: value 0 deletes the row, anything else replaces it.
    pub async fn save(&self, quest: &QuestTable) -> Result<(), sqlx::Error> {
        if quest.value == 0 {
            sqlx::query(&format!("DELETE FROM {} WHERE dwPID=? AND szName=? AND szState=?", self.table))
                .bind(quest.pid)
                .bind(quest.name.as_bytes().to_vec())
                .bind(quest.state.as_bytes().to_vec())
                .execute(&self.pool)
                .await?;
        } else {
            sqlx::query(&format!("REPLACE INTO {} (dwPID, szName, szState, lValue) VALUES(?, ?, ?, ?)", self.table))
                .bind(quest.pid)
                .bind(quest.name.as_bytes().to_vec())
                .bind(quest.state.as_bytes().to_vec())
                .bind(quest.value)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }
}
