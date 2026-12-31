//! The wardrobe tables (HyunaSF, `tools/docker/mariadb/init/60_wardrobe.sql`): the looks a character
//! collected, those it wears and its presets.

use std::collections::BTreeMap;

use hyunasf_protocol::wardrobe::{ChosenLook, LookPreset, LookSlot, StoredWardrobe};
use sqlx::mysql::MySqlRow;
use sqlx::{MySqlPool, MySqlTransaction};
use tracing::warn;

use super::columns::{signed, text_bytes};

/// The tables of the wardrobe; every one of them names its character in `player_id`.
pub(super) const TABLES: [&str; 4] = ["wardrobe_collection", "wardrobe_look", "wardrobe_preset", "wardrobe_preset_look"];

/// How [`WardrobeRepository::exchange_item`] ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookExchange {
    /// The item is deleted and the look stored.
    Done,
    /// The character has the look already; nothing was changed.
    AlreadyOwned,
}

#[derive(Clone)]
pub struct WardrobeRepository {
    pool: MySqlPool,
    table_postfix: String,
}

impl WardrobeRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, table_postfix: table_postfix.to_string() }
    }

    fn table(&self, base: &str) -> String {
        format!("{base}{}", self.table_postfix)
    }

    /// The whole wardrobe of a character.
    pub async fn load(&self, player_id: u32) -> Result<StoredWardrobe, sqlx::Error> {
        let collected = format!("SELECT CAST(vnum AS SIGNED) FROM {} WHERE player_id=? ORDER BY vnum", self.table("wardrobe_collection"));
        let collected = sqlx::query(&collected).bind(player_id).fetch_all(&self.pool).await?;
        let collected = collected.iter().map(|row| Ok(signed(row, 0)? as u32)).collect::<Result<_, sqlx::Error>>()?;

        let looks = format!("SELECT CAST(slot AS SIGNED), CAST(vnum AS SIGNED) FROM {} WHERE player_id=? ORDER BY slot", self.table("wardrobe_look"));
        let looks = sqlx::query(&looks).bind(player_id).fetch_all(&self.pool).await?;
        let looks = looks.iter().filter_map(|row| look_of_row(row, 0).transpose()).collect::<Result<_, sqlx::Error>>()?;

        let presets = format!("SELECT CAST(number AS SIGNED), name FROM {} WHERE player_id=? ORDER BY number", self.table("wardrobe_preset"));
        let presets = sqlx::query(&presets).bind(player_id).fetch_all(&self.pool).await?;
        let preset_looks = format!(
            "SELECT CAST(number AS SIGNED), CAST(slot AS SIGNED), CAST(vnum AS SIGNED) FROM {} WHERE player_id=? ORDER BY number, slot",
            self.table("wardrobe_preset_look")
        );
        let mut looks_by_preset: BTreeMap<u8, Vec<ChosenLook>> = BTreeMap::new();
        for row in &sqlx::query(&preset_looks).bind(player_id).fetch_all(&self.pool).await? {
            looks_by_preset.entry(signed(row, 0)? as u8).or_default().extend(look_of_row(row, 1)?);
        }
        let presets = presets
            .iter()
            .map(|row| {
                let number = signed(row, 0)? as u8;
                let name = String::from_utf8_lossy(&text_bytes(row, 1)?).into_owned();
                Ok(LookPreset { number, name, looks: looks_by_preset.remove(&number).unwrap_or_default() })
            })
            .collect::<Result<_, sqlx::Error>>()?;
        Ok(StoredWardrobe { collected, looks, presets })
    }

    /// Deletes the item row and stores its look, both or neither. The key of the collection decides
    /// whether the look is new, so two attempts at the same time cannot both succeed. An item that lives only in the
    /// cache so far has no row to delete.
    pub async fn exchange_item(&self, player_id: u32, item_id: u32, vnum: u32) -> Result<LookExchange, sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        let collect = format!("INSERT INTO {} (player_id, vnum, item_id) VALUES(?, ?, ?)", self.table("wardrobe_collection"));
        match sqlx::query(&collect).bind(player_id).bind(vnum).bind(item_id).execute(&mut *transaction).await {
            Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
                transaction.rollback().await?;
                return Ok(LookExchange::AlreadyOwned);
            }
            result => result?,
        };
        sqlx::query(&format!("DELETE FROM {} WHERE id=?", self.table("item"))).bind(item_id).execute(&mut *transaction).await?;
        let Err(error) = transaction.commit().await else { return Ok(LookExchange::Done) };
        // The connection broke while the database was at it: only the collection tells whether it got that far.
        let is_stored = format!("SELECT CAST(COUNT(*) AS SIGNED) FROM {} WHERE player_id=? AND vnum=? AND item_id=?", self.table("wardrobe_collection"));
        let stored = sqlx::query(&is_stored).bind(player_id).bind(vnum).bind(item_id).fetch_one(&self.pool).await?;
        if signed(&stored, 0)? > 0 { Ok(LookExchange::Done) } else { Err(error) }
    }

    /// The character wears these looks and no others.
    pub async fn keep_looks(&self, player_id: u32, looks: &[ChosenLook]) -> Result<(), sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query(&format!("DELETE FROM {} WHERE player_id=?", self.table("wardrobe_look"))).bind(player_id).execute(&mut *transaction).await?;
        let insert = format!("INSERT INTO {} (player_id, slot, vnum) VALUES(?, ?, ?)", self.table("wardrobe_look"));
        for look in looks {
            sqlx::query(&insert).bind(player_id).bind(look.slot.number()).bind(look.vnum).execute(&mut *transaction).await?;
        }
        transaction.commit().await
    }

    /// Stores a preset in the place of the one with its number.
    pub async fn keep_preset(&self, player_id: u32, preset: &LookPreset) -> Result<(), sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        self.delete_preset_rows(&mut transaction, player_id, preset.number).await?;
        let insert = format!("INSERT INTO {} (player_id, number, name) VALUES(?, ?, ?)", self.table("wardrobe_preset"));
        sqlx::query(&insert).bind(player_id).bind(preset.number).bind(preset.name.as_bytes()).execute(&mut *transaction).await?;
        let insert = format!("INSERT INTO {} (player_id, number, slot, vnum) VALUES(?, ?, ?, ?)", self.table("wardrobe_preset_look"));
        for look in &preset.looks {
            sqlx::query(&insert).bind(player_id).bind(preset.number).bind(look.slot.number()).bind(look.vnum).execute(&mut *transaction).await?;
        }
        transaction.commit().await
    }

    pub async fn delete_preset(&self, player_id: u32, number: u8) -> Result<(), sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        self.delete_preset_rows(&mut transaction, player_id, number).await?;
        transaction.commit().await
    }

    /// Everything in the wardrobe goes, or nothing.
    pub async fn empty(&self, player_id: u32) -> Result<(), sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        for base in TABLES {
            sqlx::query(&format!("DELETE FROM {} WHERE player_id=?", self.table(base))).bind(player_id).execute(&mut *transaction).await?;
        }
        transaction.commit().await
    }

    async fn delete_preset_rows(&self, transaction: &mut MySqlTransaction<'_>, player_id: u32, number: u8) -> Result<(), sqlx::Error> {
        for base in ["wardrobe_preset_look", "wardrobe_preset"] {
            sqlx::query(&format!("DELETE FROM {} WHERE player_id=? AND number=?", self.table(base))).bind(player_id).bind(number).execute(&mut **transaction).await?;
        }
        Ok(())
    }
}

/// The look in the columns `first` (slot) and `first + 1` (costume). A slot this service does not know is left out: it can
/// only come from a newer service, and the other looks are still good.
fn look_of_row(row: &MySqlRow, first: usize) -> Result<Option<ChosenLook>, sqlx::Error> {
    let (slot, vnum) = (signed(row, first)?, signed(row, first + 1)? as u32);
    let known = u8::try_from(slot).ok().and_then(LookSlot::from_number);
    if known.is_none() {
        warn!(slot, vnum, "a stored look has an unknown slot");
    }
    Ok(known.map(|slot| ChosenLook { slot, vnum }))
}
