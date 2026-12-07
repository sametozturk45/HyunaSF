//! `myshop_pricelist` table: prices a player set for items of their private shop.

use hyunasf_protocol::generated::tables::ItemPriceInfo;
use sqlx::MySqlPool;

use super::columns::signed;

#[derive(Clone)]
pub struct PriceListRepository {
    pool: MySqlPool,
    table: String,
}

impl PriceListRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, table: format!("myshop_pricelist{table_postfix}") }
    }

    pub async fn load(&self, owner_id: u32) -> Result<Vec<ItemPriceInfo>, sqlx::Error> {
        let statement = format!("SELECT CAST(item_vnum AS SIGNED), CAST(price AS SIGNED) FROM {} WHERE owner_id=?", self.table);
        let rows = sqlx::query(&statement).bind(owner_id).fetch_all(&self.pool).await?;
        rows.iter().map(|row| Ok(ItemPriceInfo { vnum: signed(row, 0)? as u32, price: signed(row, 1)? as u32 })).collect()
    }

    /// Original `OnFlush`: delete the owner's rows, then `REPLACE` every entry.
    pub async fn replace_all(&self, owner_id: u32, entries: &[ItemPriceInfo]) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("DELETE FROM {} WHERE owner_id = ?", self.table)).bind(owner_id).execute(&self.pool).await?;
        for entry in entries {
            sqlx::query(&format!("REPLACE {}(owner_id, item_vnum, price) VALUES(?, ?, ?)", self.table))
                .bind(owner_id)
                .bind(entry.vnum)
                .bind(entry.price)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }
}
