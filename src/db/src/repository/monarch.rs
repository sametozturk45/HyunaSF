//! Monarchy tables: `monarch`, `monarch_candidacy`, `monarch_election` and the player/empire lookups behind GM commands.

use sqlx::MySqlPool;

use super::columns::{signed, text_bytes};

/// A character as the monarchy commands need it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonarchCandidatePlayer {
    pub empire: usize,
    pub player_id: u32,
    pub name: Vec<u8>,
    pub gold: i64,
}

#[derive(Clone)]
pub struct MonarchRepository {
    pool: MySqlPool,
    postfix: String,
}

impl MonarchRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, postfix: table_postfix.to_string() }
    }

    pub async fn insert_vote(&self, voter: u32, selected: u32) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO monarch_election(pid, selectedpid, electiondata) VALUES(?, ?, now())").bind(voter).bind(selected).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn insert_candidate(&self, pid: u32) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO monarch_candidacy(pid, date) VALUES(?, now())").bind(pid).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn delete_candidate(&self, pid: u32) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM monarch_candidacy WHERE pid=?").bind(pid).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn save_money(&self, empire: usize, money: i64) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE monarch SET money=? WHERE empire=?").bind(money).bind(empire as u32).execute(&self.pool).await?;
        Ok(())
    }

    /// The character called `name` with its empire (from the account's `player_index`) and gold.
    pub async fn find_player_by_name(&self, name: &[u8]) -> Result<Option<MonarchCandidatePlayer>, sqlx::Error> {
        let statement = format!(
            "SELECT CAST(player_index{p}.empire AS SIGNED), CAST(player{p}.id AS SIGNED), player{p}.name, CAST(player{p}.gold AS SIGNED) \
             FROM player{p} JOIN player_index{p} ON player_index{p}.id = player{p}.account_id WHERE player{p}.name = ?",
            p = self.postfix
        );
        let row = sqlx::query(&statement).bind(name.to_vec()).fetch_optional(&self.pool).await?;
        row.map(|row| {
            Ok(MonarchCandidatePlayer { empire: signed(&row, 0)? as usize, player_id: signed(&row, 1)? as u32, name: text_bytes(&row, 2)?, gold: signed(&row, 3)? })
        })
        .transpose()
    }

    /// Crowns a player. DEVIATION: the original wrote the player id into a column called `name`, which the
    /// `monarch` table does not have, so the statement always failed and the monarch was lost at the next restart.
    pub async fn replace_monarch(&self, empire: usize, pid: u32, money: i64) -> Result<(), sqlx::Error> {
        sqlx::query("REPLACE INTO monarch (empire, pid, windate, money) VALUES(?, ?, now(), ?)").bind(empire as u32).bind(pid).bind(money).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn delete_monarch(&self, empire: usize) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM monarch WHERE empire=?").bind(empire as u32).execute(&self.pool).await?;
        Ok(())
    }

    /// The character's name and the database time when `pid` belongs to an account of `empire`; otherwise `None`.
    pub async fn eligible_lord(&self, pid: u32, empire: u8) -> Result<Option<(Vec<u8>, String)>, sqlx::Error> {
        let statement = format!(
            "SELECT a.name, CAST(NOW() AS CHAR) FROM player{p} AS a, player_index{p} AS b WHERE (a.account_id=b.id AND a.id=? AND b.empire=?) AND \
             (b.pid1=? OR b.pid2=? OR b.pid3=? OR b.pid4=? OR b.pid5=?)",
            p = self.postfix
        );
        let row = sqlx::query(&statement).bind(pid).bind(empire).bind(pid).bind(pid).bind(pid).bind(pid).bind(pid).fetch_optional(&self.pool).await?;
        row.map(|row| Ok((text_bytes(&row, 0)?, String::from_utf8_lossy(&text_bytes(&row, 1)?).into_owned()))).transpose()
    }

    /// New monarch of an empire; `false` when the empire has no monarch row to change.
    pub async fn change_lord(&self, empire: u8, pid: u32) -> Result<bool, sqlx::Error> {
        let result = sqlx::query("UPDATE monarch SET pid=?, windate=NOW() WHERE empire=?").bind(pid).bind(empire).execute(&self.pool).await?;
        Ok(result.rows_affected() > 0)
    }
}
