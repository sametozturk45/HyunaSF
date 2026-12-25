//! The port of the management channel: who may connect, and the log of what was done.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use hyunasf_management::session::{ManagementKey, Operator, Session, greet_client};
use hyunasf_protocol::management::{ItemBonus, ItemState, ManagementRequest, ManagementResponse};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tracing::{info, warn};

use super::actions::{self, Outcome};
use crate::game_log::{LogRow, ManagementAction};
use crate::state::DbState;

/// Tools that may be connected at the same time.
const MAXIMUM_CONNECTIONS: usize = 8;
/// How long the greeting may take.
const GREETING_PATIENCE: Duration = Duration::from_secs(5);
/// A connection that failed the greeting holds its place this long: guessing gets slow.
const FAILED_GREETING_PENALTY: Duration = Duration::from_secs(1);

/// Accepts tools until the task is cancelled.
pub async fn run(state: Arc<DbState>, listener: TcpListener, key: ManagementKey) {
    let places = Arc::new(Semaphore::new(MAXIMUM_CONNECTIONS));
    loop {
        match listener.accept().await {
            Ok((stream, address)) => match Arc::clone(&places).try_acquire_owned() {
                Ok(place) => {
                    tokio::spawn(serve(Arc::clone(&state), stream, address, key.clone(), place));
                }
                Err(_) => warn!(%address, "too many management connections, this one is refused"),
            },
            Err(error) => {
                warn!(%error, "accepting a management connection failed");
                tokio::time::sleep(FAILED_GREETING_PENALTY).await;
            }
        }
    }
}

async fn serve(state: Arc<DbState>, stream: TcpStream, address: SocketAddr, key: ManagementKey, _place: OwnedSemaphorePermit) {
    let _ = stream.set_nodelay(true);
    let (mut session, operator) = match tokio::time::timeout(GREETING_PATIENCE, greet_client(stream, &key)).await {
        Ok(Ok(greeted)) => greeted,
        Ok(Err(error)) => {
            warn!(%address, %error, "a management connection was refused");
            return tokio::time::sleep(FAILED_GREETING_PENALTY).await;
        }
        Err(_) => return warn!(%address, "a management connection did not introduce itself in time"),
    };
    info!(%address, operator = %operator.name, tool = operator.tool.code(), "management connected");
    if let Err(error) = answer_requests(&state, &mut session, &operator, address).await {
        warn!(%address, %error, "a management connection failed");
    }
    info!(%address, operator = %operator.name, "management disconnected");
}

async fn answer_requests(state: &DbState, session: &mut Session<TcpStream>, operator: &Operator, address: SocketAddr) -> Result<(), hyunasf_management::session::SessionError> {
    let mut has_listed = false;
    while let Some(request) = session.receive::<ManagementRequest>().await? {
        let outcome = actions::perform(state, &request).await;
        // A tool that shows the list asks again every few seconds: the first time is recorded.
        if request != ManagementRequest::ListCharacters || !std::mem::replace(&mut has_listed, true) {
            let action = describe(&request, &outcome, operator, &address.ip().to_string());
            info!(operator = %action.operator_name, tool = operator.tool.code(), action = action.action_type, success = action.is_success, character = action.target_character_id, "management action");
            state.game_log.record(LogRow::Management(action));
        }
        session.send(&outcome.response).await?;
    }
    Ok(())
}

/// `1:2000 9:20`; an empty list is an empty text.
fn bonuses_text(bonuses: &[ItemBonus]) -> String {
    bonuses.iter().map(|bonus| format!("{}:{}", bonus.kind, bonus.value)).collect::<Vec<_>>().join(" ")
}

fn stones_text(stones: &[u32]) -> String {
    stones.iter().map(u32::to_string).collect::<Vec<_>>().join(" ")
}

/// What differs between two states of an item; `None` when they are alike.
fn difference(before: &ItemState, after: &ItemState) -> Option<String> {
    let bonuses = |item: &ItemState| if item.bonuses.is_empty() { "none".to_string() } else { bonuses_text(&item.bonuses) };
    let mut parts = Vec::new();
    if before.count != after.count {
        parts.push(format!("count {} -> {}", before.count, after.count));
    }
    if before.bonuses != after.bonuses {
        parts.push(format!("bonuses {} -> {}", bonuses(before), bonuses(after)));
    }
    if before.sockets != after.sockets {
        parts.push(format!("sockets {:?} -> {:?}", before.sockets, after.sockets));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// The row for `hyn_log.management_action`. The codes are those the tools use for the same change
/// (`tools/hyunasf-tools/src/management/audit.rs`).
fn describe(request: &ManagementRequest, outcome: &Outcome, operator: &Operator, ip_address: &str) -> ManagementAction {
    let (action_type, target_character_id) = match request {
        ManagementRequest::ListCharacters => ("LIST_CHARACTERS", None),
        ManagementRequest::GiveItem { player_id, .. } => ("GIVE_ITEM", Some(*player_id)),
        ManagementRequest::RemoveItem { player_id, .. } => ("REMOVE_ITEM", Some(*player_id)),
        ManagementRequest::SetMoney { player_id, .. } => ("SET_MONEY", Some(*player_id)),
        ManagementRequest::Kick { player_id } => ("KICK", Some(*player_id)),
        ManagementRequest::Announce { .. } => ("ANNOUNCE", None),
        ManagementRequest::EditItem { player_id, .. } => ("EDIT_ITEM", Some(*player_id)),
        ManagementRequest::SetBiologist { player_id, .. } => ("SET_BIOLOGIST", Some(*player_id)),
    };
    let mut action = ManagementAction {
        happened_at_ms: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64),
        operator_name: operator.name.clone(),
        action_type,
        is_success: true,
        ip_address: ip_address.to_string(),
        target_account_id: outcome.target.as_ref().map(|target| target.account_id),
        target_character_id,
        target_character_name: outcome.target.as_ref().map(|target| target.name.clone()),
        ..ManagementAction::default()
    };
    // What was asked for; a success fills in what really happened.
    match request {
        ManagementRequest::GiveItem { gift, .. } => {
            (action.item_vnum, action.item_count) = (Some(gift.vnum), Some(gift.count));
            let bonuses = bonuses_text(gift.bonuses.as_deref().unwrap_or_default());
            let stones = stones_text(&gift.stones);
            let extras: Vec<String> = [("bonuses", bonuses), ("stones", stones)].into_iter().filter(|(_, list)| !list.is_empty()).map(|(name, list)| format!("{name} {list}")).collect();
            action.detail = (!extras.is_empty()).then(|| extras.join(", "));
        }
        ManagementRequest::RemoveItem { item_id, .. } => action.item_id = Some(*item_id),
        ManagementRequest::SetMoney { gold, cheque, .. } => {
            let wanted = |amount: &Option<u32>| amount.map_or("unchanged".to_string(), |amount| amount.to_string());
            action.detail = Some(format!("gold -> {}, cheque -> {}", wanted(gold), wanted(cheque)));
        }
        ManagementRequest::Announce { text } => action.detail = Some(text.clone()),
        ManagementRequest::EditItem { item_id, count, bonuses, stones, .. } => {
            action.item_id = Some(*item_id);
            let wishes = [("count", count.map(|count| count.to_string())), ("bonuses", bonuses.as_deref().map(bonuses_text)), ("stones", stones.as_deref().map(stones_text))];
            let wishes: Vec<String> = wishes.into_iter().filter_map(|(name, wish)| Some((name, wish?))).map(|(name, wish)| format!("{name} -> {}", if wish.is_empty() { "none" } else { &wish })).collect();
            action.detail = (!wishes.is_empty()).then(|| wishes.join("; "));
        }
        ManagementRequest::SetBiologist { mission, collected, end_wait, .. } => {
            let wishes = [mission.map(|mission| format!("mission -> {mission}")), collected.map(|collected| format!("collected -> {collected}")), end_wait.then(|| "ready at -> 0".to_string())];
            let wishes: Vec<String> = wishes.into_iter().flatten().collect();
            action.detail = (!wishes.is_empty()).then(|| wishes.join(", "));
        }
        ManagementRequest::ListCharacters | ManagementRequest::Kick { .. } => {}
    }
    match &outcome.response {
        ManagementResponse::ItemGiven { item, .. } | ManagementResponse::ItemRemoved { item, .. } => {
            (action.item_id, action.item_vnum, action.item_count) = (Some(item.item_id), Some(item.vnum), Some(item.count));
        }
        ManagementResponse::MoneySet { money, .. } => {
            action.gold_change = Some(i64::from(money.gold) - i64::from(money.gold_before)).filter(|change| *change != 0);
            action.cheque_change = Some(i64::from(money.cheque) - i64::from(money.cheque_before)).filter(|change| *change != 0);
            action.detail = Some(format!("gold {} -> {}, cheque {} -> {}", money.gold_before, money.gold, money.cheque_before, money.cheque));
        }
        ManagementResponse::ItemEdited { before, item, .. } => {
            (action.item_id, action.item_vnum, action.item_count) = (Some(item.item_id), Some(item.vnum), Some(item.count));
            action.detail = difference(before, item);
        }
        ManagementResponse::BiologistSet { before, progress, .. } => {
            action.detail = Some(format!("mission {} -> {}, collected {} -> {}, ready at {} -> {}", before.mission, progress.mission, before.collected, progress.collected, before.ready_at, progress.ready_at));
        }
        ManagementResponse::Failed { failure } => {
            action.is_success = false;
            action.detail = Some(match action.detail.take() {
                Some(detail) => format!("{failure}; {detail}"),
                None => failure.to_string(),
            });
        }
        ManagementResponse::Characters { .. } | ManagementResponse::Kicked | ManagementResponse::Announced { .. } => {}
    }
    action
}

#[cfg(test)]
#[path = "../../../../tests/unit/db/management/server.rs"]
mod tests;
