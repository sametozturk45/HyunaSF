//! Changes made in the database itself, for a server whose management channel is closed (or stopped), and for what the
//! channel does not do: the status and the EP of an account, the items in its storage, editing an item, the biologist.
//!
//! Every change of an existing row asks [`Presence::refusal`] first (see [`super`]) and compares the old value in its
//! `WHERE`, so a row that changed in between is left alone. A function returns what it did together with the row for the
//! log ([`Direct`]); [`perform`] writes that row.

use anyhow::{Context, Result, bail, ensure};
use hyunasf_db_service::repository::item::ItemRepository;
use hyunasf_game_service::boot_tables::BootTables;
use hyunasf_management::requests::ItemGift;
use hyunasf_management::session::Operator;
use hyunasf_protocol::generated::tables::PlayerItem;
use hyunasf_protocol::item_id_space::TOOL_ITEM_IDS;

use super::audit::{self, AuditEntry};
use super::biologist::{BiologistChange, BiologistProgress};
use super::changes::{AccountStatusChange, CashChange, ChangeMode};
use super::database::{ManagementDatabase, number};
use super::items::{ItemPlace, OwnedItem};
use super::placement::{self, ItemEdit, next_item_id, prepare_gift};
use super::players::{CharacterDetail, CharacterSummary, STATUS_BLOCKED, STATUS_OPEN, load_character};
use super::presence::Presence;
use super::stack::StackSnapshot;

/// What a change did, and the row for the log: none when nothing was written (a preview, or nothing to change).
pub(super) struct Direct<Value> {
    pub value: Value,
    pub entry: Option<AuditEntry>,
}

impl<Value> Direct<Value> {
    fn unwritten(value: Value) -> Self {
        Self { value, entry: None }
    }
}

/// Runs a change and records it, a refused one too (unless it was only a preview).
pub(super) async fn perform<Value>(database: &ManagementDatabase, operator: &Operator, action: &'static str, character_id: u32, mode: ChangeMode, change: impl Future<Output = Result<Direct<Value>>>) -> Result<Value> {
    match change.await {
        Ok(Direct { value, entry }) => {
            if let Some(entry) = entry {
                audit::record(database, operator, &entry).await.context("değişiklik yapıldı, ama günlüğe yazılamadı")?;
            }
            Ok(value)
        }
        Err(error) if mode == ChangeMode::Preview => Err(error),
        Err(error) => {
            let entry = AuditEntry { action, is_success: false, character_id: Some(character_id), detail: Some(format!("{error:#}")), ..AuditEntry::default() };
            match audit::record(database, operator, &entry).await {
                Ok(()) => Err(error),
                Err(log_error) => bail!("{error:#} (bu deneme günlüğe de yazılamadı: {log_error:#})"),
            }
        }
    }
}

fn entry_of(action: &'static str, summary: &CharacterSummary) -> AuditEntry {
    AuditEntry { action, is_success: true, account_id: Some(summary.account_id), character_id: Some(summary.id), character_name: Some(summary.name.clone()), ..AuditEntry::default() }
}

fn bonuses_text(item: &OwnedItem) -> Option<String> {
    let bonuses: Vec<String> = item.bonuses.iter().map(|bonus| format!("{} {}", bonus.apply, bonus.value)).collect();
    (!bonuses.is_empty()).then(|| bonuses.join(", "))
}

fn ensure_changeable(summary: &CharacterSummary) -> Result<()> {
    match summary.presence.refusal() {
        Some(refusal) => bail!("{}: {refusal}", summary.name),
        None => Ok(()),
    }
}

/// The character whose existing rows are to be changed.
pub(super) struct Target<'stack> {
    pub stack: &'stack StackSnapshot,
    pub character_id: u32,
    /// The running server says the account is in the game.
    pub is_listed: bool,
}

impl Target<'_> {
    /// The character as it is stored; refused while the server would overwrite a change.
    async fn load(&self, database: &ManagementDatabase) -> Result<CharacterDetail> {
        let mut detail = load_character(database, self.stack, self.character_id).await?;
        if self.is_listed {
            detail.summary.presence = detail.summary.presence.listed_by_server();
        }
        ensure_changeable(&detail.summary)?;
        Ok(detail)
    }
}

fn owned_item(detail: &CharacterDetail, item_id: u32) -> Result<&OwnedItem> {
    detail.items.iter().find(|item| item.id == item_id).with_context(|| format!("{} karakterinde {item_id} numaralı eşya yok", detail.summary.name))
}

/// When a new item row shows up in the game.
pub(super) fn visibility_note(presence: Presence) -> String {
    match presence {
        Presence::Offline => "Karakter oyuna girince envanterinde olacak.".to_string(),
        Presence::Lingering { seconds_left } => format!("Sunucu karakteri henüz bellekten atmadı: eşya, {} dakika sonra yapılan ilk girişte görünür.", (seconds_left + 59) / 60),
        Presence::Online { .. } => "Karakter şu an oyunda: eşya, oyundan çıkıp en az 11 dakika bekledikten sonraki girişte görünür.".to_string(),
        Presence::Unknown => "Karakterin oyunda olup olmadığı anlaşılamadı: eşya, sunucu karakteri veritabanından yeniden okuduğunda görünür.".to_string(),
    }
}

/// Makes the item and puts it into the character's inventory. Safe at any time (a new row is unknown to the cache).
pub(super) async fn give_item(database: &ManagementDatabase, summary: &CharacterSummary, tables: &BootTables, gift: &ItemGift, mode: ChangeMode) -> Result<Direct<OwnedItem>> {
    let repository = ItemRepository::new(database.pool.clone(), &database.table_postfix);
    let owned = repository.load_for_owner(summary.id).await.context("eşyalar okunamadı")?;
    let mut item: PlayerItem = prepare_gift(gift, summary.id, owned, tables, &mut fastrand::Rng::new())?;
    if mode == ChangeMode::Preview {
        return Ok(Direct::unwritten(OwnedItem::from_row(&item)));
    }

    let statement = format!("SELECT CAST(MAX(id) AS SIGNED) FROM {} WHERE id BETWEEN ? AND ?", database.player_table("item"));
    let row = sqlx::query(&statement).bind(TOOL_ITEM_IDS.start()).bind(TOOL_ITEM_IDS.end()).fetch_one(&database.pool).await.context("eşya numarası bulunamadı")?;
    let highest = number(&row, 0)?;
    item.id = next_item_id((highest != 0).then_some(highest as u32))?;
    // Fails when another window of the tool took the same id in between; nothing is overwritten.
    repository.insert(&item).await.context("eşya yazılamadı")?;

    let item = OwnedItem::from_row(&item);
    let entry = AuditEntry { item_id: Some(item.id), item_vnum: Some(item.vnum), item_count: Some(item.count), detail: bonuses_text(&item), ..entry_of(audit::GIVE_ITEM, summary) };
    Ok(Direct { value: item, entry: Some(entry) })
}

/// Deletes an item the character (or its account's storage) owns; returns it as it was.
pub(super) async fn remove_item(database: &ManagementDatabase, target: &Target<'_>, item_id: u32, mode: ChangeMode) -> Result<Direct<OwnedItem>> {
    let detail = target.load(database).await?;
    let item = owned_item(&detail, item_id)?.clone();
    if mode == ChangeMode::Preview {
        return Ok(Direct::unwritten(item));
    }
    ItemRepository::new(database.pool.clone(), &database.table_postfix).delete(item_id).await.context("eşya silinemedi")?;
    let place = format!("{:?} {}, {:?}", item.place, item.cell, item.sockets);
    let detail_text = bonuses_text(&item).map_or(place.clone(), |bonuses| format!("{place}, {bonuses}"));
    let entry = AuditEntry { item_id: Some(item.id), item_vnum: Some(item.vnum), item_count: Some(item.count), detail: Some(detail_text), ..entry_of(audit::REMOVE_ITEM, &detail.summary) };
    Ok(Direct { value: item, entry: Some(entry) })
}

/// The row behind an item as the tables hold it now.
async fn stored_row(repository: &ItemRepository, summary: &CharacterSummary, item: &OwnedItem) -> Result<PlayerItem> {
    let rows = match item.place {
        ItemPlace::Safebox => repository.load_for_window(summary.account_id, "SAFEBOX").await,
        ItemPlace::Mall => repository.load_for_window(summary.account_id, "MALL").await,
        _ => repository.load_for_owner(summary.id).await,
    };
    rows.context("eşya okunamadı")?.into_iter().find(|row| row.id == item.id).context("eşya bu arada yerinden kalktı; yeniden dene")
}

/// What differs between two states of an item, for the log.
fn edit_text(old: &OwnedItem, new: &OwnedItem) -> String {
    let bonuses = |item: &OwnedItem| bonuses_text(item).unwrap_or_else(|| "none".to_string());
    let mut parts = Vec::new();
    if old.count != new.count {
        parts.push(format!("count {} -> {}", old.count, new.count));
    }
    if old.bonuses != new.bonuses {
        parts.push(format!("bonuses {} -> {}", bonuses(old), bonuses(new)));
    }
    if old.sockets != new.sockets {
        parts.push(format!("sockets {:?} -> {:?}", old.sockets, new.sockets));
    }
    parts.join("; ")
}

/// Changes the count, the bonuses or the stones of an item the character (or its account's storage) owns; returns it as
/// it is afterwards.
pub(super) async fn edit_item(database: &ManagementDatabase, target: &Target<'_>, item_id: u32, edit: &ItemEdit, tables: &BootTables, mode: ChangeMode) -> Result<Direct<OwnedItem>> {
    let detail = target.load(database).await?;
    let old = owned_item(&detail, item_id)?;
    let repository = ItemRepository::new(database.pool.clone(), &database.table_postfix);
    let before = stored_row(&repository, &detail.summary, old).await?;
    let mut row = before.clone();
    placement::edit_item(&mut row, edit, tables)?;
    let new = OwnedItem::from_row(&row);
    if mode == ChangeMode::Preview || row == before {
        return Ok(Direct::unwritten(new));
    }

    let attributes: String = (0..row.attr.len()).map(|slot| format!(", attrtype{slot} = ?, attrvalue{slot} = ?")).collect();
    let statement = format!(
        "UPDATE {} SET count = ?, socket0 = ?, socket1 = ?, socket2 = ?{attributes} WHERE id = ? AND owner_id = ? AND `window`+0 = ? AND pos = ? AND vnum = ? AND count = ?",
        database.player_table("item")
    );
    let mut query = sqlx::query(&statement).bind(row.count).bind(row.sockets[0]).bind(row.sockets[1]).bind(row.sockets[2]);
    for attribute in &row.attr {
        query = query.bind(attribute.kind).bind(attribute.value);
    }
    let result = query.bind(before.id).bind(before.owner).bind(before.window).bind(before.pos).bind(before.vnum).bind(before.count).execute(&database.pool).await.context("eşya yazılamadı")?;
    ensure!(result.rows_affected() == 1, "eşya bu arada değişti; yeniden dene");
    let entry = AuditEntry { item_id: Some(new.id), item_vnum: Some(new.vnum), item_count: Some(new.count), detail: Some(edit_text(old, &new)), ..entry_of(audit::EDIT_ITEM, &detail.summary) };
    Ok(Direct { value: new, entry: Some(entry) })
}

/// Sets how far the character is with the biologist; returns the progress before and after.
pub(super) async fn set_biologist(database: &ManagementDatabase, target: &Target<'_>, change: &BiologistChange, mode: ChangeMode) -> Result<Direct<(BiologistProgress, BiologistProgress)>> {
    let detail = target.load(database).await?;
    let old = detail.biologist;
    let new = change.apply(old, &detail.biologist_missions)?;
    if mode == ChangeMode::Preview || new == old {
        return Ok(Direct::unwritten((old, new)));
    }
    let statement = format!("UPDATE {} SET biolog_mission = ?, biolog_collected = ?, biolog_cooldown = ? WHERE id = ? AND biolog_mission = ? AND biolog_collected = ? AND biolog_cooldown = ?", database.player_table("player"));
    let result = sqlx::query(&statement)
        .bind(new.mission)
        .bind(new.collected)
        .bind(new.ready_at)
        .bind(target.character_id)
        .bind(old.mission)
        .bind(old.collected)
        .bind(old.ready_at)
        .execute(&database.pool)
        .await
        .context("biyolog ilerlemesi yazılamadı")?;
    ensure!(result.rows_affected() == 1, "karakterin biyolog ilerlemesi bu arada değişti; yeniden dene");
    let detail_text = format!("mission {} -> {}, collected {} -> {}, ready at {} -> {}", old.mission, new.mission, old.collected, new.collected, old.ready_at, new.ready_at);
    let entry = AuditEntry { detail: Some(detail_text), ..entry_of(audit::SET_BIOLOGIST, &detail.summary) };
    Ok(Direct { value: (old, new), entry: Some(entry) })
}

/// Changes the EP of the character's account; returns the balance before and after. Allowed at any time: no service
/// keeps it in memory, the db service reads and spends it in the table (`src/db/src/repository/wallet.rs`).
pub(super) async fn change_cash(database: &ManagementDatabase, summary: &CharacterSummary, change: CashChange, mode: ChangeMode) -> Result<Direct<(i64, i64)>> {
    ensure!(summary.has_account(), "{} karakterinin hesabı yok", summary.name);
    let table = database.account_table("account");
    // The row stays locked in between, so a purchase in the item shop is neither lost nor paid twice.
    let mut transaction = database.pool.begin().await.context("EP okunamadı")?;
    let row = sqlx::query(&format!("SELECT CAST(cash AS SIGNED) FROM {table} WHERE id = ? FOR UPDATE")).bind(summary.account_id).fetch_one(&mut *transaction).await.context("EP okunamadı")?;
    let old = number(&row, 0)?;
    let new = change.applied_to(old)?;
    if mode == ChangeMode::Preview || new == old {
        return Ok(Direct::unwritten((old, new)));
    }
    sqlx::query(&format!("UPDATE {table} SET cash = ? WHERE id = ?")).bind(new).bind(summary.account_id).execute(&mut *transaction).await.context("EP yazılamadı")?;
    transaction.commit().await.context("EP yazılamadı")?;
    let entry = AuditEntry { detail: Some(format!("cash {old} -> {new}")), ..entry_of(audit::CHANGE_CASH, summary) };
    Ok(Direct { value: (old, new), entry: Some(entry) })
}

/// Yang and Won before and after a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Purse {
    pub old_gold: i64,
    pub new_gold: i64,
    pub old_cheque: i64,
    pub new_cheque: i64,
}

/// What the purse in the database would become; `None` leaves an amount as it is.
pub(super) fn changed_purse(summary: &CharacterSummary, gold: Option<u32>, cheque: Option<u32>) -> Purse {
    Purse { old_gold: summary.gold, new_gold: gold.map_or(summary.gold, i64::from), old_cheque: summary.cheque, new_cheque: cheque.map_or(summary.cheque, i64::from) }
}

/// Sets Yang and / or Won.
pub(super) async fn set_money(database: &ManagementDatabase, summary: &CharacterSummary, gold: Option<u32>, cheque: Option<u32>, mode: ChangeMode) -> Result<Direct<Purse>> {
    ensure_changeable(summary)?;
    let purse = changed_purse(summary, gold, cheque);
    if mode == ChangeMode::Preview || (purse.old_gold, purse.old_cheque) == (purse.new_gold, purse.new_cheque) {
        return Ok(Direct::unwritten(purse));
    }
    let statement = format!("UPDATE {} SET gold = ?, cheque = ? WHERE id = ? AND COALESCE(gold, 0) = ? AND cheque = ?", database.player_table("player"));
    let result = sqlx::query(&statement).bind(purse.new_gold).bind(purse.new_cheque).bind(summary.id).bind(purse.old_gold).bind(purse.old_cheque).execute(&database.pool).await.context("para yazılamadı")?;
    ensure!(result.rows_affected() == 1, "karakterin parası bu arada değişti; yeniden dene");
    let change = |new: i64, old: i64| (new != old).then_some(new - old);
    let entry = AuditEntry {
        gold_change: change(purse.new_gold, purse.old_gold),
        cheque_change: change(purse.new_cheque, purse.old_cheque),
        detail: Some(format!("gold {} -> {}, cheque {} -> {}", purse.old_gold, purse.new_gold, purse.old_cheque, purse.new_cheque)),
        ..entry_of(audit::SET_MONEY, summary)
    };
    Ok(Direct { value: purse, entry: Some(entry) })
}

/// Closes or opens the account of a character. Allowed at any time: the db service does not cache accounts, the status is
/// read at every login.
pub(super) async fn set_account_blocked(database: &ManagementDatabase, summary: &CharacterSummary, blocked: bool, mode: ChangeMode) -> Result<Direct<AccountStatusChange>> {
    let new_status = if blocked { STATUS_BLOCKED } else { STATUS_OPEN };
    let note = match (blocked, summary.presence) {
        (true, Presence::Online { .. }) => "Oyuncu şu an oyunda: bir sonraki girişi engellenir. Hemen çıkarmak için ayrıca oyundan at.",
        (true, _) => "Bir sonraki girişte uygulanır.",
        (false, _) => "Hesap yeniden giriş yapabilir.",
    };
    let change = AccountStatusChange { account_id: summary.account_id, old_status: summary.account_status.clone(), new_status: new_status.to_string(), note };
    if mode == ChangeMode::Preview || change.old_status == change.new_status {
        return Ok(Direct::unwritten(change));
    }
    let statement = format!("UPDATE {} SET status = ? WHERE id = ?", database.account_table("account"));
    let result = sqlx::query(&statement).bind(new_status).bind(change.account_id).execute(&database.pool).await.context("hesap durumu yazılamadı")?;
    ensure!(result.rows_affected() == 1, "{} numaralı hesap yok", change.account_id);
    let entry = AuditEntry { detail: Some(format!("{} -> {}", change.old_status, change.new_status)), ..entry_of(audit::ACCOUNT_STATUS, summary) };
    Ok(Direct { value: change, entry: Some(entry) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_item_is_announced_for_the_right_moment() {
        assert!(visibility_note(Presence::Offline).contains("oyuna girince"));
        assert!(visibility_note(Presence::Lingering { seconds_left: 90 }).contains("2 dakika"));
        assert!(visibility_note(Presence::Online { since: Some(0) }).contains("11 dakika"));
    }
}
