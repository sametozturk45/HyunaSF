//! Character lifecycle SQL: slot bookkeeping in `player_index`, creation, archiving and deletion.
//!
//! One method per original SQL step; the handlers in `handlers::character` sequence them and decide
//! which reply to send. Every value is bound (the original formatted character names into the SQL text).

use hyunasf_protocol::generated::tables::PlayerTable;
use hyunasf_protocol::wire::WireCodec;
use sqlx::{MySqlPool, Row};

use super::columns::{signed, text_bytes};
use super::account::PLAYER_SLOTS;

/// Inventory-like windows that belong to the character (the same list the character load uses).
const CHARACTER_ITEM_WINDOWS: &str = "('INVENTORY','EQUIPMENT','DRAGON_SOUL_INVENTORY','BELT_INVENTORY','SWITCHBOT')";

/// A character found through its account slot (original `QID_PLAYER_DELETE` row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotCharacter {
    pub level: i64,
    pub name: Vec<u8>,
}

/// Whose a character is and what it is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterIdentity {
    pub account_id: u32,
    pub name: String,
}

#[derive(Clone)]
pub struct CharacterRepository {
    pool: MySqlPool,
    postfix: String,
}

/// `pid1`..`pid5` column of a zero based slot index; `None` when the index is out of range.
fn slot_column(slot: u8) -> Option<String> {
    (usize::from(slot) < PLAYER_SLOTS).then(|| format!("pid{}", u32::from(slot) + 1))
}

impl CharacterRepository {
    pub fn new(pool: MySqlPool, postfix: String) -> Self {
        Self { pool, postfix }
    }

    fn table(&self, base: &str) -> String {
        format!("{base}{}", self.postfix)
    }

    /// Character id by exact name (original `BlockChat` lookup).
    pub async fn find_id_by_name(&self, name: &[u8]) -> Result<Option<u32>, sqlx::Error> {
        let row = sqlx::query(&format!("SELECT CAST(id AS SIGNED) FROM {} WHERE name=?", self.table("player"))).bind(name.to_vec()).fetch_optional(&self.pool).await?;
        row.map(|row| signed(&row, 0).map(|id| id as u32)).transpose()
    }

    pub async fn identity(&self, player_id: u32) -> Result<Option<CharacterIdentity>, sqlx::Error> {
        let row = sqlx::query(&format!("SELECT CAST(account_id AS SIGNED), name FROM {} WHERE id=?", self.table("player"))).bind(player_id).fetch_optional(&self.pool).await?;
        row.map(|row| Ok(CharacterIdentity { account_id: signed(&row, 0)? as u32, name: hyunasf_common::game_text::decode(&text_bytes(&row, 1)?) })).transpose()
    }

    // ---- creation ------------------------------------------------------------------------------

    /// Character id stored in the account's slot. Outer `None`: no `player_index` row (or bad slot);
    /// inner value 0: the slot is free.
    pub async fn slot_player_id(&self, account_id: u32, slot: u8) -> Result<Option<u32>, sqlx::Error> {
        let Some(column) = slot_column(slot) else { return Ok(None) };
        let statement = format!("SELECT CAST({column} AS SIGNED) FROM {} WHERE id=?", self.table("player_index"));
        let row = sqlx::query(&statement).bind(account_id).fetch_optional(&self.pool).await?;
        row.map(|row| signed(&row, 0).map(|value| value as u32)).transpose()
    }

    pub async fn name_exists(&self, name: &[u8]) -> Result<bool, sqlx::Error> {
        let row = sqlx::query(&format!("SELECT COUNT(*) FROM {} WHERE name=?", self.table("player"))).bind(name.to_vec()).fetch_one(&self.pool).await?;
        Ok(row.try_get::<i64, _>(0)? != 0)
    }

    /// Original character `INSERT`; the id comes from `AUTO_INCREMENT`. Returns the new id, or `None`
    /// when no row was inserted.
    pub async fn insert(&self, account_id: u32, template: &PlayerTable) -> Result<Option<u32>, sqlx::Error> {
        let statement = format!(
            "INSERT INTO {} (id, account_id, name, level, st, ht, dx, iq, job, voice, dir, x, y, z, hp, mp, random_hp, random_sp, stat_point, stamina, \
             part_base, part_main, part_hair, part_acce, mount_vnum, pet_vnum, costume_armor, costume_hair, costume_weapon, gold, playtime, \
             skill_level, quickslot) VALUES(0, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, 0, ?, ?, ?, ?, ?, ?, 0, ?, ?)",
            self.table("player")
        );
        let result = sqlx::query(&statement)
            .bind(account_id)
            .bind(template.name.as_bytes().to_vec())
            .bind(template.level)
            .bind(template.st)
            .bind(template.ht)
            .bind(template.dx)
            .bind(template.iq)
            .bind(template.job)
            .bind(template.voice)
            .bind(template.dir)
            .bind(template.x)
            .bind(template.y)
            .bind(template.z)
            .bind(template.hp)
            .bind(template.sp)
            .bind(template.random_hp)
            .bind(template.random_sp)
            .bind(template.stat_point)
            .bind(template.stamina)
            .bind(template.part_base)
            .bind(template.part_base) // `part_main` starts as the base body
            .bind(template.mount_vnum)
            .bind(template.pet_vnum)
            .bind(template.costume_armor)
            .bind(template.costume_hair)
            .bind(template.costume_weapon)
            .bind(template.gold)
            .bind(template.skills.to_wire_bytes())
            .bind(template.quickslot.to_wire_bytes())
            .execute(&self.pool)
            .await?;
        Ok((result.rows_affected() > 0).then(|| result.last_insert_id() as u32))
    }

    /// Stores the new character in the account slot; false when no row changed.
    pub async fn assign_slot(&self, account_id: u32, slot: u8, player_id: u32) -> Result<bool, sqlx::Error> {
        let Some(column) = slot_column(slot) else { return Ok(false) };
        let statement = format!("UPDATE {} SET {column}=? WHERE id=?", self.table("player_index"));
        Ok(sqlx::query(&statement).bind(player_id).bind(account_id).execute(&self.pool).await?.rows_affected() > 0)
    }

    /// Rolls back a half created character.
    pub async fn delete_character_row(&self, player_id: u32) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("DELETE FROM {} WHERE id=?", self.table("player"))).bind(player_id).execute(&self.pool).await?;
        Ok(())
    }

    // ---- deletion ------------------------------------------------------------------------------

    /// The character that sits in `slot` with this id (original `QID_PLAYER_DELETE` query).
    pub async fn find_in_slot(&self, slot: u8, player_id: u32) -> Result<Option<SlotCharacter>, sqlx::Error> {
        let Some(column) = slot_column(slot) else { return Ok(None) };
        let statement = format!(
            "SELECT CAST(p.level AS SIGNED), p.name FROM {index} AS i, {player} AS p WHERE i.{column}=? AND i.{column}=p.id",
            index = self.table("player_index"),
            player = self.table("player")
        );
        let row = sqlx::query(&statement).bind(player_id).fetch_optional(&self.pool).await?;
        row.map(|row| Ok(SlotCharacter { level: signed(&row, 0)?, name: text_bytes(&row, 1)? })).transpose()
    }

    /// Copies the character into `player_deleted`; false when nothing was copied.
    ///
    /// The original ran `INSERT INTO player_deleted SELECT * FROM player`, which copies by column
    /// *position*. The shipped schema lists the columns of the two tables in a different order, so that
    /// statement fails when the two tables were created with a different column order or type (the repo's
    /// init schema had exactly that; it is fixed now, but volumes created earlier keep the old table).
    /// Columns are therefore matched by name and type.
    pub async fn archive(&self, player_id: u32) -> Result<bool, sqlx::Error> {
        let (player, archive) = (self.table("player"), self.table("player_deleted"));
        let rows = sqlx::query(
            "SELECT a.column_name FROM information_schema.columns a \
             JOIN information_schema.columns b ON b.table_schema = a.table_schema AND b.column_name = a.column_name AND b.data_type = a.data_type AND b.table_name = ? \
             WHERE a.table_schema = DATABASE() AND a.table_name = ? ORDER BY a.ordinal_position",
        )
        .bind(&archive)
        .bind(&player)
        .fetch_all(&self.pool)
        .await?;
        let columns: Vec<String> = rows.iter().map(|row| row.try_get::<String, _>(0).map(|name| format!("`{name}`"))).collect::<Result<_, _>>()?;
        if columns.is_empty() {
            return Ok(false);
        }
        let list = columns.join(", ");
        let statement = format!("INSERT INTO {archive} ({list}) SELECT {list} FROM {player} WHERE id=?");
        Ok(sqlx::query(&statement).bind(player_id).execute(&self.pool).await?.rows_affected() > 0)
    }

    /// Empties the account slot that held this character; false when no row changed.
    pub async fn clear_slot(&self, slot: u8, player_id: u32) -> Result<bool, sqlx::Error> {
        let Some(column) = slot_column(slot) else { return Ok(false) };
        let statement = format!("UPDATE {} SET {column}=0 WHERE {column}=?", self.table("player_index"));
        Ok(sqlx::query(&statement).bind(player_id).execute(&self.pool).await?.rows_affected() > 0)
    }

    /// Removes the character row and everything that hangs off it. Only the first two statements are
    /// awaited by the original; the rest ran as fire-and-forget queries, so their failures are only logged.
    pub async fn purge(&self, player_id: u32, name: &[u8]) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("DELETE FROM {} WHERE id=?", self.table("player"))).bind(player_id).execute(&self.pool).await?;
        sqlx::query(&format!("DELETE FROM {} WHERE owner_id=? AND (`window` in {CHARACTER_ITEM_WINDOWS})", self.table("item")))
            .bind(player_id)
            .execute(&self.pool)
            .await?;

        let by_player_id = [("quest", "dwPID"), ("affect", "dwPID"), ("guild_member", "pid"), ("myshop_pricelist", "owner_id")];
        for (base, column) in by_player_id.into_iter().chain(super::wardrobe::TABLES.map(|base| (base, "player_id"))) {
            if let Err(error) = sqlx::query(&format!("DELETE FROM {} WHERE {column}=?", self.table(base))).bind(player_id).execute(&self.pool).await {
                tracing::warn!(table = base, player_id, %error, "character cleanup failed");
            }
        }
        let messenger = format!("DELETE FROM {} WHERE account=? OR companion=?", self.table("messenger_list"));
        if let Err(error) = sqlx::query(&messenger).bind(name.to_vec()).bind(name.to_vec()).execute(&self.pool).await {
            tracing::warn!(player_id, %error, "messenger cleanup failed");
        }
        Ok(())
    }
}
