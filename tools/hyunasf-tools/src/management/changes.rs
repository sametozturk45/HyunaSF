//! The changes a game master can make from outside the game, and the way each of them takes.
//!
//! * **The management channel is open:** items the character carries or wears, money, disconnecting and announcements go
//!   to the running server ([`super::channel`]). It applies them to a character in the game at once, and to a stored one
//!   in the database and its cache together. Nothing of this is written into the database directly then.
//! * **The channel is closed** ([`ClosedReason`]): items and money are changed in the database ([`super::direct`]), as far
//!   as the server's cache allows it, and the result says so. Disconnecting and announcing are not possible.
//! * **The channel does not talk to us** though something listens: nothing is changed.
//!
//! The status and the EP of an account, the items in its storage, editing an item and the biologist's progress are not part
//! of the channel; they always go to the database.
//!
//! A request whose outcome is unknown is never repeated here.

use anyhow::{Context, Result, bail, ensure};
use hyunasf_management::requests::{ItemGift, ManagementFailure, ManagementRequest, ManagementResponse, MAXIMUM_ANNOUNCEMENT_LENGTH};
use hyunasf_management::session::{Operator, ToolKind};
use serde::Serialize;

use super::audit;
use super::biologist::{BiologistChange, BiologistMission, BiologistProgress};
use super::channel::{Channel, ChannelError, ChannelSettings, ClosedReason, UNEXPECTED_ANSWER, failure_text};
use super::database::{DatabaseAddress, ManagementDatabase, with_database};
use super::direct::{self, Purse, Target};
use super::items::OwnedItem;
use super::placement::ItemEdit;
use super::players::{CharacterSummary, load_biologist_missions, load_character, load_gift_tables, load_summary};
use super::stack::StackSnapshot;
use crate::context::DataPaths;

/// Whether a change is made or only checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeMode {
    /// Everything is looked up and refused as for a real change, but nothing is written and the server is asked nothing.
    Preview,
    Apply,
}

/// Which way a change takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Route {
    /// The running server does it.
    Channel,
    Database,
}

impl Route {
    pub fn label(self) -> &'static str {
        match self {
            Self::Channel => "yönetim kanalı",
            Self::Database => "veritabanı",
        }
    }
}

/// An item that was given or taken, or would be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemChange {
    pub character: String,
    pub route: Route,
    /// 0 in a preview of a gift. Over the channel: the stack the gift joined, when it did.
    pub item_id: u32,
    pub vnum: u32,
    pub count: u32,
    /// The whole item, when the database knows it (the server only answers with the fields above).
    #[serde(skip)]
    pub item: Option<OwnedItem>,
    /// What the user has to know about it; empty when it simply worked.
    pub note: String,
}

/// The money of a character before and after a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MoneyChange {
    pub character: String,
    pub route: Route,
    pub old_gold: i64,
    pub new_gold: i64,
    pub old_cheque: i64,
    pub new_cheque: i64,
    pub note: String,
}

impl MoneyChange {
    fn new(character: String, route: Route, purse: Purse, note: String) -> Self {
        Self { character, route, old_gold: purse.old_gold, new_gold: purse.new_gold, old_cheque: purse.old_cheque, new_cheque: purse.new_cheque, note }
    }
}

/// An account whose status was set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountStatusChange {
    pub account_id: u32,
    pub old_status: String,
    pub new_status: String,
    pub note: &'static str,
}

/// The largest EP balance the tools set: like the charge packet of the original, it stays within 32 bits.
pub const MAXIMUM_CASH: i64 = 2_000_000_000;

/// How the EP of an account is changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CashChange {
    /// Adds the amount; a negative one takes away.
    Add(i64),
    Set(i64),
}

impl CashChange {
    /// The balance after the change.
    pub fn applied_to(self, balance: i64) -> Result<i64> {
        let new = match self {
            Self::Add(amount) => balance.saturating_add(amount),
            Self::Set(amount) => amount,
        };
        ensure!((0..=MAXIMUM_CASH).contains(&new), "hesaptaki EP 0 ile {MAXIMUM_CASH} arasında olmalı ({new} olurdu)");
        Ok(new)
    }
}

/// The EP of an account before and after a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CashChanged {
    pub character: String,
    pub account_id: u32,
    pub old_cash: i64,
    pub new_cash: i64,
}

/// A character's progress with the biologist before and after a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BiologistChanged {
    pub character: String,
    pub old: BiologistProgress,
    pub new: BiologistProgress,
    #[serde(skip)]
    pub missions: Vec<BiologistMission>,
}

/// The way that is free right now.
enum Road {
    Channel(Box<Channel>),
    Database(ClosedReason),
}

const PREVIEW_OVER_CHANNEL: &str = "İşi çalışan sunucu yapacak.";

fn unexpected() -> anyhow::Error {
    // The server answered, but not to this question: as good as no answer.
    anyhow::anyhow!("{UNEXPECTED_ANSWER}. {}", failure_text(&ManagementFailure::OutcomeUnknown))
}

/// The limits that need no table, before anything is looked up.
fn check(request: &ManagementRequest) -> Result<()> {
    request.check().map_err(|failure| anyhow::anyhow!(failure_text(&failure)))
}

/// Makes changes. Not asynchronous: call it from a command or a thread of its own.
pub struct ChangeService {
    paths: DataPaths,
    address: DatabaseAddress,
    channel: ChannelSettings,
    /// Who is in the game, read at the last moment: it decides whether a change of the database is safe.
    stack: fn() -> StackSnapshot,
}

impl ChangeService {
    /// For the compose stack.
    pub fn of_stack(paths: &DataPaths, tool: ToolKind) -> Result<Self> {
        Ok(Self::new(paths.clone(), DatabaseAddress::of_stack(paths)?, ChannelSettings::of_stack(paths, tool)?, StackSnapshot::take))
    }

    pub fn new(paths: DataPaths, address: DatabaseAddress, channel: ChannelSettings, stack: fn() -> StackSnapshot) -> Self {
        Self { paths, address, channel, stack }
    }

    fn operator(&self) -> &Operator {
        &self.channel.operator
    }

    fn road(&self) -> Result<Road> {
        match Channel::open(&self.channel) {
            Ok(channel) => Ok(Road::Channel(Box::new(channel))),
            Err(ChannelError::Closed(reason)) => Ok(Road::Database(reason)),
            Err(error) => Err(error.into()),
        }
    }

    fn summary(&self, stack: &StackSnapshot, character_id: u32) -> Result<CharacterSummary> {
        with_database(&self.address, async |database| load_summary(database, stack, character_id).await)
    }

    /// Runs a change of the database; when it is refused, the user also learns that the channel is closed.
    fn in_database<Value>(&self, reason: ClosedReason, work: impl AsyncFnOnce(&ManagementDatabase) -> Result<Value>) -> Result<Value> {
        with_database(&self.address, work).with_context(|| format!("{reason} Doğrudan veritabanında da yapılamadı"))
    }

    /// Whether the running server has the account in the game. The guard of the database reads the services' output; the
    /// server itself knows better when it can be asked.
    fn is_listed(&self, account_id: u32) -> Result<bool> {
        match self.road()? {
            Road::Channel(mut channel) => Ok(channel.characters()?.iter().any(|online| online.account_id == account_id)),
            Road::Database(_) => Ok(false),
        }
    }

    pub fn give_item(&self, character_id: u32, gift: &ItemGift, mode: ChangeMode) -> Result<ItemChange> {
        let request = ManagementRequest::GiveItem { player_id: character_id, gift: gift.clone() };
        check(&request)?;
        let stack = (self.stack)();
        let summary = self.summary(&stack, character_id)?;
        let given = |route, item: OwnedItem, note| ItemChange { character: summary.name.clone(), route, item_id: item.id, vnum: item.vnum, count: item.count, item: Some(item), note };
        let make = async |database: &ManagementDatabase| {
            let tables = load_gift_tables(&self.paths)?;
            direct::perform(database, self.operator(), audit::GIVE_ITEM, character_id, mode, direct::give_item(database, &summary, &tables, gift, mode)).await
        };
        match (self.road()?, mode) {
            (Road::Channel(_), ChangeMode::Preview) => Ok(given(Route::Channel, with_database(&self.address, make)?, format!("{PREVIEW_OVER_CHANNEL} Eşyanın yerini sunucu seçer; aynı eşyanın üstüne de koyabilir."))),
            (Road::Channel(mut channel), ChangeMode::Apply) => match channel.request(&request)? {
                ManagementResponse::ItemGiven { item, .. } => Ok(ItemChange { character: summary.name, route: Route::Channel, item_id: item.item_id, vnum: item.vnum, count: item.count, item: None, note: String::new() }),
                _ => Err(unexpected()),
            },
            (Road::Database(reason), _) => Ok(given(Route::Database, self.in_database(reason, make)?, format!("{reason} {}", direct::visibility_note(summary.presence)))),
        }
    }

    pub fn remove_item(&self, character_id: u32, item_id: u32, mode: ChangeMode) -> Result<ItemChange> {
        let stack = (self.stack)();
        let detail = with_database(&self.address, async |database| load_character(database, &stack, character_id).await)?;
        let character = detail.summary.name.clone();
        let known = detail.items.into_iter().find(|item| item.id == item_id);
        let removed = |route, item: OwnedItem, note| ItemChange { character: character.clone(), route, item_id, vnum: item.vnum, count: item.count, item: Some(item), note };
        let delete = async |database: &ManagementDatabase, is_listed: bool| {
            let target = Target { stack: &stack, character_id, is_listed };
            direct::perform(database, self.operator(), audit::REMOVE_ITEM, character_id, mode, direct::remove_item(database, &target, item_id, mode)).await
        };
        if known.as_ref().is_some_and(|item| item.place.is_storage()) {
            let is_listed = self.is_listed(detail.summary.account_id)?;
            let item = with_database(&self.address, async |database| delete(database, is_listed).await).context("Depodaki eşya yalnız veritabanında silinir")?;
            return Ok(removed(Route::Database, item, String::new()));
        }
        match (self.road()?, mode) {
            (Road::Channel(_), ChangeMode::Preview) => {
                let item = known.with_context(|| format!("{character} karakterinde {item_id} numaralı eşya yok"))?;
                Ok(removed(Route::Channel, item, PREVIEW_OVER_CHANNEL.to_string()))
            }
            // Asked also about an item the database does not know: the server is ahead of it.
            (Road::Channel(mut channel), ChangeMode::Apply) => match channel.request(&ManagementRequest::RemoveItem { player_id: character_id, item_id })? {
                ManagementResponse::ItemRemoved { item, .. } => Ok(ItemChange { character: character.clone(), route: Route::Channel, item_id: item.item_id, vnum: item.vnum, count: item.count, item: known, note: String::new() }),
                _ => Err(unexpected()),
            },
            (Road::Database(reason), _) => Ok(removed(Route::Database, self.in_database(reason, async |database| delete(database, false).await)?, reason.to_string())),
        }
    }

    /// Changes the count, the bonuses or the stones of an item, wherever the character or its account keeps it. Only while
    /// the account is out of the server's memory: the channel has no such request.
    pub fn edit_item(&self, character_id: u32, item_id: u32, edit: &ItemEdit, mode: ChangeMode) -> Result<ItemChange> {
        let stack = (self.stack)();
        let summary = self.summary(&stack, character_id)?;
        let target = Target { stack: &stack, character_id, is_listed: self.is_listed(summary.account_id)? };
        let tables = load_gift_tables(&self.paths)?;
        let item = with_database(&self.address, async |database| direct::perform(database, self.operator(), audit::EDIT_ITEM, character_id, mode, direct::edit_item(database, &target, item_id, edit, &tables, mode)).await)?;
        Ok(ItemChange { character: summary.name, route: Route::Database, item_id, vnum: item.vnum, count: item.count, item: Some(item), note: String::new() })
    }

    /// Sets how far the character is with the biologist; the bonuses of skipped missions are not given. Only while the
    /// account is out of the server's memory.
    pub fn set_biologist(&self, character_id: u32, change: &BiologistChange, mode: ChangeMode) -> Result<BiologistChanged> {
        let stack = (self.stack)();
        let summary = self.summary(&stack, character_id)?;
        let target = Target { stack: &stack, character_id, is_listed: self.is_listed(summary.account_id)? };
        with_database(&self.address, async |database| {
            let (old, new) = direct::perform(database, self.operator(), audit::SET_BIOLOGIST, character_id, mode, direct::set_biologist(database, &target, change, mode)).await?;
            Ok(BiologistChanged { character: summary.name, old, new, missions: load_biologist_missions(database).await? })
        })
    }

    /// Changes the EP (item shop money) of the character's account; possible at any time.
    pub fn change_cash(&self, character_id: u32, change: CashChange, mode: ChangeMode) -> Result<CashChanged> {
        let stack = (self.stack)();
        with_database(&self.address, async |database| {
            let summary = load_summary(database, &stack, character_id).await?;
            let (old_cash, new_cash) = direct::perform(database, self.operator(), audit::CHANGE_CASH, character_id, mode, direct::change_cash(database, &summary, change, mode)).await?;
            Ok(CashChanged { character: summary.name, account_id: summary.account_id, old_cash, new_cash })
        })
    }

    /// Sets Yang and / or Won; `None` leaves an amount as it is.
    pub fn set_money(&self, character_id: u32, gold: Option<u32>, cheque: Option<u32>, mode: ChangeMode) -> Result<MoneyChange> {
        let request = ManagementRequest::SetMoney { player_id: character_id, gold, cheque };
        check(&request)?;
        let stack = (self.stack)();
        let summary = self.summary(&stack, character_id)?;
        match (self.road()?, mode) {
            (Road::Channel(_), ChangeMode::Preview) => Ok(MoneyChange::new(summary.name.clone(), Route::Channel, direct::changed_purse(&summary, gold, cheque), PREVIEW_OVER_CHANNEL.to_string())),
            (Road::Channel(mut channel), ChangeMode::Apply) => match channel.request(&request)? {
                ManagementResponse::MoneySet { money, .. } => {
                    let purse = Purse { old_gold: money.gold_before.into(), new_gold: money.gold.into(), old_cheque: money.cheque_before.into(), new_cheque: money.cheque.into() };
                    Ok(MoneyChange::new(summary.name, Route::Channel, purse, String::new()))
                }
                _ => Err(unexpected()),
            },
            (Road::Database(reason), _) => {
                let change = async |database: &ManagementDatabase| direct::perform(database, self.operator(), audit::SET_MONEY, character_id, mode, direct::set_money(database, &summary, gold, cheque, mode)).await;
                let purse = self.in_database(reason, change)?;
                Ok(MoneyChange::new(summary.name.clone(), Route::Database, purse, reason.to_string()))
            }
        }
    }

    pub fn set_account_blocked(&self, character_id: u32, blocked: bool, mode: ChangeMode) -> Result<AccountStatusChange> {
        let stack = (self.stack)();
        with_database(&self.address, async |database| {
            let summary = load_summary(database, &stack, character_id).await?;
            direct::perform(database, self.operator(), audit::ACCOUNT_STATUS, character_id, mode, direct::set_account_blocked(database, &summary, blocked, mode)).await
        })
    }

    /// Disconnects a character; the server stores it first. Returns its name.
    pub fn kick(&self, character_id: u32, mode: ChangeMode) -> Result<String> {
        let summary = self.summary(&(self.stack)(), character_id)?;
        let mut channel = Channel::open(&self.channel)?;
        if mode == ChangeMode::Preview {
            ensure!(channel.characters()?.iter().any(|online| online.player_id == character_id), failure_text(&ManagementFailure::NotInGame));
            return Ok(summary.name);
        }
        match channel.request(&ManagementRequest::Kick { player_id: character_id })? {
            ManagementResponse::Kicked => Ok(summary.name),
            _ => Err(unexpected()),
        }
    }

    /// Shows a line to everybody in the game. Returns how many characters got it (`None` in a preview).
    pub fn announce(&self, text: &str, mode: ChangeMode) -> Result<Option<u32>> {
        let request = ManagementRequest::Announce { text: text.to_string() };
        check(&request)?;
        if hyunasf_common::game_text::encode(text).is_none() {
            bail!(failure_text(&ManagementFailure::BadText { maximum: MAXIMUM_ANNOUNCEMENT_LENGTH }));
        }
        let mut channel = Channel::open(&self.channel)?;
        if mode == ChangeMode::Preview {
            return Ok(None);
        }
        match channel.request(&request)? {
            ManagementResponse::Announced { reached } => Ok(Some(reached)),
            _ => Err(unexpected()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cash_stays_within_its_limits() {
        assert_eq!(CashChange::Add(500).applied_to(100).unwrap(), 600);
        assert_eq!(CashChange::Add(-100).applied_to(100).unwrap(), 0);
        assert_eq!(CashChange::Set(7).applied_to(100).unwrap(), 7);
        for (change, balance) in [(CashChange::Add(-101), 100), (CashChange::Add(1), MAXIMUM_CASH), (CashChange::Add(i64::MAX), 100), (CashChange::Set(-1), 0)] {
            assert!(change.applied_to(balance).is_err(), "{change:?}");
        }
    }
}
