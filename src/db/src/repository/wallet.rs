//! Account balances (`cash`, `mileage`) in the account database.

use sqlx::MySqlPool;

/// Which balance a charge request adds to (original `ERequestChargeType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeKind {
    Cash,
    Mileage,
}

impl ChargeKind {
    /// `ERequestCharge_Cash = 0`, `ERequestCharge_Mileage = 1`; anything else is invalid.
    pub fn from_wire(value: u32) -> Option<Self> {
        match value {
            0 => Some(Self::Cash),
            1 => Some(Self::Mileage),
            _ => None,
        }
    }

    fn column(self) -> &'static str {
        match self {
            Self::Cash => "cash",
            Self::Mileage => "mileage",
        }
    }
}

#[derive(Clone)]
pub struct WalletRepository {
    pool: MySqlPool,
}

impl WalletRepository {
    pub fn new(account_pool: MySqlPool) -> Self {
        Self { pool: account_pool }
    }

    /// Original `update account set <column> = <column> + amount where id = aid limit 1`.
    /// `amount` is signed 32 bit like the original `%d`.
    pub async fn charge(&self, account_id: u32, kind: ChargeKind, amount: i32) -> Result<(), sqlx::Error> {
        let column = kind.column();
        sqlx::query(&format!("UPDATE account SET {column} = {column} + ? WHERE id = ? LIMIT 1")).bind(amount).bind(account_id).execute(&self.pool).await?;
        Ok(())
    }

    /// Cash balance of an account; 0 when the account does not exist (original `GetDragonCoin`).
    pub async fn cash(&self, account_id: u32) -> Result<i64, sqlx::Error> {
        let balance: Option<i64> = sqlx::query_scalar("SELECT CAST(cash AS SIGNED) FROM account WHERE id = ?").bind(account_id).fetch_optional(&self.pool).await?;
        Ok(balance.unwrap_or(0))
    }

    /// Takes `amount` of cash in one step; `false` (and nothing changes) when the balance is smaller.
    /// The original read the balance and wrote it back, which two simultaneous purchases could both pass.
    pub async fn spend_cash(&self, account_id: u32, amount: i64) -> Result<bool, sqlx::Error> {
        let result = sqlx::query("UPDATE account SET cash = cash - ? WHERE id = ? AND cash >= ?").bind(amount).bind(account_id).bind(amount).execute(&self.pool).await?;
        Ok(result.rows_affected() > 0)
    }
}
