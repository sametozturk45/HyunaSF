//! `item` table access: upsert and delete of single item rows.
//!
//! Beside the original columns the table has the rolled random base bonuses of the item (`random_apply_type0..2`,
//! `random_apply_value0..2`, `random_apply_path0..2`; HyunaSF, `docs/plans/apply-random.md` AR3, added by
//! `tools/docker/mariadb/init/30_item_apply_random.sql`). A row from before they existed reads all zero: nothing
//! rolled.

use hyunasf_protocol::generated::tables::{PlayerItem, PlayerItemApplyRandom, PlayerItemAttribute};
use sqlx::MySqlPool;

use super::columns::signed;

/// Item windows whose rows bypass the cache and are written straight to SQL
/// (original `QUERY_ITEM_SAVE`: SAFEBOX, MALL and the Ikashop windows).
pub fn is_directly_persisted_window(window: u8) -> bool {
    use hyunasf_protocol::generated::constants::{IKASHOP_AUCTION, IKASHOP_OFFLINESHOP, IKASHOP_SAFEBOX, MALL, SAFEBOX};
    [SAFEBOX, MALL, IKASHOP_OFFLINESHOP, IKASHOP_SAFEBOX, IKASHOP_AUCTION].contains(&u32::from(window))
}

/// Column assignments of a full item row; bound by [`bind_item`] in this order.
const ASSIGNMENTS: &str = "id=?, owner_id=?, `window`=?, pos=?, count=?, vnum=?, \
     socket0=?, socket1=?, socket2=?, socket3=?, socket4=?, socket5=?, \
     attrtype0=?, attrvalue0=?, attrtype1=?, attrvalue1=?, attrtype2=?, attrvalue2=?, attrtype3=?, attrvalue3=?, \
     attrtype4=?, attrvalue4=?, attrtype5=?, attrvalue5=?, attrtype6=?, attrvalue6=?, \
     random_apply_type0=?, random_apply_value0=?, random_apply_path0=?, random_apply_type1=?, random_apply_value1=?, random_apply_path1=?, \
     random_apply_type2=?, random_apply_value2=?, random_apply_path2=?, look=?";

/// Binds the values of [`ASSIGNMENTS`] for one item.
fn bind_item<'q>(mut query: sqlx::query::Query<'q, sqlx::MySql, sqlx::mysql::MySqlArguments>, item: &PlayerItem) -> sqlx::query::Query<'q, sqlx::MySql, sqlx::mysql::MySqlArguments> {
    query = query.bind(item.id).bind(item.owner).bind(item.window).bind(item.pos).bind(item.count).bind(item.vnum);
    for socket in item.sockets {
        query = query.bind(socket);
    }
    for attribute in &item.attr {
        query = query.bind(attribute.kind).bind(attribute.value);
    }
    for random_apply in &item.apply_random {
        query = query.bind(random_apply.kind).bind(random_apply.value).bind(random_apply.path);
    }
    query.bind(item.look)
}

#[derive(Clone)]
pub struct ItemRepository {
    pool: MySqlPool,
    /// Table name including the multi-server postfix (original `item%s`).
    table: String,
}

impl ItemRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, table: format!("item{table_postfix}") }
    }

    /// `INSERT .. ON DUPLICATE KEY UPDATE` of every column the original writes (all values bound).
    pub async fn save(&self, item: &PlayerItem) -> Result<(), sqlx::Error> {
        let statement = format!("INSERT INTO {table} SET {ASSIGNMENTS} ON DUPLICATE KEY UPDATE {ASSIGNMENTS}", table = self.table);
        // The same values are bound twice: once for INSERT, once for UPDATE.
        let query = bind_item(bind_item(sqlx::query(&statement), item), item);
        query.execute(&self.pool).await?;
        Ok(())
    }

    /// Plain `INSERT` of a brand-new row; fails when the id already exists (used for award items, whose
    /// ids come from the db's own range and must never overwrite an existing item).
    pub async fn insert(&self, item: &PlayerItem) -> Result<(), sqlx::Error> {
        let statement = format!("INSERT INTO {table} SET {ASSIGNMENTS}", table = self.table);
        bind_item(sqlx::query(&statement), item).execute(&self.pool).await?;
        Ok(())
    }

    /// Items a character carries (original `QID_ITEM` query): inventory-like windows only.
    /// Safebox, mall and shop windows are loaded by their own packets.
    pub async fn load_for_owner(&self, owner: u32) -> Result<Vec<PlayerItem>, sqlx::Error> {
        self.load_where(owner, "`window` in ('INVENTORY','EQUIPMENT','DRAGON_SOUL_INVENTORY','BELT_INVENTORY','SWITCHBOT')", None).await
    }

    /// Items of one account-wide window (`SAFEBOX` or `MALL`); the owner is the account id.
    pub async fn load_for_window(&self, owner: u32, window_name: &str) -> Result<Vec<PlayerItem>, sqlx::Error> {
        self.load_where(owner, "`window` = ?", Some(window_name)).await
    }

    /// Shared SELECT + row decoding; `window_filter` is a fixed SQL fragment, the optional bind is its parameter.
    async fn load_where(&self, owner: u32, window_filter: &str, window_name: Option<&str>) -> Result<Vec<PlayerItem>, sqlx::Error> {
        let casts = |columns: &[&str]| columns.iter().map(|column| format!("CAST({column} AS SIGNED)")).collect::<Vec<_>>().join(", ");
        let statement = format!(
            "SELECT {columns}, CAST(look AS SIGNED) FROM {table} WHERE owner_id=? AND ({window_filter})",
            columns = casts(&[
                "id", "`window`+0", "pos", "count", "vnum", "socket0", "socket1", "socket2", "socket3", "socket4", "socket5", "attrtype0", "attrvalue0",
                "attrtype1", "attrvalue1", "attrtype2", "attrvalue2", "attrtype3", "attrvalue3", "attrtype4", "attrvalue4", "attrtype5", "attrvalue5",
                "attrtype6", "attrvalue6", "random_apply_type0", "random_apply_value0", "random_apply_path0", "random_apply_type1",
                "random_apply_value1", "random_apply_path1", "random_apply_type2", "random_apply_value2", "random_apply_path2",
            ]),
            table = self.table,
        );
        let mut query = sqlx::query(&statement).bind(owner);
        if let Some(window_name) = window_name {
            query = query.bind(window_name);
        }
        let rows = query.fetch_all(&self.pool).await?;
        rows.iter()
            .map(|row| {
                let mut item = PlayerItem {
                    id: signed(row, 0)? as u32,
                    window: signed(row, 1)? as u8,
                    pos: signed(row, 2)? as u16,
                    count: signed(row, 3)? as u32,
                    vnum: signed(row, 4)? as u32,
                    owner,
                    ..PlayerItem::default()
                };
                for (index, socket) in item.sockets.iter_mut().enumerate() {
                    // The original parsed with a 32 bit `strtol`, which saturates large unsigned socket values.
                    *socket = signed(row, 5 + index)?.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
                }
                for (index, attribute) in item.attr.iter_mut().enumerate() {
                    *attribute = PlayerItemAttribute { kind: signed(row, 11 + index * 2)? as u8, value: signed(row, 12 + index * 2)? as i16 };
                }
                for (index, random_apply) in item.apply_random.iter_mut().enumerate() {
                    let first = 25 + index * 3;
                    *random_apply = PlayerItemApplyRandom { kind: signed(row, first)? as u8, value: signed(row, first + 1)? as i16, path: signed(row, first + 2)? as u8 };
                }
                item.look = signed(row, 34)? as u32;
                Ok(item)
            })
            .collect()
    }

    pub async fn delete(&self, item_id: u32) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("DELETE FROM {} WHERE id=?", self.table)).bind(item_id).execute(&self.pool).await?;
        Ok(())
    }
}
