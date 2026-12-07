//! Money related packets: `GD_MONEY_LOG` and `GD_REQUEST_CHARGE_CASH`, plus the hourly money log delivery.

use bytes::Bytes;
use futures::future::BoxFuture;
use hyunasf_protocol::db_frame::DbFrame;
use hyunasf_protocol::generated::common_packets::MoneyLog;
use hyunasf_protocol::generated::headers::db_to_game;
use hyunasf_protocol::generated::tables::RequestChargeCash;
use hyunasf_protocol::wire::WireCodec;
use tokio::sync::watch;
use tracing::{debug, error, warn};

use crate::dispatch::{FrameHandler, HandlerContext, HandlerError};
use crate::money_log::MONEY_LOG_FLUSH_INTERVAL;
use crate::repository::wallet::ChargeKind;
use crate::state::DbState;
use std::sync::Arc;

/// `GD_MONEY_LOG`: adds a gold flow to the hourly totals.
pub struct MoneyLogHandler;

impl FrameHandler for MoneyLogHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let entry = MoneyLog::decode(&mut &frame.payload[..])?;
            context.state.money_log.add(entry.kind, entry.vnum, i64::from(entry.gold));
            Ok(())
        })
    }
}

/// `GD_REQUEST_CHARGE_CASH`: adds cash or mileage to an account.
pub struct ChargeCashHandler;

impl FrameHandler for ChargeCashHandler {
    fn handle<'a>(&'a self, context: &'a HandlerContext, frame: DbFrame) -> BoxFuture<'a, Result<(), HandlerError>> {
        Box::pin(async move {
            let request = RequestChargeCash::decode(&mut &frame.payload[..])?;
            let Some(kind) = ChargeKind::from_wire(request.e_charge_type) else {
                warn!(charge_type = request.e_charge_type, amount = request.amount, account_id = request.aid, "invalid charge type");
                return Ok(());
            };
            warn!(?kind, amount = request.amount, account_id = request.aid, "charge request"); // the original logged this as an error line
            if let Err(error) = context.state.wallet.charge(request.aid, kind, request.amount as i32).await {
                error!(account_id = request.aid, %error, "charging the account failed");
            }
            Ok(())
        })
    }
}

/// Hands the accumulated money log to a game core once per hour (original `CMoneyLog::Save`).
/// Totals stay in memory while no core is connected.
pub async fn run_money_log_flusher(state: Arc<DbState>, mut shutdown: watch::Receiver<bool>) {
    let mut interval = tokio::time::interval(MONEY_LOG_FLUSH_INTERVAL);
    interval.tick().await; // the first tick fires immediately
    loop {
        tokio::select! {
            _ = interval.tick() => deliver_money_log(&state),
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    return;
                }
            }
        }
    }
}

/// One delivery: to the newest connected peer (original `GetAnyPeer` = front of the peer list).
pub fn deliver_money_log(state: &DbState) {
    let Some(peer) = state.peers.newest_first().into_iter().next() else { return };
    for entry in state.money_log.drain() {
        debug!(kind = entry.kind, vnum = entry.vnum, gold = entry.gold, "money log -> core");
        peer.send_raw(db_to_game::MONEY_LOG, 0, Bytes::from(entry.to_wire_bytes()));
    }
}
