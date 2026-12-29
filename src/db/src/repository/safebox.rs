//! `safebox` table: per-account storage header (size, password, gold).
//! The items themselves live in the `item` table (windows `SAFEBOX` and `MALL`).

use sqlx::{MySqlPool, Row};

/// The safebox row as far as loading needs it. The original never read the stored gold
/// (the column is commented out of its query), so it is not part of this record either.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSafebox {
    pub account_id: u32,
    pub size: u8,
    /// The stored form of the password ([`crate::safebox_password`]); empty means "never set".
    pub password: Vec<u8>,
}

#[derive(Clone)]
pub struct SafeboxRepository {
    pool: MySqlPool,
    /// Table name including the multi-server postfix (original `safebox%s`).
    table: String,
}

impl SafeboxRepository {
    pub fn new(pool: MySqlPool, table_postfix: &str) -> Self {
        Self { pool, table: format!("safebox{table_postfix}") }
    }

    /// `SELECT account_id, size, password` of one account; `None` when it never bought a safebox.
    pub async fn find(&self, account_id: u32) -> Result<Option<StoredSafebox>, sqlx::Error> {
        let statement = format!("SELECT CAST(account_id AS SIGNED), CAST(size AS SIGNED), password FROM {} WHERE account_id=?", self.table);
        let row = sqlx::query(&statement).bind(account_id).fetch_optional(&self.pool).await?;
        row.map(|row| {
            Ok(StoredSafebox {
                account_id: row.try_get::<i64, _>(0)? as u32,
                size: row.try_get::<i64, _>(1)? as u8,
                password: row.try_get::<Vec<u8>, _>(2)?,
            })
        })
        .transpose()
    }

    /// Original `QUERY_SAFEBOX_CHANGE_SIZE`: size 1 is the first purchase (INSERT), anything else grows it (UPDATE).
    pub async fn change_size(&self, account_id: u32, size: u8) -> Result<(), sqlx::Error> {
        let statement = if size == 1 {
            format!("INSERT INTO {} (account_id, size) VALUES(?, ?)", self.table)
        } else {
            format!("UPDATE {} SET size=? WHERE account_id=?", self.table)
        };
        let query = sqlx::query(&statement);
        let query = if size == 1 { query.bind(account_id).bind(size) } else { query.bind(size).bind(account_id) };
        query.execute(&self.pool).await?;
        Ok(())
    }

    /// The stored password, or `None` when the account has no safebox row.
    pub async fn password(&self, account_id: u32) -> Result<Option<Vec<u8>>, sqlx::Error> {
        let row = sqlx::query(&format!("SELECT password FROM {} WHERE account_id=?", self.table)).bind(account_id).fetch_optional(&self.pool).await?;
        row.map(|row| row.try_get::<Vec<u8>, _>(0)).transpose()
    }

    /// Accounts whose stored password is neither unset nor a hash (`hash_start` begins every hash), with that password.
    pub async fn readable_passwords(&self, hash_start: &str) -> Result<Vec<(u32, Vec<u8>)>, sqlx::Error> {
        let statement = format!("SELECT CAST(account_id AS SIGNED), password FROM {} WHERE password<>'' AND LEFT(password, ?)<>?", self.table);
        let rows = sqlx::query(&statement).bind(hash_start.len() as u32).bind(hash_start).fetch_all(&self.pool).await?;
        rows.iter().map(|row| Ok((row.try_get::<i64, _>(0)? as u32, row.try_get(1)?))).collect()
    }

    /// Stores the hash of a new password.
    pub async fn set_password(&self, account_id: u32, hash: &str) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("UPDATE {} SET password=? WHERE account_id=?", self.table)).bind(hash).bind(account_id).execute(&self.pool).await?;
        Ok(())
    }

    /// Original `QUERY_SAFEBOX_SAVE` (`GD_SAFEBOX_SAVE`): only the gold is written.
    pub async fn save_gold(&self, account_id: u32, gold: u32) -> Result<(), sqlx::Error> {
        sqlx::query(&format!("UPDATE {} SET gold=? WHERE account_id=?", self.table)).bind(gold).bind(account_id).execute(&self.pool).await?;
        Ok(())
    }
}
