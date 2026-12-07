//! Item shop tables: `ishop_data` (catalog), `ishop_log` (purchases), `ishop_gift*` (gift codes).
//! None of them has a multi-server postfix.

use hyunasf_protocol::generated::tables::{IShopData, IShopLogData, PlayerItemAttribute};
use hyunasf_protocol::wire::FixedCString;
use sqlx::MySqlPool;

use super::columns::{signed, text_bytes};

/// How far back a purchase limit looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitWindow {
    Week,
    Month,
}

/// A gift code row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiftRow {
    pub id: u32,
    pub code: Vec<u8>,
    pub total_usage_limit: u32,
    pub gift_type: u8,
    pub gift_value: u32,
    pub gift_count: u32,
    pub start_date: i64,
    pub expire_date: i64,
}

#[derive(Clone)]
pub struct ItemShopRepository {
    pool: MySqlPool,
}

impl ItemShopRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// The whole catalog as `(category, sub category, item)` in id order. Times are unix seconds (0 when unset or
    /// before 1970); `top_selling_index` is filled in by the catalog.
    pub async fn load_catalog_rows(&self) -> Result<Vec<(u8, u8, IShopData)>, sqlx::Error> {
        let statement = "SELECT CAST(id AS SIGNED), CAST(categoryType AS SIGNED), CAST(categorySubType AS SIGNED), CAST(itemVnum AS SIGNED), CAST(itemPrice AS SIGNED), \
             CAST(discount AS SIGNED), CAST(COALESCE(UNIX_TIMESTAMP(offerTime), 0) AS SIGNED), CAST(COALESCE(UNIX_TIMESTAMP(addedTime), 0) AS SIGNED), \
             CAST(sellCount AS SIGNED), CAST(week_limit AS SIGNED), CAST(month_limit AS SIGNED), CAST(maxSellCount AS SIGNED), \
             CAST(socket0 AS SIGNED), CAST(socket1 AS SIGNED), CAST(socket2 AS SIGNED), \
             CAST(attrtype0 AS SIGNED), CAST(attrvalue0 AS SIGNED), CAST(attrtype1 AS SIGNED), CAST(attrvalue1 AS SIGNED), CAST(attrtype2 AS SIGNED), CAST(attrvalue2 AS SIGNED), \
             CAST(attrtype3 AS SIGNED), CAST(attrvalue3 AS SIGNED), CAST(attrtype4 AS SIGNED), CAST(attrvalue4 AS SIGNED), CAST(attrtype5 AS SIGNED), CAST(attrvalue5 AS SIGNED) \
             FROM ishop_data ORDER BY id";
        let rows = sqlx::query(statement).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                let mut item = IShopData {
                    id: signed(row, 0)? as u32,
                    item_vnum: signed(row, 3)? as u32,
                    item_price: signed(row, 4)?,
                    top_selling_index: -1,
                    discount: signed(row, 5)? as u8,
                    offer_time: signed(row, 6)?.max(0) as i32,
                    added_time: signed(row, 7)?.max(0) as i32,
                    sell_count: signed(row, 8)?,
                    week_limit: signed(row, 9)? as i32,
                    month_limit: signed(row, 10)? as i32,
                    max_sell_count: signed(row, 11)? as i32,
                    ..IShopData::default()
                };
                for (slot, socket) in item.sockets.iter_mut().enumerate() {
                    *socket = signed(row, 12 + slot)? as i32;
                }
                for (slot, attribute) in item.attr.iter_mut().enumerate() {
                    *attribute = PlayerItemAttribute { kind: signed(row, 15 + slot * 2)? as u8, value: signed(row, 16 + slot * 2)? as i16 };
                }
                Ok((signed(row, 1)? as u8, signed(row, 2)? as u8, item))
            })
            .collect()
    }

    /// Purchases of an account, oldest first.
    pub async fn load_logs(&self, account_id: u32) -> Result<Vec<IShopLogData>, sqlx::Error> {
        let statement = "SELECT CAST(accountID AS SIGNED), playerName, CAST(buyDate AS CHAR), CAST(buyTime AS SIGNED), ipAdress, CAST(itemID AS SIGNED), CAST(itemVnum AS SIGNED), \
             CAST(itemCount AS SIGNED), CAST(itemPrice AS SIGNED) FROM ishop_log WHERE accountID = ? ORDER BY id";
        let rows = sqlx::query(statement).bind(account_id).fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                Ok(IShopLogData {
                    account_id: signed(row, 0)? as u32,
                    player_name: FixedCString::from_bytes(&text_bytes(row, 1)?),
                    buy_date: FixedCString::from_bytes(&text_bytes(row, 2)?),
                    buy_time: signed(row, 3)? as i32,
                    ip_adress: FixedCString::from_bytes(&text_bytes(row, 4)?),
                    item_id: signed(row, 5)? as u32,
                    item_vnum: signed(row, 6)? as u32,
                    item_count: signed(row, 7)? as i32,
                    item_price: signed(row, 8)?,
                })
            })
            .collect()
    }

    /// Stores a purchase (the date is the database's current time).
    pub async fn insert_log(&self, log: &IShopLogData) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO ishop_log (accountID, playerName, buyDate, buyTime, ipAdress, itemID, itemVnum, itemCount, itemPrice) VALUES(?, ?, NOW(), ?, ?, ?, ?, ?, ?)")
            .bind(log.account_id)
            .bind(log.player_name.as_bytes().to_vec())
            .bind(log.buy_time)
            .bind(log.ip_adress.as_bytes().to_vec())
            .bind(log.item_id)
            .bind(log.item_vnum)
            .bind(log.item_count)
            .bind(log.item_price)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn save_sales(&self, item_id: u32, sell_count: i64, max_sell_count: i32) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE ishop_data SET sellCount = ?, maxSellCount = ? WHERE id = ?").bind(sell_count).bind(max_sell_count).bind(item_id).execute(&self.pool).await?;
        Ok(())
    }

    /// Pieces of `item_id` the account bought within the window.
    pub async fn purchased_within(&self, account_id: u32, item_id: u32, window: LimitWindow) -> Result<i64, sqlx::Error> {
        let interval = match window {
            LimitWindow::Week => "1 WEEK",
            LimitWindow::Month => "1 MONTH",
        };
        let statement = format!("SELECT CAST(COALESCE(SUM(itemCount), 0) AS SIGNED) FROM ishop_log WHERE accountID = ? AND itemID = ? AND buyDate > DATE_SUB(NOW(), INTERVAL {interval})");
        let row = sqlx::query(&statement).bind(account_id).bind(item_id).fetch_one(&self.pool).await?;
        signed(&row, 0)
    }

    pub async fn find_gift(&self, gift_id: u32) -> Result<Option<GiftRow>, sqlx::Error> {
        let statement = "SELECT CAST(id AS SIGNED), code, CAST(total_usage_count AS SIGNED), CAST(gift_type AS SIGNED), CAST(gift_value AS SIGNED), CAST(gift_count AS SIGNED), \
             CAST(UNIX_TIMESTAMP(start_date) AS SIGNED), CAST(UNIX_TIMESTAMP(expire_date) AS SIGNED) FROM ishop_gift WHERE id = ?";
        let row = sqlx::query(statement).bind(gift_id).fetch_optional(&self.pool).await?;
        row.map(|row| {
            Ok(GiftRow {
                id: signed(&row, 0)? as u32,
                code: text_bytes(&row, 1)?,
                total_usage_limit: signed(&row, 2)? as u32,
                gift_type: signed(&row, 3)? as u8,
                gift_value: signed(&row, 4)? as u32,
                gift_count: signed(&row, 5)? as u32,
                start_date: signed(&row, 6)?,
                expire_date: signed(&row, 7)?,
            })
        })
        .transpose()
    }

    /// How often a gift was redeemed: by anybody, by `account_id`, by `unique_id` (the machine id the client sent).
    pub async fn gift_uses(&self, gift_id: u32, account_id: u32, unique_id: u32) -> Result<(i64, i64, i64), sqlx::Error> {
        let statement = "SELECT CAST(COUNT(*) AS SIGNED), CAST(COALESCE(SUM(account_id = ?), 0) AS SIGNED), CAST(COALESCE(SUM(unique_id = ?), 0) AS SIGNED) FROM ishop_gift_log WHERE id = ?";
        let row = sqlx::query(statement).bind(account_id).bind(unique_id).bind(gift_id).fetch_one(&self.pool).await?;
        Ok((signed(&row, 0)?, signed(&row, 1)?, signed(&row, 2)?))
    }

    pub async fn insert_gift_log(&self, gift: &GiftRow, account_id: u32, unique_id: u32, player_id: u32, player_name: &[u8]) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO ishop_gift_log (id, code, account_id, unique_id, pid, name, date) VALUES(?, ?, ?, ?, ?, ?, NOW())")
            .bind(gift.id)
            .bind(gift.code.clone())
            .bind(account_id)
            .bind(unique_id)
            .bind(player_id)
            .bind(player_name.to_vec())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// A used up gift moves to the trash table.
    pub async fn archive_gift(&self, gift_id: u32) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO ishop_gift_trash SELECT * FROM ishop_gift WHERE id = ?").bind(gift_id).execute(&self.pool).await?;
        sqlx::query("DELETE FROM ishop_gift WHERE id = ?").bind(gift_id).execute(&self.pool).await?;
        Ok(())
    }
}
