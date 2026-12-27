//! Who changed what. Every change a tool makes **in the database itself** is recorded by the tool, the refused ones too;
//! what goes through the management channel is recorded by the server, never here (one side writes, `KURULUM.md` 6.1).
//!
//! The rows go to `hyn_log.management_action`. While that database is not installed, what was changed goes to the general
//! table (`log`) of the original server's log database, so no change stays without a trace.

use anyhow::{Context, Result};
use hyunasf_management::session::Operator;

use super::database::{LogDatabase, LogDatabaseMissing, ManagementDatabase, game_bytes, log_database_error};

/// Longest `hint` of the old table and longest `detail` of the new one, in characters.
const DETAIL_LENGTH: usize = 512;

/// The codes of what the tools do (`management_action.action_type`).
pub const GIVE_ITEM: &str = "GIVE_ITEM";
pub const REMOVE_ITEM: &str = "REMOVE_ITEM";
pub const SET_MONEY: &str = "SET_MONEY";
pub const ACCOUNT_STATUS: &str = "ACCOUNT_STATUS";
pub const EDIT_ITEM: &str = "EDIT_ITEM";
pub const CHANGE_CASH: &str = "CHANGE_CASH";
pub const SET_BIOLOGIST: &str = "SET_BIOLOGIST";
/// What precedes a code in the old table (`log.how`), so the tools' rows are told from the server's.
pub const OLD_TABLE_PREFIX: &str = "TOOLKIT_";

/// One action.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AuditEntry {
    pub action: &'static str,
    pub is_success: bool,
    pub account_id: Option<u32>,
    pub character_id: Option<u32>,
    pub character_name: Option<String>,
    pub item_id: Option<u32>,
    pub item_vnum: Option<u32>,
    pub item_count: Option<u32>,
    pub gold_change: Option<i64>,
    pub cheque_change: Option<i64>,
    pub detail: Option<String>,
}

fn cut(text: &str) -> String {
    text.chars().take(DETAIL_LENGTH).collect()
}

pub async fn record(database: &ManagementDatabase, operator: &Operator, entry: &AuditEntry) -> Result<()> {
    let recorded = async {
        let log = database.connect_log_database().await?;
        let result = insert(&log, operator, entry).await;
        log.pool.close().await;
        result
    };
    match recorded.await {
        Err(error) if error.is::<LogDatabaseMissing>() && entry.is_success => insert_into_old_table(database, operator, entry).await,
        // The old table never held refusals, and nothing was changed.
        Err(error) if error.is::<LogDatabaseMissing>() => Ok(()),
        result => result,
    }
}

async fn insert(log: &LogDatabase, operator: &Operator, entry: &AuditEntry) -> Result<()> {
    let statement = "INSERT INTO management_action (operator_name, source, action_type, is_success, target_account_id, target_character_id, target_character_name, \
         item_id, item_vnum, item_count, gold_change, cheque_change, detail) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)";
    sqlx::query(statement)
        .bind(&operator.name)
        .bind(operator.tool.code())
        .bind(entry.action)
        .bind(entry.is_success)
        // "None" is NULL there; characters without an account keep the number 0 in the player table.
        .bind(entry.account_id.filter(|id| *id != 0))
        .bind(entry.character_id)
        .bind(&entry.character_name)
        .bind(entry.item_id)
        .bind(entry.item_vnum)
        .bind(entry.item_count)
        .bind(entry.gold_change)
        .bind(entry.cheque_change)
        .bind(entry.detail.as_deref().map(cut))
        .execute(&log.pool)
        .await
        .map_err(log_database_error)?;
    Ok(())
}

async fn insert_into_old_table(database: &ManagementDatabase, operator: &Operator, entry: &AuditEntry) -> Result<()> {
    let kind = if entry.item_vnum.is_some() { "ITEM" } else { "CHARACTER" };
    let what = entry.item_id.or(entry.account_id).unwrap_or(0);
    let count = entry.item_count.map(|count| format!("x{count} ")).unwrap_or_default();
    let hint = cut(&format!("{count}{} ({})", entry.detail.as_deref().unwrap_or_default(), operator.name));
    let statement = format!("INSERT INTO {} (type, time, who, what, how, hint, ip, vnum) VALUES (?, NOW(), ?, ?, ?, CONVERT(? USING latin1), 'toolkit', ?)", database.log_table("log"));
    sqlx::query(&statement)
        .bind(kind)
        .bind(entry.character_id.unwrap_or(0))
        .bind(what)
        .bind(format!("{OLD_TABLE_PREFIX}{}", entry.action))
        .bind(game_bytes(&hint))
        .bind(entry.item_vnum.unwrap_or(0))
        .execute(&database.pool)
        .await
        .context("eski günlük tablosuna yazılamadı")?;
    Ok(())
}
