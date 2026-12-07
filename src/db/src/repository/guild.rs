//! Guild tables: `guild`, `guild_member`, `guild_grade`, `guild_comment` (and the withdraw quest marker).
//! The game cores own most guild data; the db reads statistics and removes what a disband leaves behind.

use sqlx::MySqlPool;

use super::columns::{signed, text_bytes};
use crate::guild::GuildStats;

/// A guild member joined with its player row, as announced to the cores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuildMemberRow {
    pub player_id: u32,
    pub grade: u8,
    pub is_general: u8,
    pub offer: u32,
    pub level: u8,
    pub job: u8,
    pub name: Vec<u8>,
}

#[derive(Clone)]
pub struct GuildRepository {
    pool: MySqlPool,
    /// Multi-server table postfix (original `GetTablePostfix`).
    postfix: String,
}

impl GuildRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, postfix: table_postfix.to_string() }
    }

    fn decode_stats(row: &sqlx::mysql::MySqlRow) -> Result<(u32, GuildStats), sqlx::Error> {
        let id = signed(row, 0)? as u32;
        let stats = GuildStats {
            name: String::from_utf8_lossy(&text_bytes(row, 1)?).into_owned(),
            ladder_point: signed(row, 2)? as i32,
            win: signed(row, 3)? as i32,
            draw: signed(row, 4)? as i32,
            loss: signed(row, 5)? as i32,
            gold: signed(row, 6)? as i32,
            level: signed(row, 7)? as i32,
        };
        Ok((id, stats))
    }

    fn stats_select(&self) -> String {
        // `level` and `gold` are nullable columns; the original read NULL as garbage, 0 is the sane reading.
        format!(
            "SELECT CAST(id AS SIGNED), name, CAST(ladder_point AS SIGNED), CAST(win AS SIGNED), CAST(`draw` AS SIGNED), CAST(loss AS SIGNED), \
             CAST(COALESCE(gold, 0) AS SIGNED), CAST(COALESCE(level, 0) AS SIGNED) FROM guild{}",
            self.postfix
        )
    }

    /// Every guild's statistics (original `CGuildManager::Initialize`).
    pub async fn load_all(&self) -> Result<Vec<(u32, GuildStats)>, sqlx::Error> {
        let rows = sqlx::query(&self.stats_select()).fetch_all(&self.pool).await?;
        rows.iter().map(Self::decode_stats).collect()
    }

    /// One guild's statistics, `None` when the row does not exist (original `Load`).
    pub async fn load_one(&self, guild: u32) -> Result<Option<(u32, GuildStats)>, sqlx::Error> {
        let statement = format!("{} WHERE id = ?", self.stats_select());
        let row = sqlx::query(&statement).bind(guild).fetch_optional(&self.pool).await?;
        row.as_ref().map(Self::decode_stats).transpose()
    }

    /// Guild ids by ladder points, best first, at most `limit` (original `QueryRanking`).
    pub async fn top_guilds(&self, limit: u32) -> Result<Vec<u32>, sqlx::Error> {
        let statement = format!("SELECT CAST(id AS SIGNED) FROM guild{} ORDER BY ladder_point DESC LIMIT ?", self.postfix);
        let rows = sqlx::query(&statement).bind(limit).fetch_all(&self.pool).await?;
        rows.iter().map(|row| Ok(signed(row, 0)? as u32)).collect()
    }

    /// Original `GuildAddMember` insert: a fresh member with zero offer and no general flag.
    pub async fn insert_member(&self, player_id: u32, guild: u32, grade: u8) -> Result<(), sqlx::Error> {
        let statement = format!("INSERT INTO guild_member{} VALUES(?, ?, ?, 0, 0)", self.postfix);
        sqlx::query(&statement).bind(player_id).bind(guild).bind(grade).execute(&self.pool).await?;
        Ok(())
    }

    /// The member joined with its character (`None` when either row is missing).
    pub async fn find_member(&self, guild: u32, player_id: u32) -> Result<Option<GuildMemberRow>, sqlx::Error> {
        let statement = format!(
            "SELECT CAST(pid AS SIGNED), CAST(grade AS SIGNED), CAST(is_general AS SIGNED), CAST(COALESCE(offer, 0) AS SIGNED), \
             CAST(level AS SIGNED), CAST(job AS SIGNED), name FROM guild_member{postfix}, player{postfix} \
             WHERE guild_id = ? AND pid = id AND pid = ?",
            postfix = self.postfix
        );
        let row = sqlx::query(&statement).bind(guild).bind(player_id).fetch_optional(&self.pool).await?;
        row.map(|row| {
            Ok(GuildMemberRow {
                player_id: signed(&row, 0)? as u32,
                grade: signed(&row, 1)? as u8,
                is_general: signed(&row, 2)? as u8,
                offer: signed(&row, 3)? as u32,
                level: signed(&row, 4)? as u8,
                job: signed(&row, 5)? as u8,
                name: text_bytes(&row, 6)?,
            })
        })
        .transpose()
    }

    /// Leaving a guild: the membership row goes and the "left at" marker is stored for the rejoin delay.
    pub async fn remove_member(&self, player_id: u32, guild: u32, now: u32) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("DELETE FROM guild_member{} WHERE pid=? AND guild_id=?", self.postfix)).bind(player_id).bind(guild).execute(&self.pool).await?;
        sqlx::query(&format!("REPLACE INTO quest{} (dwPID, szName, szState, lValue) VALUES(?, 'guild_manage', 'new_withdraw_time', ?)", self.postfix))
            .bind(player_id)
            .bind(now)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Disbanding: guild, grades, members and comments go; every member gets the "disbanded at" marker first.
    pub async fn disband(&self, guild: u32, now: u32) -> Result<(), sqlx::Error> {
        let postfix = &self.postfix;
        sqlx::query(&format!("DELETE FROM guild{postfix} WHERE id=?")).bind(guild).execute(&self.pool).await?;
        sqlx::query(&format!("DELETE FROM guild_grade{postfix} WHERE guild_id=?")).bind(guild).execute(&self.pool).await?;
        // The marker is derived from the member rows, so it has to be written before they are deleted.
        sqlx::query(&format!(
            "REPLACE INTO quest{postfix} (dwPID, szName, szState, lValue) SELECT pid, 'guild_manage', 'new_disband_time', ? FROM guild_member{postfix} WHERE guild_id = ?"
        ))
        .bind(now)
        .bind(guild)
        .execute(&self.pool)
        .await?;
        sqlx::query(&format!("DELETE FROM guild_member{postfix} WHERE guild_id=?")).bind(guild).execute(&self.pool).await?;
        sqlx::query(&format!("DELETE FROM guild_comment{postfix} WHERE guild_id=?")).bind(guild).execute(&self.pool).await?;
        Ok(())
    }

    /// Average character level of the members, truncated (original: `AVG(level)` parsed as an integer); 0 without members.
    pub async fn average_member_level(&self, guild: u32) -> Result<i32, sqlx::Error> {
        let statement = format!(
            "SELECT CAST(FLOOR(COALESCE(AVG(level), 0)) AS SIGNED) FROM guild_member{postfix}, player{postfix} AS p WHERE guild_id=? AND guild_member{postfix}.pid=p.id",
            postfix = self.postfix
        );
        let row = sqlx::query(&statement).bind(guild).fetch_one(&self.pool).await?;
        Ok(signed(&row, 0)? as i32)
    }

    pub async fn member_count(&self, guild: u32) -> Result<i32, sqlx::Error> {
        let statement = format!("SELECT CAST(COUNT(*) AS SIGNED) FROM guild_member{} WHERE guild_id=?", self.postfix);
        let row = sqlx::query(&statement).bind(guild).fetch_one(&self.pool).await?;
        Ok(signed(&row, 0)? as i32)
    }

    pub async fn save_ladder_point(&self, guild: u32, ladder_point: i32) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("UPDATE guild{} SET ladder_point=? WHERE id=?", self.postfix)).bind(ladder_point).bind(guild).execute(&self.pool).await?;
        Ok(())
    }

    /// Win/draw/loss counter update, `column` is one of the three fixed column names.
    pub async fn save_record(&self, guild: u32, column: RecordColumn, value: i32) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("UPDATE guild{} SET {}=? WHERE id=?", self.postfix, column.sql_name())).bind(value).bind(guild).execute(&self.pool).await?;
        Ok(())
    }

    pub async fn save_gold(&self, guild: u32, gold: i32) -> Result<(), sqlx::Error> {
        // The original formatted the signed total as unsigned.
        sqlx::query(&format!("UPDATE guild{} SET gold=? WHERE id=?", self.postfix)).bind(gold as u32).bind(guild).execute(&self.pool).await?;
        Ok(())
    }

    /// Original `ChangeMaster`: new master, promoted to grade 1; the old master drops to grade 15.
    pub async fn change_master(&self, guild: u32, from: u32, to: u32) -> Result<(), sqlx::Error> {
        let postfix = &self.postfix;
        sqlx::query(&format!("UPDATE guild{postfix} SET master=? WHERE id=?")).bind(to).bind(guild).execute(&self.pool).await?;
        sqlx::query(&format!("UPDATE guild_member{postfix} SET grade=1 WHERE pid=?")).bind(to).execute(&self.pool).await?;
        sqlx::query(&format!("UPDATE guild_member{postfix} SET grade=15 WHERE pid=?")).bind(from).execute(&self.pool).await?;
        Ok(())
    }
}

/// The three war record counters of a guild.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordColumn {
    Win,
    Draw,
    Loss,
}

impl RecordColumn {
    fn sql_name(self) -> &'static str {
        match self {
            Self::Win => "win",
            Self::Draw => "`draw`",
            Self::Loss => "loss",
        }
    }
}

