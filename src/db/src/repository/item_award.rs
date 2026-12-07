//! `item_award` table: queued rewards that are not delivered yet.

use sqlx::MySqlPool;

use super::columns::{signed, text_bytes};
use crate::item_award::{ITEM_ATTRIBUTE_SLOTS, ItemAward};
use crate::login::normalize_login;

#[derive(Clone)]
pub struct ItemAwardRepository {
    pool: MySqlPool,
    /// Table name including the multi-server postfix (original `item_award` has none, but the player schema may).
    table: String,
}

impl ItemAwardRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, table: format!("item_award{table_postfix}") }
    }

    /// Undelivered awards with an id above `after_id` (original `ItemAwardManager::RequestLoad`).
    pub async fn load_after(&self, after_id: u32) -> Result<Vec<ItemAward>, sqlx::Error> {
        let numeric = ["id", "vnum", "count", "socket0", "socket1", "socket2"]
            .iter()
            .chain(&[
                "attrtype0", "attrvalue0", "attrtype1", "attrvalue1", "attrtype2", "attrvalue2", "attrtype3", "attrvalue3", "attrtype4", "attrvalue4",
                "attrtype5", "attrvalue5", "attrtype6", "attrvalue6", "mall",
            ])
            .map(|column| format!("CAST({column} AS SIGNED)"))
            .collect::<Vec<_>>()
            .join(", ");
        let statement = format!("SELECT {numeric}, login, why FROM {} WHERE taken_time IS NULL AND id > ? ORDER BY id", self.table);
        let rows = sqlx::query(&statement).bind(after_id).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                let mut attributes = [(0u8, 0i16); ITEM_ATTRIBUTE_SLOTS];
                for (index, attribute) in attributes.iter_mut().enumerate() {
                    *attribute = (signed(row, 6 + index * 2)? as u8, signed(row, 7 + index * 2)? as i16);
                }
                // Columns: 0..6 numbers, 6..20 attributes, 20 mall, then the two text columns.
                let (login, why) = (text_bytes(row, 21)?, text_bytes(row, 22)?);
                let award = ItemAward {
                    id: signed(row, 0)? as u32,
                    login: normalize_login(&String::from_utf8_lossy(&login)),
                    vnum: signed(row, 1)? as u32,
                    count: signed(row, 2)? as u32,
                    sockets: [signed(row, 3)? as u32, signed(row, 4)? as u32, signed(row, 5)? as u32],
                    why: String::new(),
                    taken: false,
                    mall: signed(row, 20)? != 0,
                    attributes,
                };
                Ok(award.with_why(&String::from_utf8_lossy(&why)))
            })
            .collect()
    }

    /// Queues gold (Elk item, amount in socket 0) for an account's mall: bet refunds and winnings.
    pub async fn insert_gold_award(&self, login: &str, gold: u32) -> Result<(), sqlx::Error> {
        let statement = format!("INSERT INTO {} (login, vnum, socket0, given_time) VALUES(?, ?, ?, NOW())", self.table);
        sqlx::query(&statement).bind(login).bind(hyunasf_protocol::generated::constants::ITEM_ELK_VNUM).bind(gold).execute(&self.pool).await?;
        Ok(())
    }

    /// Original `ItemAwardManager::Taken`: stamps the delivery so the award is never given twice.
    pub async fn mark_taken(&self, award_id: u32, item_id: u32) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("UPDATE {} SET taken_time=NOW(), item_id=? WHERE id=? AND taken_time IS NULL", self.table))
            .bind(item_id)
            .bind(award_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
