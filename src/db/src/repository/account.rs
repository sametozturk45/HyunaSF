//! Account-side queries: character slots (`player_index`) and the character list (`player`).
//!
//! Unlike the original (which formatted values into the SQL text), every value is a bound
//! parameter, so character names can never inject SQL. Text columns are read and written as
//! raw bytes in the connection charset (legacy `LOCALE`, latin1), exactly what the client expects.

use hyunasf_protocol::generated::tables::SimplePlayer;
use hyunasf_protocol::wire::FixedCString;
use sqlx::MySqlPool;

use super::columns::signed;

/// Character slots per account (`PLAYER_PER_ACCOUNT`).
pub const PLAYER_SLOTS: usize = 5;

/// Row of `player_index`: the account's character ids and chosen empire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlayerIndex {
    pub player_ids: [u32; PLAYER_SLOTS],
    pub empire: u8,
}

/// The columns of `player` that make up one entry of the character selection list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSummaryRow {
    pub id: u32,
    pub name: Vec<u8>,
    pub job: u8,
    pub level: u8,
    pub play_minutes: u32,
    pub st: u8,
    pub ht: u8,
    pub dx: u8,
    pub iq: u8,
    pub main_part: u32,
    pub hair_part: u32,
    pub acce_part: u32,
    pub mount_vnum: u32,
    pub pet_vnum: u32,
    pub costume_armor: u32,
    pub costume_hair: u32,
    pub costume_weapon: u32,
    pub x: i32,
    pub y: i32,
    pub skill_group: u8,
    pub change_name: u8,
}

impl PlayerSummaryRow {
    /// Wire form of one character-selection entry (address/port stay zero: the game core fills them).
    pub fn to_simple_player(&self) -> SimplePlayer {
        SimplePlayer {
            id: self.id,
            name: FixedCString::from_bytes(&self.name),
            job: self.job,
            level: self.level,
            play_minutes: self.play_minutes,
            st: self.st,
            ht: self.ht,
            dx: self.dx,
            iq: self.iq,
            main_part: self.main_part,
            change_name: self.change_name,
            hair_part: self.hair_part,
            acce_part: self.acce_part,
            x: self.x,
            y: self.y,
            skill_group: self.skill_group,
            mount_vnum: self.mount_vnum,
            pet_vnum: self.pet_vnum,
            costume_armor: self.costume_armor,
            costume_hair: self.costume_hair,
            costume_weapon: self.costume_weapon,
            ..SimplePlayer::default()
        }
    }
}

#[derive(Clone)]
pub struct AccountRepository {
    pool: MySqlPool,
    table_postfix: String,
}

impl AccountRepository {
    pub fn new(pool: MySqlPool, table_postfix: String) -> Self {
        Self { pool, table_postfix }
    }

    fn table(&self, name: &str) -> String {
        format!("{name}{}", self.table_postfix)
    }

    pub async fn find_player_index(&self, account_id: u32) -> Result<Option<PlayerIndex>, sqlx::Error> {
        let sql = format!(
            "SELECT CAST(pid1 AS SIGNED), CAST(pid2 AS SIGNED), CAST(pid3 AS SIGNED), CAST(pid4 AS SIGNED), \
             CAST(pid5 AS SIGNED), CAST(empire AS SIGNED) FROM {} WHERE id = ?",
            self.table("player_index")
        );
        let row = sqlx::query(&sql).bind(account_id).fetch_optional(&self.pool).await?;
        row.map(|row| {
            let mut index = PlayerIndex::default();
            for (slot, player_id) in index.player_ids.iter_mut().enumerate() {
                *player_id = signed(&row, slot)? as u32;
            }
            index.empire = signed(&row, PLAYER_SLOTS)? as u8;
            Ok(index)
        })
        .transpose()
    }

    /// Loads the slot row, creating an empty one for accounts that never had characters
    /// (the original's `PLAYER_INDEX_CREATE` path).
    pub async fn load_or_create_player_index(&self, account_id: u32) -> Result<Option<PlayerIndex>, sqlx::Error> {
        if let Some(index) = self.find_player_index(account_id).await? {
            return Ok(Some(index));
        }
        // INSERT IGNORE: a concurrent login of the same account may have created the row meanwhile.
        let sql = format!("INSERT IGNORE INTO {} (id) VALUES (?)", self.table("player_index"));
        sqlx::query(&sql).bind(account_id).execute(&self.pool).await?;
        self.find_player_index(account_id).await
    }

    pub async fn load_account_players(&self, account_id: u32) -> Result<Vec<PlayerSummaryRow>, sqlx::Error> {
        // Everything numeric is read as a signed 64 bit value so column width/signedness quirks
        // of the legacy schema cannot break decoding; the values are narrowed afterwards.
        let sql = format!(
            "SELECT CAST(id AS SIGNED), name, CAST(job AS SIGNED), CAST(level AS SIGNED), CAST(playtime AS SIGNED), \
             CAST(st AS SIGNED), CAST(ht AS SIGNED), CAST(dx AS SIGNED), CAST(iq AS SIGNED), \
             CAST(part_main AS SIGNED), CAST(part_hair AS SIGNED), CAST(part_acce AS SIGNED), \
             CAST(mount_vnum AS SIGNED), CAST(pet_vnum AS SIGNED), CAST(costume_armor AS SIGNED), \
             CAST(costume_hair AS SIGNED), CAST(costume_weapon AS SIGNED), CAST(x AS SIGNED), CAST(y AS SIGNED), \
             CAST(skill_group AS SIGNED), CAST(change_name AS SIGNED) FROM {} WHERE account_id = ?",
            self.table("player")
        );
        let rows = sqlx::query(&sql).bind(account_id).fetch_all(&self.pool).await?;
        rows.iter().map(player_summary_from_row).collect()
    }

    pub async fn set_empire(&self, account_id: u32, empire: u8) -> Result<(), sqlx::Error> {
        let sql = format!("UPDATE {} SET empire = ? WHERE id = ?", self.table("player_index"));
        sqlx::query(&sql).bind(empire).bind(account_id).execute(&self.pool).await?;
        Ok(())
    }

    /// Moves a character to the given map position (used when the empire changes).
    pub async fn move_player(&self, player_id: u32, map_index: u32, x: u32, y: u32) -> Result<(), sqlx::Error> {
        let sql = format!("UPDATE {} SET map_index = ?, x = ?, y = ? WHERE id = ?", self.table("player"));
        sqlx::query(&sql).bind(map_index).bind(x).bind(y).bind(player_id).execute(&self.pool).await?;
        Ok(())
    }

    /// True when a different character already carries `name`.
    pub async fn is_name_taken_by_other(&self, name: &[u8], player_id: u32) -> Result<bool, sqlx::Error> {
        let sql = format!("SELECT COUNT(*) FROM {} WHERE name = ? AND id <> ?", self.table("player"));
        let count: i64 = sqlx::query_scalar(&sql).bind(name).bind(player_id).fetch_one(&self.pool).await?;
        Ok(count > 0)
    }

    pub async fn rename_player(&self, player_id: u32, name: &[u8]) -> Result<(), sqlx::Error> {
        let sql = format!("UPDATE {} SET name = ?, change_name = 0 WHERE id = ?", self.table("player"));
        sqlx::query(&sql).bind(name).bind(player_id).execute(&self.pool).await?;
        Ok(())
    }
}

fn player_summary_from_row(row: &sqlx::mysql::MySqlRow) -> Result<PlayerSummaryRow, sqlx::Error> {
    Ok(PlayerSummaryRow {
        id: signed(row, 0)? as u32,
        name: super::columns::text_bytes(row, 1)?,
        job: signed(row, 2)? as u8,
        level: signed(row, 3)? as u8,
        play_minutes: signed(row, 4)? as u32,
        st: signed(row, 5)? as u8,
        ht: signed(row, 6)? as u8,
        dx: signed(row, 7)? as u8,
        iq: signed(row, 8)? as u8,
        main_part: signed(row, 9)? as u32,
        hair_part: signed(row, 10)? as u32,
        acce_part: signed(row, 11)? as u32,
        mount_vnum: signed(row, 12)? as u32,
        pet_vnum: signed(row, 13)? as u32,
        costume_armor: signed(row, 14)? as u32,
        costume_hair: signed(row, 15)? as u32,
        costume_weapon: signed(row, 16)? as u32,
        x: signed(row, 17)? as i32,
        y: signed(row, 18)? as i32,
        skill_group: signed(row, 19)? as u8,
        change_name: signed(row, 20)? as u8,
    })
}
